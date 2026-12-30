//! Окно «Сохранить как»: формат, размер, качество и вес будущего файла.

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, vec2, Align, Align2, Color32, Id, Layout, Margin, Order, Rect, RichText, Sense, Vec2,
};

use crate::edit::Xf;
use crate::export::{self, Format, Params};
use crate::theme::Palette;
use crate::ui::{pill, segmented};
use crate::view::{corner_uvs, textured_quad};
use crate::{file_name, human_size, Action, App, Msg};

const SCALES: [(u32, &str); 4] = [(100, "100%"), (75, "75%"), (50, "50%"), (25, "25%")];

enum Cmd {
    Estimate(Params),
    Save(Params, PathBuf),
}

pub struct ExportUi {
    pub path: PathBuf,
    /// Рамка обрезки в пикселях вида.
    pub crop: Option<[u32; 4]>,
    pub xf: Xf,
    /// Размер снимка до уменьшения.
    pub full: [u32; 2],
    pub params: Params,
    /// Вес файла для уже посчитанных параметров.
    pub weight: Option<(Params, Result<u64, String>)>,
    /// Вес исходного файла и качество, если это JPEG.
    origin: (u64, Option<u8>),
    /// Качество, выбранное программой, — в настройки не попадает.
    auto_quality: Option<u8>,
    asked: Option<Params>,
    changed: Instant,
    tx: mpsc::Sender<Cmd>,
    worker: Option<std::thread::JoinHandle<()>>,
}

/// Фоновый поток: один раз читает снимок и кодирует его с нужными параметрами.
fn worker(path: PathBuf, xf: Xf, crop: Option<[u32; 4]>, rx: mpsc::Receiver<Cmd>, tx: mpsc::Sender<Msg>, ctx: egui::Context) {
    let guard = |f: &dyn Fn() -> Result<Vec<u8>, String>| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(t!("сбой кодировщика", "the encoder failed").into()))
    };
    let src = std::panic::catch_unwind(|| export::load(&path, xf, crop)).unwrap_or_else(|_| Err(t!("сбой декодера", "the decoder failed").into()));
    let mut last: Option<(Params, Vec<u8>)> = None;
    while let Ok(mut cmd) = rx.recv() {
        // Пока считали прошлый вариант, параметры могли измениться не раз.
        while matches!(cmd, Cmd::Estimate(_)) {
            match rx.try_recv() {
                Ok(next) => cmd = next,
                Err(_) => break,
            }
        }
        let (params, out) = match cmd {
            Cmd::Estimate(p) => (p, None),
            Cmd::Save(p, out) => (p, Some(out)),
        };
        let mut err = None;
        if last.as_ref().map(|l| l.0) != Some(params) {
            last = None;
            match &src {
                Ok(s) => match guard(&|| export::encode(s, &params)) {
                    Ok(b) => last = Some((params, b)),
                    Err(e) => err = Some(e),
                },
                Err(e) => err = Some(e.clone()),
            }
        }
        let res = match (&last, err) {
            (Some((_, b)), _) => Ok(b),
            (None, e) => Err(e.unwrap_or_default()),
        };
        let msg = match out {
            None => Msg::Weight(path.clone(), params, res.map(|b| b.len() as u64)),
            Some(out) => {
                let r = res.and_then(|b| {
                    crate::edit::write_atomic(&out, |tmp| std::fs::write(tmp, b).map_err(|e| e.to_string()))
                        .map(|_| b.len() as u64)
                });
                Msg::Exported(out, r)
            }
        };
        let _ = tx.send(msg);
        ctx.request_repaint();
    }
}

/// «на 34% меньше исходного» и признак того, что файл стал тяжелее.
fn compare(new: u64, old: u64) -> (String, bool) {
    if new == old {
        return (t!("исходный уже хорошо сжат, сохранится как есть", "the original is already well compressed and will be saved as is").into(), false);
    }
    let k = new as f64 / old as f64;
    if k >= 1.995 {
        return (tf!("в {} раза тяжелее исходного", "{} times larger than the original", format!("{k:.1}").replace('.', t!(",", "."))), true);
    }
    let pct = ((k - 1.0).abs() * 100.0).round().max(1.0);
    if k < 1.0 { (tf!("на {pct:.0}% меньше исходного", "{pct:.0}% smaller than the original"), false) } else { (tf!("на {pct:.0}% тяжелее исходного", "{pct:.0}% larger than the original"), true) }
}

