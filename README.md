[![Русский](https://img.shields.io/badge/lang-ru-blue.svg)](README_RU.md)
[![MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-2021-orange.svg)](https://www.rust-lang.org)

```                                                                                   
    _   _   _   _____   _____   _____   _____   _____              
   / \ | | | | |_   _| | ____| | ____| |_   _| | ____|             
  / _ \| | | |   | |   |  _|   |  _|     | |   |  _|               
 / ___ \ |_| |   | |   | |___  | |___    | |   | |___              
/_/   \_\___/    |_|   |_____| |_____|   |_|   |_____|                                                   
```

# AuriSteg

**AuriSteg** — image steganography tool written in **Rust (edition 2021)**.  
Adaptive embedding into noisy pixel regions with AES-256-GCM encryption.

## Architecture

```
auristeg/
├── crates/
│   ├── core/     # Stego engine: budget, embed, extract, crypto, trajectory
│   ├── cli/      # Command-line interface (clap)
│   └── gui/      # Desktop bit-plane visualizer (egui/eframe)
└── examples/     # Sample images + embedded stego
```

- **`auristeg-core`** — platform-independent library. Handles pixel budget computation, sparse adaptive embedding/extraction, AES-256-GCM encryption, trajectory generation, metadata.
- **`auristeg-cli`** — CLI binary with embed / extract / info subcommands.
- **`auristeg-gui`** — Interactive bit-plane viewer. Open an image, inspect individual RGB channels and LSB planes (0–7) with zoom and pan.

## Specification

| Property              | Detail                                      |
|-----------------------|---------------------------------------------|
| Modifiable bits       | R:LSB, G:LSB, B:LSB+bit1 (3 bits/pixel)    |
| Budget                | Pixels with high local variance (≥16/25 in 5×5 window) |
| Trajectory            | Deterministic PRNG walk from password        |
| Embedding             | Sparse, adaptive spacing (1–31)             |
| Encryption            | AES-256-GCM + random padding                |
| Masking               | Post-fluff — random noise in unused pixels  |
| Password → keys       | SHA-256 derivation for AES, trajectory, padding, matrix |

## Installation

```bash
git clone https://github.com/muwrec/auristeg
cd auristeg
cargo build --release
```

> `cargo build --release` builds both CLI and GUI.  
> Build only CLI: `cargo build --release -p auristeg-cli`  
> Build only GUI: `cargo build --release -p auristeg-gui`

## Usage

### CLI

```bash
# Embed a message
auristeg-cli embed input.jpg output.png "password" -m "secret message"

# Embed from file
auristeg-cli embed input.jpg output.png "password" -f message.txt

# Extract a message
auristeg-cli extract image.png "password"

# Show image capacity
auristeg-cli info image.png
```

### GUI

```bash
auristeg-gui
```

Controls:
- **Open Image** — load a PNG/JPG/BMP
- **Original** — view original
- **Ch** — switch R/G/B channel
- **Bit** — select bit plane (LSB-0 … LSB-7)
- **Scroll** — zoom
- **Drag** — pan

## Examples

```bash
# Extract from a sample
auristeg-cli extract examples/meme_stego.png "stwong_passwowd:3"
```

## Known issue

On UI screenshots and uniform images the budget algorithm may fail to find enough noisy pixels, causing data to land in flat regions and making steganography detectable. Use textured photographs for best results.

## License

[MIT](LICENSE)
