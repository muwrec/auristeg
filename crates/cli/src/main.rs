use std::io::{Read, Write};

use clap::{Parser, Subcommand};

use auristeg_core::budget;
use auristeg_core::crypto;
use auristeg_core::stego;
use auristeg_core::stego::BITS_PER_PIXEL;
use auristeg_core::trajectory;
use image::GenericImageView;

#[derive(Parser)]
#[command(name = "auristeg")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Embed a message into an image
    Embed {
        input: String,
        output: String,
        password: String,
        #[arg(short = 'f', long)]
        message_file: Option<String>,
        #[arg(short = 'm', long)]
        message: Option<String>,
    },
    /// Extract a message from an image
    Extract {
        input: String,
        password: String,
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Show steganographic capacity of an image
    Info {
        input: String,
    },
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Commands::Embed { input, output, password, message_file, message } => {
            cmd_embed(input, output, password, message_file, message)
        }
        Commands::Extract { input, password, output } => {
            cmd_extract(input, password, output)
        }
        Commands::Info { input } => {
            cmd_info(input)
        }
    }
}

fn cmd_embed(
    input: String,
    output: String,
    password: String,
    message_file: Option<String>,
    message: Option<String>,
) -> anyhow::Result<()> {
    let msg = match (message_file, message) {
        (Some(f), None) => {
            if f == "-" {
                let mut buf = String::new();
                std::io::stdin().read_to_string(&mut buf)?;
                buf
            } else {
                std::fs::read_to_string(&f)?
            }
        }
        (None, Some(m)) => m,
        (None, None) => anyhow::bail!("Provide --message or --message-file"),
        (Some(_), Some(_)) => anyhow::bail!("Provide only one of --message or --message-file"),
    };

    let plaintext = msg.as_bytes();
    let key = crypto::hash_password(&password);
    let img = image::open(&input)?;
    let buds = budget::compute_budget(&img);
    let n_max = buds.n_max;
    let coords = buds.coordinates;

    if n_max == 0 {
        anyhow::bail!("Container unsuitable: zero steganographic capacity.");
    }

    let aes_key = crypto::derive_subkey(&key, b"aes-key");
    let traj_seed = crypto::derive_subkey(&key, b"trajectory");
    let pad_seed = crypto::derive_subkey(&key, b"padding");
    let wpc_seed = crypto::derive_subkey(&key, b"wpc-matrix");

    let (ciphertext, nonce, tag) = crypto::encrypt(&aes_key, plaintext)?;
    let actual_len = crypto::NONCE_LEN + 4 + ciphertext.len() + crypto::TAG_LEN;

    let total_pixels = coords.len();
    let max_payload_bytes = (total_pixels.saturating_sub(4)) * BITS_PER_PIXEL / 8;

    if actual_len > max_payload_bytes {
        anyhow::bail!("Payload {actual_len}B exceeds max capacity {max_payload_bytes}B");
    }

    // Adaptive padding: target spacing of 8-16 to distribute payload sparsely.
    // Padding only to reach target spacing, not to N_max.
    let actual_data_pixels = (actual_len * 8 + stego::BITS_PER_PIXEL - 1) / stego::BITS_PER_PIXEL;
    let target_spacing = 12;
    let target_pixels = (actual_data_pixels + 4) * target_spacing;
    let target_bytes = (target_pixels.min(total_pixels) * stego::BITS_PER_PIXEL) / 8;
    let padded_len = target_bytes.max(actual_len);

    let mut full = Vec::with_capacity(padded_len);
    full.extend_from_slice(&nonce);
    full.extend_from_slice(&(plaintext.len() as u32).to_le_bytes());
    full.extend_from_slice(&ciphertext);
    full.extend_from_slice(&tag);

    let padding_len = padded_len - full.len();
    if padding_len > 0 {
        let mut rng = crypto::seed_from_key(&pad_seed);
        let pad = crypto::pad_to_length(&mut rng, padding_len);
        full.extend_from_slice(&pad);
    }

    let traj = trajectory::generate_trajectory(&coords, &traj_seed);
    let stego_img = stego::embed_sparse_adaptive(&img, &traj, &full, &wpc_seed);

    // Recompute spacing exactly as embed_sparse_adaptive does
    let data_pixels = (full.len() * 8 + stego::BITS_PER_PIXEL - 1) / stego::BITS_PER_PIXEL;
    let header_pixels = 4;
    let needed_pixels = data_pixels + header_pixels;
    let spacing = (traj.len() / needed_pixels.max(1)).max(1).min(31);

    // Compute excluded coords (header + data pixels) for fluff
    let mut exclude_coords: Vec<(u32, u32)> = traj[..4].to_vec();
    for i in 0..data_pixels {
        exclude_coords.push(traj[4 + i * spacing]);
    }

    let fluff_seed = crypto::derive_subkey(&key, b"fluff");
    let stego_img = stego::post_fluff(&stego_img, &coords, &fluff_seed, 1, &exclude_coords);

    stego_img.save(&output)?;

    let touched_pixels = data_pixels + header_pixels;
    println!("msg={}B  actual={actual_len}B  padded={padded_len}B  padding={padding_len}B",
        plaintext.len()
    );
    println!("touches ~{touched_pixels}/{} pixels ({:.1}%)  spacing={}",
        traj.len(),
        100.0 * touched_pixels as f64 / traj.len().max(1) as f64,
        spacing
    );
    println!("Embedded into {output}");
    Ok(())
}

