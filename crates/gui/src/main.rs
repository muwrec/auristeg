use eframe::egui;
use egui::{ColorImage, TextureHandle, TextureOptions, Vec2};

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0]),
        ..Default::default()
    };

    eframe::run_native(
        "AuriSteg - Bit Plane Visualizer",
        options,
        Box::new(|_cc| Box::new(AuriStegGui::default())),
    )
}

struct AuriStegGui {
    img_raw: Option<(Vec<u8>, u32, u32)>,
    texture: Option<TextureHandle>,
    bit_plane_texture: Option<TextureHandle>,
    channel: usize,
    bit: usize,
    mode: ViewMode,
    zoom: f32,
    pan: Vec2,
    status: String,
}

#[derive(PartialEq)]
enum ViewMode {
    Original,
    BitPlane,
}

impl Default for AuriStegGui {
    fn default() -> Self {
        Self {
            img_raw: None,
            texture: None,
            bit_plane_texture: None,
            channel: 2,
            bit: 0,
            mode: ViewMode::Original,
            zoom: 1.0,
            pan: Vec2::ZERO,
            status: "No image loaded.".to_owned(),
        }
    }
}

impl eframe::App for AuriStegGui {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.texture.is_none() {
            if let Some((raw, w, h)) = &self.img_raw {
                let ci = ColorImage::from_rgb([*w as usize, *h as usize], raw);
                self.texture = Some(ctx.load_texture(
                    "orig", ci, TextureOptions::NEAREST,
                ));
            }
        }
        if self.bit_plane_texture.is_none() {
            if let Some((raw, w, h)) = &self.img_raw {
                let bw = extract_bit_plane_from_raw(raw, *w, *h, self.channel, self.bit);
                let gi = ColorImage::from_gray([*w as usize, *h as usize], &bw);
                self.bit_plane_texture = Some(ctx.load_texture(
                    "bw", gi, TextureOptions::NEAREST,
                ));
            }
        }

        // ── scroll → zoom (consume event) ──
        let scroll_events: Vec<egui::Event> = ctx.input(|i| {
            i.events.iter()
                .filter(|e| matches!(e, egui::Event::Scroll(_)))
                .cloned()
                .collect()
        });
        for ev in &scroll_events {
            if let egui::Event::Scroll(v) = ev {
                if v.y != 0.0 {
                    let factor = if v.y > 0.0 { 1.1 } else { 1.0 / 1.1 };
                    self.zoom = (self.zoom * factor).clamp(0.05, 50.0);
                }
            }
        }

        // ── drag → pan ──
        let drag = ctx.input(|i| {
            let p = &i.pointer;
            if p.primary_down() || p.secondary_down() || p.middle_down() {
                p.delta()
            } else {
                Vec2::ZERO
            }
        });
        self.pan += drag;

        // ── layout ──
        egui::TopBottomPanel::top("controls").show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("Open Image").clicked() {
                    if let Some(path) = rfd::FileDialog::new()
                        .add_filter("Images", &["png", "jpg", "jpeg", "bmp"])
                        .pick_file()
                    {
                        match image::open(&path) {
                            Ok(img) => {
                                let w = img.width();
                                let h = img.height();
                                let raw = img.to_rgb8().into_raw();
                                self.img_raw = Some((raw, w, h));
                                self.zoom = 1.0;
                                self.pan = Vec2::ZERO;
                                self.mode = ViewMode::Original;
                                self.texture = None;
                                self.bit_plane_texture = None;
                                self.status = format!("Loaded: {}", path.display());
                            }
                            Err(e) => {
                                self.status = format!("Error: {}", e);
                            }
                        }
                    }
                }
                if ui.button("Original").clicked() {
                    self.mode = ViewMode::Original;
                    self.zoom = 1.0;
                    self.pan = Vec2::ZERO;
                    self.status = "Original view".to_owned();
                }
                if self.img_raw.is_some() {
                    ui.separator();
                    ui.label("Ch:");
                    for (i, ch) in ["R", "G", "B"].iter().enumerate() {
                        if ui.radio_value(&mut self.channel, i, *ch).clicked() {
                            self.mode = ViewMode::BitPlane;
                            self.bit_plane_texture = None;
                        }
                    }
                    ui.separator();
                    ui.label("Bit:");
                    for b in 0..8 {
                        if ui.radio_value(&mut self.bit, b, format!("LSB-{}", b)).clicked() {
                            self.mode = ViewMode::BitPlane;
                            self.bit_plane_texture = None;
                        }
                    }
                }
            });
        });

        egui::CentralPanel::default().show(ctx, |ui| {
            let canvas = ui.max_rect().shrink(2.0);
            ui.set_clip_rect(canvas);
            let painter = ui.painter();
            painter.rect_filled(canvas, 0.0, egui::Color32::from_black_alpha(240));

            if let Some(tex) = self.active_texture() {
                let ts = tex.size_vec2();
                let scaled = ts * self.zoom;
                let ir = egui::Rect::from_center_size(canvas.center() + self.pan, scaled);

                painter.image(tex.id(), ir, egui::Rect::from_min_max(
                    egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0),
                ), egui::Color32::WHITE);

                let desc = match self.mode {
                    ViewMode::Original => "Original".into(),
                    ViewMode::BitPlane => format!("{} LSB-{}", ["R", "G", "B"][self.channel], self.bit),
                };
                self.status = format!("{:.0}%  |  {}x{}  |  {}", self.zoom * 100.0, ts.x as u32, ts.y as u32, desc);
            } else {
                let _ = painter.text(canvas.center(), egui::Align2::CENTER_CENTER, "No image", egui::FontId::proportional(24.0), egui::Color32::GRAY);
            }
        });

        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.label(&self.status);
        });
    }
}

impl AuriStegGui {
    fn active_texture(&self) -> Option<&TextureHandle> {
        match self.mode {
            ViewMode::Original => self.texture.as_ref(),
            ViewMode::BitPlane => self.bit_plane_texture.as_ref(),
        }
    }
}

fn extract_bit_plane_from_raw(raw: &[u8], w: u32, h: u32, ch: usize, bit: usize) -> Vec<u8> {
    let len = (w * h) as usize;
    let mut data = vec![0u8; len];
    for i in 0..len {
        data[i] = if (raw[i * 3 + ch] >> bit) & 1 == 1 { 255 } else { 0 };
    }
    data
}
