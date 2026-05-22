use image::DynamicImage;
use rand::seq::SliceRandom;
use rand::Rng;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

pub fn generate_trajectory(
    coordinates: &[(u32, u32)],
    seed: &[u8; 32],
) -> Vec<(u32, u32)> {
    let mut rng = ChaCha20Rng::from_seed(*seed);
    let mut shuffled = coordinates.to_vec();
    shuffled.shuffle(&mut rng);
    shuffled
}

fn compute_pixel_variance(img: &DynamicImage, x: u32, y: u32, window: u32) -> f64 {
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let half = window / 2;
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;
    let mut count = 0u32;

    for dy in 0..window {
        for dx in 0..window {
            let nx = x.saturating_sub(half).saturating_add(dx);
            let ny = y.saturating_sub(half).saturating_add(dy);
            if nx < w && ny < h {
                let p = rgb.get_pixel(nx, ny);
                // Clear LSBs to match budget computation (invariant under embedding)
                let r = (p[0] & !1) as f64;
                let g = (p[1] & !1) as f64;
                let b = (p[2] & !3) as f64;
                let v = 0.299 * r + 0.587 * g + 0.114 * b;
                sum += v;
                sum_sq += v * v;
                count += 1;
            }
        }
    }

    if count == 0 {
        return 0.0;
    }
    let mean = sum / count as f64;
    (sum_sq / count as f64) - mean * mean
}

/// Weighted trajectory: pixels with moderate variance (50-150) are preferred,
/// extreme variance (>200) pixels are deprioritized.
pub fn generate_weighted_trajectory(
    coordinates: &[(u32, u32)],
    seed: &[u8; 32],
    img: &DynamicImage,
) -> Vec<(u32, u32)> {
    let mut rng = ChaCha20Rng::from_seed(*seed);

    // Compute weights based on local variance
    let weights: Vec<f64> = coordinates
        .iter()
        .map(|&(x, y)| {
            let var = compute_pixel_variance(img, x, y, 8);
            if var > 200.0 {
                0.5
            } else if var > 50.0 {
                1.5
            } else {
                1.0
            }
        })
        .collect();

    // Weighted random permutation via exponential variates
    // e_i = -ln(U_i) / w_i, sort ascending → weighted shuffle
    let mut keyed: Vec<(f64, (u32, u32))> = coordinates
        .iter()
        .zip(weights.iter())
        .map(|(&coord, &w)| {
            let u: f64 = rng.gen();
            let u = u.max(1e-15); // avoid log(0)
            let e = -u.ln() / w;
            (e, coord)
        })
        .collect();

    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    keyed.into_iter().map(|(_, coord)| coord).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trajectory_deterministic() {
        let coords = vec![(0u32, 0u32), (1, 1), (2, 2), (3, 3), (4, 4)];
        let seed = [0x42u8; 32];

        let traj1 = generate_trajectory(&coords, &seed);
        let traj2 = generate_trajectory(&coords, &seed);

        assert_eq!(traj1, traj2, "Trajectory must be deterministic");
    }

    #[test]
    fn test_trajectory_different_seed() {
        let coords = vec![(0u32, 0u32), (1, 1), (2, 2), (3, 3), (4, 4)];
        let seed1 = [0x42u8; 32];
        let seed2 = [0x24u8; 32];

        let traj1 = generate_trajectory(&coords, &seed1);
        let traj2 = generate_trajectory(&coords, &seed2);

        assert_ne!(traj1, traj2, "Different seeds must produce different trajectories");
    }

    #[test]
    fn test_trajectory_contains_all_coords() {
        let coords = vec![(0u32, 0u32), (1, 1), (2, 2), (3, 3), (4, 4)];
        let seed = [0x42u8; 32];

        let traj = generate_trajectory(&coords, &seed);
        assert_eq!(traj.len(), coords.len());

        for c in &coords {
            assert!(traj.contains(c), "All coords must be in trajectory");
        }
    }

    #[test]
    fn test_trajectory_shuffled() {
        let coords: Vec<(u32, u32)> = (0..100).map(|i| (i, i)).collect();
        let seed = [0x99u8; 32];

        let traj = generate_trajectory(&coords, &seed);
        let is_different = traj.iter().zip(coords.iter()).any(|(a, b)| a != b);
        assert!(is_different, "Trajectory should be shuffled");
    }

    #[test]
    fn test_weighted_trajectory_deterministic() {
        use image::RgbImage;
        let mut img = RgbImage::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let v = ((x + y * 7) * 13 % 256) as u8;
                img.put_pixel(x, y, image::Rgb([v, v, v]));
            }
        }
        let img = DynamicImage::ImageRgb8(img);
        let coords: Vec<_> = (0..64).flat_map(|y| (0..64).map(move |x| (x, y))).collect();
        let seed = [0x42u8; 32];

        let traj1 = generate_weighted_trajectory(&coords, &seed, &img);
        let traj2 = generate_weighted_trajectory(&coords, &seed, &img);
        assert_eq!(traj1, traj2, "Weighted trajectory must be deterministic");
    }

    #[test]
    fn test_weighted_trajectory_contains_all() {
        use image::RgbImage;
        let mut img = RgbImage::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let v = ((x + y * 7) * 13 % 256) as u8;
                img.put_pixel(x, y, image::Rgb([v, v, v]));
            }
        }
        let img = DynamicImage::ImageRgb8(img);
        let coords: Vec<_> = (0..32).flat_map(|y| (0..32).map(move |x| (x, y))).collect();
        let seed = [0x42u8; 32];

        let traj = generate_weighted_trajectory(&coords, &seed, &img);
        assert_eq!(traj.len(), coords.len());
        for c in &coords {
            assert!(traj.contains(c));
        }
    }
}