fn cmd_extract(
    input: String,
    password: String,
    output: Option<String>,
) -> anyhow::Result<()> {
    let key = crypto::hash_password(&password);
    let aes_key = crypto::derive_subkey(&key, b"aes-key");
    let traj_seed = crypto::derive_subkey(&key, b"trajectory");
    let wpc_seed = crypto::derive_subkey(&key, b"wpc-matrix");

    let img = image::open(&input)?;
    let buds = budget::compute_budget(&img);
    let coords = buds.coordinates;

    let traj = trajectory::generate_trajectory(&coords, &traj_seed);
    let payload = stego::extract_sparse_adaptive(&img, &traj, &wpc_seed);

    match crypto::decrypt_padded(&aes_key, &payload) {
        Ok(plaintext) => {
            let text = String::from_utf8_lossy(&plaintext);
            match output {
                Some(p) => std::fs::write(&p, &plaintext)?,
                None => println!("{text}"),
            }
        }
        Err(_) => {
            let noise = &payload[crypto::NONCE_LEN..];
            match output {
                Some(p) => std::fs::write(&p, noise)?,
                None => { let _ = std::io::stdout().write_all(noise); }
            }
        }
    }

    Ok(())
}

fn cmd_info(input: String) -> anyhow::Result<()> {
    let img = image::open(&input)?;
    let (w, h) = img.dimensions();
    let buds = budget::compute_budget(&img);
    let total_pixels = (w * h) as usize;
    let budget_pixels = buds.coordinates.len();
    let budget_pct = 100.0 * budget_pixels as f64 / total_pixels.max(1) as f64;

    // Max capacity (spacing=1, all budget pixels used)
    let max_bytes = (budget_pixels.saturating_sub(4)) * BITS_PER_PIXEL / 8;

    // Safe capacity (spacing=31, sparse embedding)
    let safe_pixels = budget_pixels / 31;
    let safe_bytes = (safe_pixels.saturating_sub(4)) * BITS_PER_PIXEL / 8;

    println!("Image: {}x{} ({} total pixels)", w, h, total_pixels);
    println!("Budget blocks: {} / {} ({:.1}%)",
        budget_pixels / 64, total_pixels / 64, budget_pct);
    println!("Budget pixels: {} / {} ({:.1}%)",
        budget_pixels, total_pixels, budget_pct);
    println!();
    println!("Max capacity (spacing=1):    {} bytes ({:.1} KB)", max_bytes, max_bytes as f64 / 1024.0);
    println!("Safe capacity (spacing=31):  {} bytes ({:.1} KB)", safe_bytes, safe_bytes as f64 / 1024.0);
    println!();
    if buds.n_max == 0 {
        println!("Container unsuitable: zero steganographic capacity.");
    } else {
        println!("Container suitable for steganography.");
    }
    Ok(())
}