impl App {
    pub fn open_export(&mut self, ctx: &egui::Context) {
        let Some(cur) = &self.current else { return };
        let Ok(e) = &cur.content else { return };
        let crop = self.crop.as_ref().filter(|c| !c.is_full()).map(|c| c.pixels());
        let size = App::eff_size(e, self.xf);
        let full = crop.map(|c| [c[2], c[3]]).unwrap_or([size.x as u32, size.y as u32]);
        let path = cur.path.clone();
        let xf = self.xf;
        let file = std::fs::read(&path).unwrap_or_default();
        let source_q = export::jpeg_info(&file).map(|j| j.quality);
        // Выше исходного качества файл станет тяжелее, но не лучше.
        let auto_quality = source_q.map(|q| q.max(30)).filter(|q| *q < self.export_params.quality);
        let quality = auto_quality.unwrap_or(self.export_params.quality);
        let (tx, rx) = mpsc::channel();
        let (p, mtx, c) = (path.clone(), self.msg_tx.clone(), ctx.clone());
        let worker = std::thread::spawn(move || worker(p, xf, crop, rx, mtx, c));
        self.export = Some(ExportUi {
            path,
            crop,
            xf,
            full,
            params: Params { size: full, quality, ..self.export_params },
            origin: (file.len() as u64, source_q),
            auto_quality,
            weight: None,
            asked: None,
            changed: Instant::now(),
            tx,
            worker: Some(worker),
        });
    }

