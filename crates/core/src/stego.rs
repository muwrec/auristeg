use image::DynamicImage;
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha20Rng;

use crate::crypto;

pub const BITS_PER_PIXEL: usize = 3;
pub const BITS_PER_PIXEL_LEGACY: usize = 4;
pub const QUANT_STEPS: &[usize] = &[256, 1024, 4096, 16384, 65536, 262144, 1048576, 4194304];

pub fn quantize(len: usize, max: usize) -> usize {
    let mut q = len;
    for &s in QUANT_STEPS {
        if s >= len && s <= max {
            q = s;
            break;
        }
    }
    q.min(max)
}

pub fn derive_spacing(key: &[u8; 32], total_pixels: usize) -> usize {
    let raw = (key[0] as usize) | ((key[1] as usize) << 8);
    let max_sp = 32.min(total_pixels / 64).max(1);
    (raw % max_sp) + 1
}

fn _read_3bits(payload: &[u8], pixel_idx: usize) -> [u8; 3] {
    let bit_pos = pixel_idx * 3;
    let byte_idx = bit_pos / 8;
    let bit_off = bit_pos % 8;
    if byte_idx >= payload.len() {
        return [0; 3];
    }
    let w = if bit_off <= 5 {
        (payload[byte_idx] >> bit_off) as u16
    } else {
        let lo = payload[byte_idx] as u16 >> bit_off;
        let hi = if byte_idx + 1 < payload.len() {
            (payload[byte_idx + 1] as u16) << (8 - bit_off)
        } else {
            0
        };
        lo | hi
    };
    [(w & 1) as u8, ((w >> 1) & 1) as u8, ((w >> 2) & 1) as u8]
}

