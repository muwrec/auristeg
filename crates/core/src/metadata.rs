use std::collections::HashMap;
use std::io::Read;

pub fn extract_jpeg_metadata(path: &str) -> Result<HashMap<String, String>, anyhow::Error> {
    let mut file = std::fs::File::open(path)?;
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;

    let mut metadata = HashMap::new();

    let mut offset = 2;
    while offset + 1 < data.len() {
        if data[offset] != 0xFF {
            break;
        }
        let marker = data[offset + 1];
        if marker == 0xD8 || marker == 0xD9 {
            offset += 2;
            continue;
        }
        if marker == 0x00 || marker == 0xFF {
            offset += 2;
            continue;
        }
        if offset + 3 >= data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[offset + 2], data[offset + 3]]) as usize;
        if seg_len < 2 {
            break;
        }
        if offset + 2 + seg_len > data.len() {
            break;
        }
        let seg_data = &data[offset + 2..offset + 2 + seg_len];

        if marker == 0xDA {
            break;
        }

        match marker {
            0xE1 => {
                let exif_str =
                    format!("EXIF({} bytes)", seg_data.len());
                let hex_dump = seg_data
                    .iter()
                    .take(64)
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ");
                metadata.insert(exif_str, hex_dump);
            }
            0xDB => {
                let tables_str =
                    format!("DQT({} bytes)", seg_data.len());
                let hex_dump = seg_data
                    .iter()
                    .take(32)
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ");
                metadata.insert(tables_str, hex_dump);
            }
            0xC0 | 0xC1 | 0xC2 => {
                let sof_str = format!("SOF({} bytes)", seg_data.len());
                let hex_dump = seg_data
                    .iter()
                    .take(16)
                    .map(|b| format!("{:02X}", b))
                    .collect::<Vec<_>>()
                    .join(" ");
                metadata.insert(sof_str, hex_dump);
            }
            _ => {}
        }

        offset += 2 + seg_len;
    }

    Ok(metadata)
}

pub fn embed_metadata_into_png(
    png_path: &str,
    metadata: &HashMap<String, String>,
) -> Result<(), anyhow::Error> {
    let png_file = std::fs::File::open(png_path)?;
    let decoder = png::Decoder::new(png_file);
    let mut reader = decoder.read_info()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf)?;

    let bytes = &buf[..info.buffer_size()];
    let (width, height) = reader.info().size();

    let mut encoder = png::Encoder::new(
        std::fs::File::create(png_path)?,
        width,
        height,
    );
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);

    for (key, value) in metadata {
        if key.len() <= 79 {
            let _ = encoder.add_text_chunk(
                key.to_string(),
                value.to_string(),
            );
        }
    }

    let mut writer = encoder.write_header()?;
    writer.write_image_data(bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_jpeg_no_file() {
        let result = extract_jpeg_metadata("/nonexistent/file.jpg");
        assert!(result.is_err());
    }

    #[test]
    fn test_embed_metadata_empty() {
        let meta = HashMap::new();
        let path = "/tmp/test_empty_meta.png";

        let mut img = image::RgbImage::new(2, 2);
        img.put_pixel(0, 0, image::Rgb([255, 0, 0]));
        img.save(path).unwrap();

        let result = embed_metadata_into_png(path, &meta);
        assert!(result.is_ok());
        let _ = std::fs::remove_file(path);
    }
}
