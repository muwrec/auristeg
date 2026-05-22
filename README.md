[![Русский](https://img.shields.io/badge/lang-ru-blue.svg)](README_RU.md)

# AuriSteg

AuriSteg is a steganographic tool for hiding messages inside images. It uses adaptive data distribution across noisy image regions with statistical distortion control.

## Specification

- **Modifiable bits:** R:LSB, G:LSB, B:LSB+bit1 (3 bits per pixel)
- **Budget:** pixels with sufficient local variance (anti-aliased edges, textures, sensor noise)
- **Trajectory:** deterministic pseudo-random walk over budget pixels derived from the password
- **Sparse embedding:** data is distributed with adaptive spacing (1–31) to minimize visible artifacts
- **Encryption:** AES-256-GCM + padding to uniform length
- **Fluff:** post-embedding of random noise into unused noisy pixels for masking

## Installation

```bash
git clone https://github.com/muwrec/auristeg
cd auristeg
cargo build --release
```

> **Note:** `cargo build --release` builds both CLI and GUI. To build only the CLI: `cargo build --release -p auristeg-cli`; only the GUI: `cargo build --release -p auristeg-gui`.

## Usage

### CLI

```bash
# Embed a message
cargo run --release --bin auristeg-cli -- embed input.jpg output.png "password" -m "secret message"

# Embed from file
cargo run --release --bin auristeg-cli -- embed input.jpg output.png "password" -f message.txt

# Extract a message
cargo run --release --bin auristeg-cli -- extract image.png "password"

# Show image capacity
cargo run --release --bin auristeg-cli -- info image.png
```

### GUI (bit plane visualizer)

```bash
cargo run --release --bin auristeg-gui
```

The GUI lets you view the original image and individual bit planes (R/G/B, LSB-0 … LSB-7) with zoom and pan.

## Examples

The `examples/` directory contains test images with embedded messages:

```
examples/
├── info.md              # password and message
├── meme_stego.png
├── photo_1_stego.png
├── photo_2_stego.png
└── ui_stego.png
```

```bash
# Extract from an example
cargo run --release --bin auristeg-cli -- extract examples/meme_stego.png "stwong_passwowd:3"
```

## Known issue

On UI screenshots and images with large uniform areas (e.g. interface screenshots), the algorithm struggles to find enough noisy pixels for embedding. Due to the budget shortage, data may end up in flat homogeneous regions, making steganography detectable. Photos with rich texture (natural scenery, cityscapes) are recommended.

## Project structure

The project is split into three crates:

- **`auristeg-core`** — library: crypto, stego, budget, trajectory, metadata
- **`auristeg-cli`** — command-line interface
- **`auristeg-gui`** — desktop GUI (egui/eframe)