fn _write_3bits(payload: &mut [u8], pixel_idx: usize, bits: [u8; 3]) {
    let bit_pos = pixel_idx * 3;
    let byte_idx = bit_pos / 8;
    let bit_off = bit_pos % 8;
    let word = (bits[0] as u16) | ((bits[1] as u16) << 1) | ((bits[2] as u16) << 2);
    if byte_idx >= payload.len() {
        return;
    }
    if bit_off <= 5 {
        payload[byte_idx] &= !(0b111u8 << bit_off);
        payload[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
    } else {
        payload[byte_idx] &= !(0b11111111u8 << bit_off);
        payload[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
        if byte_idx + 1 < payload.len() {
            let spill = bit_off - 5;
            payload[byte_idx + 1] &= !((1u8 << spill) - 1);
            payload[byte_idx + 1] |= (word >> (8 - bit_off)) as u8;
        }
    }
}

/// Physical bit layout: [(channel, bit_shift), ...]
const PHYSICAL_BITS: [(usize, u32); 4] = [(2, 0), (2, 1), (0, 0), (1, 0)];

fn _embed_wpc(pixel: &mut image::Rgb<u8>, cover: [u8; 4], msg: [u8; 3], h: &[Vec<u8>], perm: &[usize; 4]) {
    let best = crypto::wet_paper_encode(&cover, &msg, h);
    // Write stego bits through permutation
    for (log_idx, &phys_idx) in perm.iter().enumerate() {
        let (ch, shift) = PHYSICAL_BITS[phys_idx];
        pixel[ch] = (pixel[ch] & !(1 << shift)) | (best[log_idx] << shift);
    }
}

fn _extract_wpc(pixel: &image::Rgb<u8>, h: &[Vec<u8>], perm: &[usize; 4]) -> [u8; 3] {
    let mut stego = [0u8; 4];
    for (log_idx, &phys_idx) in perm.iter().enumerate() {
        let (ch, shift) = PHYSICAL_BITS[phys_idx];
        stego[log_idx] = (pixel[ch] >> shift) & 1;
    }
    crypto::wet_paper_decode(&stego, h)
}

fn _read_cover(pixel: &image::Rgb<u8>, perm: &[usize; 4]) -> [u8; 4] {
    let mut cover = [0u8; 4];
    for (log_idx, &phys_idx) in perm.iter().enumerate() {
        let (ch, shift) = PHYSICAL_BITS[phys_idx];
        cover[log_idx] = (pixel[ch] >> shift) & 1;
    }
    cover
}

pub fn compute_adaptive_spacing(total_traj: usize, payload_len: usize) -> usize {
    let data_pixels = (payload_len * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
    let header_pixels = 4;
    let needed_pixels = data_pixels + header_pixels;
    let raw_spacing = total_traj / needed_pixels.max(1);
    raw_spacing.max(1).min(31)
}

pub fn embed_sparse_adaptive(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    payload: &[u8],
    wpc_seed: &[u8; 32],
) -> DynamicImage {
    let total = trajectory.len();
    let data_pixels = (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
    let spacing = compute_adaptive_spacing(total, payload.len());

    let mut rgb = img.to_rgb8();

    let h = crypto::derive_wet_paper_matrix(wpc_seed, 3, 4);
    let perm = crypto::derive_bit_permutation(wpc_seed);

    // Header: 4 pixels × 4 bits = 16 bits
    // Pixel 0: spacing[0:4] (4 bits)
    // Pixel 1: spacing[4] (1 bit) | plen[0:2] (3 bits)
    // Pixel 2: plen[3:6] (4 bits)
    // Pixel 3: plen[7:10] (4 bits)
    // Max payload: 2^11 - 1 = 2047 bytes
    let traj_len = trajectory.len();
    if traj_len >= 4 {
        let plen = payload.len() as u16;
        let h0 = (spacing & 0x0F) as u8;
        let h1 = ((spacing >> 4) & 1) as u8 | ((plen & 0x07) as u8) << 1;
        let h2 = ((plen >> 3) & 0x0F) as u8;
        let h3 = ((plen >> 7) & 0x0F) as u8;
        let headers = [h0, h1, h2, h3];
        for i in 0..4 {
            let &(x, y) = &trajectory[i];
            let p = rgb.get_pixel_mut(x, y);
            p[2] = (p[2] & !3) | (headers[i] & 3);
            p[0] = (p[0] & !1) | ((headers[i] >> 2) & 1);
            p[1] = (p[1] & !1) | ((headers[i] >> 3) & 1);
        }
    }

    let data_offset = 4;
    for (i, chunk) in trajectory
        .iter()
        .skip(data_offset)
        .step_by(spacing)
        .take(data_pixels)
        .enumerate()
    {
        let &(x, y) = chunk;
        let pixel = rgb.get_pixel_mut(x, y);
        let cover = _read_cover(pixel, &perm);
        let msg = _read_3bits(payload, i);
        _embed_wpc(pixel, cover, msg, &h, &perm);
    }

    DynamicImage::ImageRgb8(rgb)
}

pub fn extract_sparse_adaptive(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    wpc_seed: &[u8; 32],
) -> Vec<u8> {
    let h = crypto::derive_wet_paper_matrix(wpc_seed, 3, 4);
    let perm = crypto::derive_bit_permutation(wpc_seed);

    let (spacing, payload_len) = match (trajectory.first(), trajectory.get(1), trajectory.get(2), trajectory.get(3)) {
        (Some(&(x0, y0)), Some(&(x1, y1)), Some(&(x2, y2)), Some(&(x3, y3))) => {
            let rgb = img.to_rgb8();
            let p0 = rgb.get_pixel(x0, y0);
            let p1 = rgb.get_pixel(x1, y1);
            let p2 = rgb.get_pixel(x2, y2);
            let p3 = rgb.get_pixel(x3, y3);
            let h0 = (p0[2] & 3) as u16 | ((p0[0] & 1) as u16) << 2 | ((p0[1] & 1) as u16) << 3;
            let h1 = (p1[2] & 3) as u16 | ((p1[0] & 1) as u16) << 2 | ((p1[1] & 1) as u16) << 3;
            let h2 = (p2[2] & 3) as u16 | ((p2[0] & 1) as u16) << 2 | ((p2[1] & 1) as u16) << 3;
            let h3 = (p3[2] & 3) as u16 | ((p3[0] & 1) as u16) << 2 | ((p3[1] & 1) as u16) << 3;
            let spacing = (h0 | ((h1 & 1) << 4)) as usize;
            let plen = ((h1 >> 1) & 0x07) | (h2 << 3) | (h3 << 7);
            let sp = if spacing < 1 || spacing > 31 { 1 } else { spacing };
            (sp, plen as usize)
        }
        _ => (1, 0),
    };

    let data_offset = 4;
    let total_traj = trajectory.len();
    let data_pixels_avail = if total_traj > data_offset {
        (total_traj - data_offset + spacing - 1) / spacing
    } else {
        0
    };
    let data_pixels = ((payload_len * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL).min(data_pixels_avail);
    let total_bytes = payload_len;

    let rgb = img.to_rgb8();
    let mut result = vec![0u8; total_bytes];

    for (i, chunk) in trajectory
        .iter()
        .skip(data_offset)
        .step_by(spacing)
        .take(data_pixels)
        .enumerate()
    {
        let &(x, y) = chunk;
        let p = rgb.get_pixel(x, y);
        let msg = _extract_wpc(p, &h, &perm);
        let bit_pos = i * BITS_PER_PIXEL;
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let word = (msg[0] as u16) | ((msg[1] as u16) << 1) | ((msg[2] as u16) << 2);
        if byte_idx >= total_bytes {
            continue;
        }
        if bit_off <= 5 {
            result[byte_idx] &= !(0b111u8 << bit_off);
            result[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
        } else {
            result[byte_idx] &= !(0b11111111u8 << bit_off);
            result[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
            if byte_idx + 1 < total_bytes {
                let spill = bit_off - 5;
                result[byte_idx + 1] &= !((1u8 << spill) - 1);
                result[byte_idx + 1] |= ((word >> (8 - bit_off)) & 0xFF) as u8;
            }
        }
    }

    result
}

pub fn post_fluff(
    img: &DynamicImage,
    _budget_coords: &[(u32, u32)],
    seed: &[u8; 32],
    _spacing: usize,
    exclude_coords: &[(u32, u32)],
) -> DynamicImage {
    let mut rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let mut rng = ChaCha20Rng::from_seed(*seed);

    let mut exclude_set = std::collections::HashSet::new();
    for &(x, y) in exclude_coords {
        exclude_set.insert((x, y));
    }

    // Per-pixel noise check: only fluff pixels that already have LSB variation
    // in their 3×3 neighborhood (anti-aliased edges, texture, sensor noise).
    // Flat regions (solid backgrounds) are NEVER touched.
    for y in 0..h {
        for x in 0..w {
            if exclude_set.contains(&(x, y)) {
                continue;
            }
            if !crate::budget::is_pixel_noisy(&rgb, x, y) {
                continue; // Dead zone — skip
            }

            let pixel = rgb.get_pixel_mut(x, y);
            let orig = *pixel;

            // Low probability: fluff just adds subtle noise on top of existing edges
            let fluff_prob = 0.02;

            for ch in 0..3 {
                let max_bit = if ch == 2 { 1 } else { 0 };
                for bit in 0..=max_bit {
                    if rng.gen::<f64>() < fluff_prob {
                        let bit2 = (orig[ch] >> 2) & 1;
                        let bit3 = (orig[ch] >> 3) & 1;
                        let xor_val = bit2 ^ bit3;
                        let laplace = if xor_val == 1 {
                            (rng.gen::<f64>() < 0.75) as u8
                        } else {
                            (rng.gen::<f64>() < 0.25) as u8
                        };
                        let mask = !(1u8 << bit);
                        pixel[ch] = (pixel[ch] & mask) | (laplace << bit);
                    }
                }
            }
        }
    }

    DynamicImage::ImageRgb8(rgb)
}

pub fn embed_sparse(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    payload: &[u8],
    spacing: usize,
    usable_pixels: usize,
    wpc_seed: &[u8; 32],
) -> DynamicImage {
    let h = crypto::derive_wet_paper_matrix(wpc_seed, 3, 4);
    let perm = crypto::derive_bit_permutation(wpc_seed);
    let mut rgb = img.to_rgb8();
    for (i, chunk) in trajectory
        .iter()
        .step_by(spacing)
        .take(usable_pixels)
        .enumerate()
    {
        let &(x, y) = chunk;
        let pixel = rgb.get_pixel_mut(x, y);
        let cover = _read_cover(pixel, &perm);
        let msg = _read_3bits(payload, i);
        _embed_wpc(pixel, cover, msg, &h, &perm);
    }
    DynamicImage::ImageRgb8(rgb)
}

pub fn extract_sparse(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    num_bytes: usize,
    spacing: usize,
    wpc_seed: &[u8; 32],
) -> Vec<u8> {
    let h = crypto::derive_wet_paper_matrix(wpc_seed, 3, 4);
    let perm = crypto::derive_bit_permutation(wpc_seed);
    let needed_pixels = (num_bytes * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
    let total_bytes = (needed_pixels * BITS_PER_PIXEL) / 8 + 1;
    let last_bits = (needed_pixels * BITS_PER_PIXEL) % 8;
    let rgb = img.to_rgb8();
    let mut result = vec![0u8; total_bytes];
    for (i, chunk) in trajectory
        .iter()
        .step_by(spacing)
        .take(needed_pixels)
        .enumerate()
    {
        let &(x, y) = chunk;
        let p = rgb.get_pixel(x, y);
        let msg = _extract_wpc(p, &h, &perm);
        let bit_pos = i * BITS_PER_PIXEL;
        let byte_idx = bit_pos / 8;
        let bit_off = bit_pos % 8;
        let word = (msg[0] as u16) | ((msg[1] as u16) << 1) | ((msg[2] as u16) << 2);
        if byte_idx < total_bytes {
            if bit_off <= 5 {
                result[byte_idx] &= !(0b111u8 << bit_off);
                result[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
            } else {
                result[byte_idx] &= !(0b11111111u8 << bit_off);
                result[byte_idx] |= ((word << bit_off) & 0xFF) as u8;
                if byte_idx + 1 < total_bytes {
                    let spill = bit_off - 5;
                    result[byte_idx + 1] &= !((1u8 << spill) - 1);
                    result[byte_idx + 1] |= ((word >> (8 - bit_off)) & 0xFF) as u8;
                }
            }
        }
    }
    if last_bits > 0 {
        result.truncate(total_bytes - 1);
    }
    result.truncate(num_bytes);
    result
}

pub fn embed_payload(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    payload: &[u8],
    wpc_seed: &[u8; 32],
) -> DynamicImage {
    embed_sparse(img, trajectory, payload, 1, (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL, wpc_seed)
}

pub fn extract_payload(
    img: &DynamicImage,
    trajectory: &[(u32, u32)],
    num_bytes: usize,
    wpc_seed: &[u8; 32],
) -> Vec<u8> {
    extract_sparse(img, trajectory, num_bytes, 1, wpc_seed)
}

pub fn payload_fits(payload_len: usize, trajectory: &[(u32, u32)]) -> bool {
    let needed = (payload_len * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
    needed <= trajectory.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    fn test_img(w: u32, h: u32) -> DynamicImage {
        let mut img = RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let v = ((x + y * 7) * 13 % 256) as u8;
                img.put_pixel(x, y, image::Rgb([v, v, v]));
            }
        }
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn test_wpc_embed_extract_roundtrip() {
        let img = test_img(64, 64);
        let payload = b"Hello, steganography! This is secret WPC embedding.";
        let traj: Vec<_> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).collect();
        let seed = [0x42u8; 32];
        let stego = embed_payload(&img, &traj, payload, &seed);
        let ext = extract_payload(&stego, &traj, payload.len(), &seed);
        assert_eq!(ext, payload);
    }

    #[test]
    fn test_wpc_sparse_roundtrip() {
        let img = test_img(128, 128);
        let payload = b"WPC embedding with adaptive spacing!";
        let total = 128 * 128;
        let pixels_needed = (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
        let spacing = (total / (pixels_needed + 2)).max(1).min(32);
        let traj: Vec<_> = (0..128).flat_map(|y| (0..128).map(move |x| (x, y))).collect();
        let seed = [0x99u8; 32];
        let stego = embed_sparse(&img, &traj, payload, spacing, pixels_needed, &seed);
        let ext = extract_sparse(&stego, &traj, payload.len(), spacing, &seed);
        assert_eq!(ext, payload, "WPC sparse roundtrip failed");
    }

    #[test]
    fn test_wpc_modifies_at_most_2_bits() {
        let mut img = RgbImage::new(16, 16);
        img.fill(0xFF);
        let orig = DynamicImage::ImageRgb8(img.clone());
        let traj: Vec<_> = (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).collect();
        let seed = [0x77u8; 32];
        let payload = b"TESTWPCWPC";
        let stego = embed_payload(&orig, &traj, payload, &seed);
        let s = stego.to_rgb8();
        let mut total_flips = 0;
        let mut max_flips = 0;
        for y in 0..16 {
            for x in 0..16 {
                let o = img.get_pixel(x, y);
                let m = s.get_pixel(x, y);
                let flips = (o[0] & 1 != m[0] & 1) as u32
                    + (o[1] & 1 != m[1] & 1) as u32
                    + ((o[2] & 1) != (m[2] & 1)) as u32
                    + (((o[2] >> 1) & 1) != ((m[2] >> 1) & 1)) as u32;
                if flips > 0 {
                    total_flips += 1;
                    max_flips = max_flips.max(flips);
                }
            }
        }
        const MAX_ALLOWED_FLIPS: u32 = 2;
    assert!(max_flips <= MAX_ALLOWED_FLIPS, "WPC embedding must flip at most {MAX_ALLOWED_FLIPS} bits per pixel, got {max_flips}");
    assert!(total_flips as f64 / 256.0 * 100.0 < 40.0, "Too many flips: {total_flips} out of 256");
    }

    #[test]
    fn test_post_fluff_deterministic() {
        let img = test_img(64, 64);
        let coords: Vec<_> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).collect();
        let seed = [0x42u8; 32];
        let fluffed1 = post_fluff(&img, &coords, &seed, 2, &[]);
        let fluffed2 = post_fluff(&img, &coords, &seed, 2, &[]);
        let r1 = fluffed1.to_rgb8().into_raw();
        let r2 = fluffed2.to_rgb8().into_raw();
        assert_eq!(r1, r2, "Fluff must be deterministic");
    }

    #[test]
    fn test_fluff_does_not_affect_message_pixels() {
        let img = test_img(64, 64);
        let payload = b"Test message for fluff WPC";
        let traj: Vec<_> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).collect();
        let seed = [0x99u8; 32];

        let stego = embed_sparse_adaptive(&img, &traj, payload, &seed);
        let spacing = compute_adaptive_spacing(traj.len(), payload.len());
        let data_pixels = (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
        let mut exclude: Vec<(u32, u32)> = traj[..4].to_vec();
        for i in 0..data_pixels {
            exclude.push(traj[4 + i * spacing]);
        }
        let fluffed = post_fluff(&stego, &traj, &seed, 1, &exclude);

        let ext_before = extract_sparse_adaptive(&stego, &traj, &seed);
        let ext_after = extract_sparse_adaptive(&fluffed, &traj, &seed);
        assert_eq!(ext_before, ext_after, "Fluff must not corrupt message pixels");
    }

    #[test]
    fn test_only_lsb_changed() {
        let mut img = RgbImage::new(16, 16);
        img.fill(0xFF);
        let orig = DynamicImage::ImageRgb8(img.clone());
        let traj: Vec<_> = (0..16).flat_map(|y| (0..16).map(move |x| (x, y))).collect();
        let seed = [0x55u8; 32];
        let stego = embed_payload(&orig, &traj, b"TESTWPC", &seed);
        let s = stego.to_rgb8();
        for y in 0..16 {
            for x in 0..16 {
                let o = img.get_pixel(x, y);
                let m = s.get_pixel(x, y);
                assert_eq!(o[0] & !1, m[0] & !1);
                assert_eq!(o[1] & !1, m[1] & !1);
                assert_eq!(o[2] & !3, m[2] & !3);
            }
        }
    }

    #[test]
    fn test_png_save_reload_roundtrip() {
        let img = test_img(64, 64);
        let payload = b"PNG save/reload roundtrip test!";
        let traj: Vec<_> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).collect();
        let seed = [0xAAu8; 32];

        let stego = embed_sparse_adaptive(&img, &traj, payload, &seed);
        let spacing = compute_adaptive_spacing(traj.len(), payload.len());
        let data_pixels = (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
        let mut exclude: Vec<(u32, u32)> = traj[..4].to_vec();
        for i in 0..data_pixels {
            exclude.push(traj[4 + i * spacing]);
        }
        let fluffed = post_fluff(&stego, &traj, &seed, 1, &exclude);

        // Save to PNG and reload
        let tmp = "/tmp/auristeg_test_roundtrip.png";
        fluffed.save(tmp).unwrap();
        let reloaded = image::open(tmp).unwrap();
        std::fs::remove_file(tmp).unwrap();

        let ext = extract_sparse_adaptive(&reloaded, &traj, &seed);
        assert_eq!(ext, payload, "PNG save/reload roundtrip failed");
    }

    #[test]
    fn test_full_cli_pipeline() {
        use crate::budget;
        use crate::trajectory;

        let img = test_img(128, 128);
        let payload = b"Full CLI pipeline test with budget + trajectory!";
        let seed = [0xBBu8; 32];

        // Embed side
        let buds = budget::compute_budget(&img);
        let traj = trajectory::generate_trajectory(&buds.coordinates, &seed);
        let stego = embed_sparse_adaptive(&img, &traj, payload, &seed);
        let spacing = compute_adaptive_spacing(traj.len(), payload.len());
        let data_pixels = (payload.len() * 8 + BITS_PER_PIXEL - 1) / BITS_PER_PIXEL;
        let mut exclude: Vec<(u32, u32)> = traj[..4].to_vec();
        for i in 0..data_pixels {
            exclude.push(traj[4 + i * spacing]);
        }
        let fluffed = post_fluff(&stego, &buds.coordinates, &seed, 1, &exclude);

        // Save and reload
        let tmp = "/tmp/auristeg_test_cli.png";
        fluffed.save(tmp).unwrap();
        let reloaded = image::open(tmp).unwrap();
        std::fs::remove_file(tmp).unwrap();

        // Extract side (recompute budget from reloaded image)
        let buds2 = budget::compute_budget(&reloaded);

        // Check budget coordinates match exactly
        assert_eq!(buds.coordinates.len(), buds2.coordinates.len(),
            "Budget coord count mismatch: {} vs {}", buds.coordinates.len(), buds2.coordinates.len());
        for (i, (a, b)) in buds.coordinates.iter().zip(buds2.coordinates.iter()).enumerate() {
            assert_eq!(a, b, "Budget coord mismatch at index {}: {:?} vs {:?}", i, a, b);
        }

        let traj2 = trajectory::generate_trajectory(&buds2.coordinates, &seed);
        let ext = extract_sparse_adaptive(&reloaded, &traj2, &seed);
        assert_eq!(ext, payload, "Full CLI pipeline failed");
    }
}
