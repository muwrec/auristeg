use image::{DynamicImage, GenericImageView};

pub struct Budget {
    pub coordinates: Vec<(u32, u32)>,
    pub n_max: usize,
}

/// Per-pixel neighborhood variance check.
/// A pixel is "noisy" if its 3×3 neighborhood has LSB variation in at least
/// one stego-capable bit position (R:LSB, G:LSB, B:LSB, B:bit1).
/// This detects anti-aliased edges (text, icons) and camera sensor noise,
/// while rejecting flat regions (solid backgrounds, monochrome fills).
pub fn is_pixel_noisy(img: &image::RgbImage, x: u32, y: u32) -> bool {
    let w = img.width();
    let h = img.height();

    // Collect CLEARED pixel values (LSB masked) in 5×5 window.
    // This ensures budget invariance after steganographic embedding.
    let mut r_vals: [u8; 25] = [0; 25];
    let mut g_vals: [u8; 25] = [0; 25];
    let mut b_vals: [u8; 25] = [0; 25];
    let mut count = 0usize;

    for dy in 0..5u32 {
        for dx in 0..5u32 {
            let nx = x.saturating_sub(2).saturating_add(dx);
            let ny = y.saturating_sub(2).saturating_add(dy);
            if nx < w && ny < h {
                let p = img.get_pixel(nx, ny);
                // Clear stego-modifiable bits: R:LSB, G:LSB, B:LSB+bit1
                r_vals[count] = p[0] & !1;
                g_vals[count] = p[1] & !1;
                b_vals[count] = p[2] & !3;
                count += 1;
            }
        }
    }

    if count < 16 {
        return false;
    }

    fn variance(vals: &[u8], n: usize) -> f64 {
        let mean = vals[..n].iter().map(|&v| v as f64).sum::<f64>() / n as f64;
        vals[..n].iter().map(|&v| { let d = v as f64 - mean; d * d }).sum::<f64>() / n as f64
    }

    variance(&r_vals, count) > 20.0
        || variance(&g_vals, count) > 20.0
        || variance(&b_vals, count) > 20.0
}

pub fn compute_budget(img: &DynamicImage) -> Budget {
    let (width, height) = img.dimensions();
    let rgb = img.to_rgb8();
    let mut coordinates = Vec::new();

    for y in 0..height {
        for x in 0..width {
            if is_pixel_noisy(&rgb, x, y) {
                coordinates.push((x, y));
            }
        }
    }

    // Each pixel stores 4 bits => N_max in bytes
    let n_max = (coordinates.len() * 4) / 8;

    Budget { coordinates, n_max }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    fn create_test_image(width: u32, height: u32, textured: bool) -> DynamicImage {
        let mut img = RgbImage::new(width, height);
        for y in 0..height {
            for x in 0..width {
                if textured {
                    let val = ((x + y * 7) * 13 % 256) as u8;
                    img.put_pixel(x, y, image::Rgb([val, val, val]));
                } else {
                    img.put_pixel(x, y, image::Rgb([128, 128, 128]));
                }
            }
        }
        DynamicImage::ImageRgb8(img)
    }

    fn create_edge_image() -> DynamicImage {
        let mut img = RgbImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                if x < 16 {
                    img.put_pixel(x, y, image::Rgb([0, 0, 0]));
                } else {
                    img.put_pixel(x, y, image::Rgb([255, 255, 255]));
                }
            }
        }
        DynamicImage::ImageRgb8(img)
    }

    #[test]
    fn test_textured_image_has_budget() {
        let img = create_test_image(64, 64, true);
        let budget = compute_budget(&img);
        assert!(budget.n_max > 0, "Textured image should have budget");
        assert!(!budget.coordinates.is_empty());
    }

    #[test]
    fn test_smooth_image_zero_budget() {
        let img = create_test_image(64, 64, false);
        let budget = compute_budget(&img);
        assert_eq!(
            budget.n_max, 0,
            "Smooth image should have zero budget"
        );
    }

    #[test]
    fn test_edge_pixels_detected() {
        let img = create_edge_image();
        let budget = compute_budget(&img);
        // Edge pixels at x=15,16 should be detected
        assert!(!budget.coordinates.is_empty(), "Edge image should have budget pixels");
        // Flat regions should NOT be included
        let flat_in_budget = budget.coordinates.iter().any(|&(x, y)| x < 13 || x > 18);
        assert!(!flat_in_budget, "Flat regions should not be in budget");
    }

    #[test]
    fn test_invariance_after_bit_modification() {
        let img = create_test_image(64, 64, true);
        let budget_before = compute_budget(&img);

        let mut modified = img.to_rgb8();
        for y in 0..64 {
            for x in 0..64 {
                let p = modified.get_pixel_mut(x, y);
                p[0] ^= 1;
                p[1] ^= 1;
                p[2] ^= 3;
            }
        }
        let modified_dynamic = DynamicImage::ImageRgb8(modified);
        let budget_after = compute_budget(&modified_dynamic);

        assert_eq!(
            budget_before.n_max, budget_after.n_max,
            "Budget must be invariant under LSB modifications"
        );
        assert_eq!(
            budget_before.coordinates.len(),
            budget_after.coordinates.len(),
            "Coordinate count must be invariant"
        );
    }
}