    pub fn export_dialog(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let mut acts = Vec::new();
        let preview = self.current.as_ref().and_then(|c| {
            let e = c.content.as_ref().ok()?;
            Some((e.texture_at(0.0).0.id(), App::eff_size(e, self.xf), e.has_alpha, e.frames.len() > 1))
        });
        let busy = self.busy;
        let Some(st) = &mut self.export else { return };
        let old = st.params;
        let screen = ctx.screen_rect();
        egui::Area::new(Id::new("export"))
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(screen.center() + vec2(0.0, (1.0 - a) * 12.0))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin::same(20.0)).rounding(16.0).show(ui, |ui| {
                    ui.set_width(400.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let title = if st.crop.is_some() { t!("Сохранить обрезанную копию", "Save a cropped copy") } else { t!("Сохранить как", "Save as") };
                    ui.label(RichText::new(title).size(18.0).color(pal.text));
                    let label = |ui: &mut egui::Ui, t: &str| {
                        ui.add_space(3.0);
                        ui.label(RichText::new(t).size(12.0).color(pal.text_dim));
                    };
                    if let Some((tex, size, _, _)) = preview.filter(|_| screen.height() >= 580.0) {
                        let (r, _) = ui.allocate_exact_size(vec2(400.0, 150.0), Sense::hover());
                        ui.painter().rect_filled(r, 10.0, pal.surface_hover);
                        let full = vec2(st.full[0] as f32, st.full[1] as f32);
                        let k = (r.shrink(8.0).width() / full.x).min(r.shrink(8.0).height() / full.y);
                        let c = st.crop.map_or([0.0, 0.0, 1.0, 1.0], |[x, y, w, h]| {
                            let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
                            [x / size.x, y / size.y, (x + w) / size.x, (y + h) / size.y]
                        });
                        textured_quad(ui.painter(), tex, Rect::from_center_size(r.center(), full * k), corner_uvs(false, c, st.xf), Color32::WHITE);
                    }
                    label(ui, t!("Формат", "Format"));
                    let names: Vec<&str> = Format::all().iter().map(|f| f.1).collect();
                    let sel = Format::all().iter().position(|f| f.0 == st.params.format).unwrap_or(0);
                    if let Some(i) = segmented(ui, pal, &names, sel, true) {
                        st.params.format = Format::all()[i].0;
                    }
                    if st.params.format.is_lossy() {
                        match st.origin.1 {
                            Some(q) => label(ui, &tf!("Качество (у исходного ≈ {q})", "Quality (original ≈ {q})")),
                            None => label(ui, t!("Качество", "Quality")),
                        }
                        ui.spacing_mut().slider_width = 320.0;
                        ui.add(egui::Slider::new(&mut st.params.quality, 30..=100));
                    }
                    label(ui, t!("Размер в точках", "Size in pixels"));
                    let [fw, fh] = st.full;
                    let scaled = |pct: u32| [(fw * pct / 100).max(1), (fh * pct / 100).max(1)];
                    let names: Vec<&str> = SCALES.iter().map(|s| s.1).collect();
                    let sel = SCALES.iter().position(|s| scaled(s.0) == st.params.size).unwrap_or(usize::MAX);
                    if let Some(i) = segmented(ui, pal, &names, sel, true) {
                        st.params.size = scaled(SCALES[i].0);
                    }
                    ui.horizontal(|ui| {
                        let link = |v: u32, from: u32, to: u32| ((v as f64 * to as f64 / from as f64).round() as u32).clamp(1, to);
                        let [mut w, mut h] = st.params.size;
                        if ui.add(egui::DragValue::new(&mut w).range(1..=fw).speed(4.0)).changed() {
                            st.params.size = [w, link(w, fw, fh)];
                        }
                        ui.label(RichText::new("×").color(pal.text_dim));
                        if ui.add(egui::DragValue::new(&mut h).range(1..=fh).speed(4.0)).changed() {
                            st.params.size = [link(h, fh, fw), h];
                        }
                        ui.label(RichText::new(t!("пропорции сохраняются", "proportions are kept")).size(12.0).color(pal.text_dim));
                    });
                    ui.checkbox(&mut st.params.keep_meta, t!("Сохранить данные съёмки (камера, дата, место)", "Keep photo details (camera, date, location)"));
                    let (_, _, alpha, animated) = preview.unwrap_or((egui::TextureId::default(), Vec2::ZERO, false, false));
                    if animated {
                        ui.label(RichText::new(t!("Из анимации сохранится только первый кадр.", "Only the first frame of the animation will be saved.")).size(12.0).color(pal.text_dim));
                    }
                    if alpha && st.params.format == Format::Jpeg {
                        ui.label(RichText::new(t!("В JPEG нет прозрачности: фон станет белым.", "JPEG has no transparency: the background will turn white.")).size(12.0).color(pal.text_dim));
                    }
                    ui.add_space(6.0);
                    let warn = Color32::from_rgb(222, 120, 40);
                    let (text, err, col) = match &st.weight {
                        Some((p, Ok(n))) if *p == st.params => {
                            let (note, heavier) = compare(*n, st.origin.0);
                            (format!("{} — {note}", human_size(*n)), false, if heavier { warn } else { pal.text })
                        }
                        Some((p, Err(e))) if *p == st.params => (tf!("Не получится: {e}", "Can't do this: {e}"), true, warn),
                        _ => (t!("Сжимаю и считаю вес…", "Compressing to get the file size…").to_string(), false, pal.text_dim),
                    };
                    ui.label(RichText::new(text).size(14.0).color(col));
                    if col == warn && !err && !st.params.format.is_lossy() {
                        let t = t!("Этот формат хранит каждую точку. Для фотографий легче JPEG и WebP.", "This format stores every pixel. JPEG and WebP give smaller files for photos.");
                        ui.label(RichText::new(t).size(12.0).color(pal.text_dim));
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let save = egui::Button::new(RichText::new(t!("Сохранить…", "Save…")).color(Color32::WHITE))
                                .fill(pal.accent)
                                .min_size(vec2(110.0, 32.0))
                                .rounding(9.0);
                            if ui.add_enabled(!busy && !err, save).clicked() {
                                acts.push(Action::ExportSave);
                            }
                            if ui.add(egui::Button::new(t!("Отмена", "Cancel")).min_size(vec2(84.0, 32.0)).rounding(9.0)).clicked() {
                                acts.push(Action::Escape);
                            }
                        });
                    });
                });
            });
        if st.params != old {
            st.changed = Instant::now();
        }
        // Вес считаем, когда ползунок остановился.
        if st.asked != Some(st.params) {
            if st.changed.elapsed() > Duration::from_millis(250) || st.asked.is_none() {
                st.asked = Some(st.params);
                let _ = st.tx.send(Cmd::Estimate(st.params));
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        let quality = if st.auto_quality == Some(st.params.quality) { self.export_params.quality } else { st.params.quality };
        self.export_params = Params { quality, ..st.params };
        self.actions.extend(acts);
    }

    /// Спрашивает имя и сохраняет.
    pub fn export_pick(&mut self) {
        let Some(st) = &self.export else { return };
        let format = st.params.format;
        let mut stem = st.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if st.crop.is_some() {
            stem.push_str(t!(" (обрезка)", " (cropped)"));
        }
        let dir = st.path.parent().map(PathBuf::from).unwrap_or_default();
        let suggested = export::unique(&dir.join(format!("{stem}.{}", format.ext())));
        let picked = rfd::FileDialog::new()
            .set_title(t!("Сохранить как", "Save as"))
            .set_directory(&dir)
            .set_file_name(file_name(&suggested))
            .add_filter(Format::all().iter().find(|f| f.0 == format).unwrap().1, &[format.ext()])
            .save_file();
        if let Some(out) = picked {
            self.export_to(out);
        }
    }

    pub fn export_to(&mut self, mut out: PathBuf) {
        let Some(mut st) = self.export.take() else { return };
        // Расширение соответствует формату; о замене такого файла система не спрашивала.
        if !st.params.format.accepts(&crate::loader::ext_of(&out)) {
            let name = format!("{}.{}", file_name(&out), st.params.format.ext());
            out = export::unique(&out.with_file_name(name));
        }
        self.busy = true;
        self.crop = None;
        self.show_toast(t!("Сохранение…", "Saving…"));
        let _ = st.tx.send(Cmd::Save(st.params, out));
        self.jobs.extend(st.worker.take());
    }
}
