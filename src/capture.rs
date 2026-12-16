//! Служебный режим для скриншотов документации (`scripts/docs/screenshots.*`).
//!
//! `RILUX_CAPTURE="кадр.png|шаги"` — программа выполняет шаги, сохраняет кадр
//! своего окна (только содержимое Rilux, без курсора и других окон) и закрывается.
//! Шаги через «;»: `size=1600x1000`, `wait=1.5`, `act=Compare`, `print=all:4`,
//! `zoom=12`, `more` (меню «…»), `shot`.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Id, ViewportCommand};

use crate::{Action, App};

enum Step {
    Size(f32, f32),
    Wait(f32),
    Act(Action),
    Zoom(f32),
    PrintAll(usize),
    More,
    Shot,
}

pub struct Capture {
    out: PathBuf,
    steps: VecDeque<Step>,
    until: Option<Instant>,
    shooting: bool,
}

impl Capture {
    pub fn from_env() -> Option<Self> {
        let spec = std::env::var("RILUX_CAPTURE").ok()?;
        let (out, script) = spec.split_once('|').unwrap_or((spec.as_str(), "wait=2;shot"));
        let mut steps = VecDeque::new();
        for s in script.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let (k, v) = s.split_once('=').unwrap_or((s, ""));
            let step = match k {
                "size" => {
                    let (w, h) = v.split_once('x')?;
                    Step::Size(w.parse().ok()?, h.parse().ok()?)
                }
                "wait" => Step::Wait(v.parse().ok()?),
                "act" => Step::Act(match v {
                    "Compare" => Action::Compare,
                    "Print" => Action::Print,
                    "Info" => Action::Info,
                    "Strip" => Action::Strip,
                    "Theme" => Action::Theme,
                    "Next" => Action::Next,
                    "Prev" => Action::Prev,
                    "Pixel" => Action::Pixel,
                    "Checker" => Action::Checker,
                    "RotCw" => Action::RotCw,
                    "Actual" => Action::Actual,
                    "ZoomIn" => Action::ZoomIn,
                    _ => return None,
                }),
                "zoom" => Step::Zoom(v.parse().ok()?),
                "print" => Step::PrintAll(v.trim_start_matches("all:").parse().ok()?),
                "more" => Step::More,
                "shot" => Step::Shot,
                _ => return None,
            };
            steps.push_back(step);
        }
        Some(Capture { out: PathBuf::from(out), steps, until: None, shooting: false })
    }
}

impl App {
    /// Один шаг сценария за кадр; вызывается из `update`.
    pub fn capture_tick(&mut self, ctx: &egui::Context) {
        let Some(cap) = self.capture.as_mut() else { return };
        // Панели не прячутся, пока идёт съёмка.
        self.last_activity = Instant::now();
        ctx.request_repaint_after(Duration::from_millis(16));

        let shot = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Screenshot { image, .. } => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(img) = shot {
            let [w, h] = img.size;
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
            if let Some(rgba) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                if let Err(e) = rgba.save(&cap.out) {
                    eprintln!("capture: {e}");
                }
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if cap.shooting || cap.until.is_some_and(|t| Instant::now() < t) {
            return;
        }
        cap.until = None;
        match cap.steps.pop_front() {
            Some(Step::Size(w, h)) => ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(w, h))),
            Some(Step::Wait(s)) => cap.until = Some(Instant::now() + Duration::from_secs_f32(s)),
            Some(Step::Act(a)) => self.actions.push(a),
            Some(Step::Zoom(z)) => self.zoom_to(z, None),
            Some(Step::PrintAll(n)) => {
                if let Some(p) = self.print_ui.as_mut() {
                    p.all = true;
                    p.page = 0;
                }
                self.print_opts.per_sheet = n;
            }
            Some(Step::More) => ctx.memory_mut(|m| m.open_popup(Id::new("more_popup"))),
            Some(Step::Shot) => {
                cap.shooting = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot);
            }
            None => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }
}
