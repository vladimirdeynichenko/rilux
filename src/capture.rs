//! Служебный режим для скриншотов документации (`scripts/docs/screenshots.*`).
//!
//! `RILUX_CAPTURE="кадр.png|шаги"` — программа выполняет шаги, сохраняет кадр
//! своего окна (только содержимое Rilux, без курсора и других окон) и закрывается.
//! Шаги через «;»: `size=1600x1000`, `wait=1.5`, `act=Compare`, `print=all:4`,
//! `zoom=12`, `more` (меню «…»), `shot`, `grab` (кадр в «кадр-N.png» без выхода).
//! Для проверок: `key=M` (или `key=Shift+M`, `key=Ctrl+Z`), `drag=x0,y0,x1,y1`
//! и `click=x,y` в точках окна, `dest=папка`, `name=имя`, `saveas=файл`.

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
    Grab,
    Input(Vec<Vec<egui::Event>>),
    Dest(PathBuf),
    Name(String),
    SaveAs(PathBuf),
}

pub struct Capture {
    out: PathBuf,
    steps: VecDeque<Step>,
    until: Option<Instant>,
    shooting: bool,
    /// Промежуточный кадр: программа после него продолжает сценарий.
    grabs: usize,
    grabbing: bool,
    inject: VecDeque<Vec<egui::Event>>,
}

fn key_events(v: &str) -> Option<Vec<Vec<egui::Event>>> {
    let (mut m, mut key) = (egui::Modifiers::NONE, None);
    for part in v.split('+') {
        match part {
            "Shift" => m.shift = true,
            "Ctrl" => {
                m.ctrl = true;
                m.command = true;
            }
            k => key = egui::Key::from_name(k),
        }
    }
    let ev = |pressed| egui::Event::Key { key: key.unwrap(), physical_key: None, pressed, repeat: false, modifiers: m };
    key.is_some().then(|| vec![vec![ev(true)], vec![ev(false)]])
}

fn pointer_events(v: &str) -> Option<Vec<Vec<egui::Event>>> {
    let n: Vec<f32> = v.split(',').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    let a = egui::pos2(*n.first()?, *n.get(1)?);
    let b = if n.len() == 4 { egui::pos2(n[2], n[3]) } else { a };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    let mut out = vec![vec![egui::Event::PointerMoved(a)], vec![egui::Event::PointerMoved(a)], vec![button(a, true)]];
    if a != b {
        out.extend((1..=8).map(|i| vec![egui::Event::PointerMoved(a + (b - a) * (i as f32 / 8.0))]));
    }
    out.push(vec![button(b, false)]);
    Some(out)
}

impl Capture {
    /// Подаёт события сценария; настоящая мышь в это время не мешает.
    pub fn inject(&mut self, raw: &mut egui::RawInput) {
        raw.events.retain(|e| matches!(e, egui::Event::Screenshot { .. }));
        if let Some(ev) = self.inject.pop_front() {
            raw.modifiers = ev
                .iter()
                .find_map(|e| match e {
                    egui::Event::Key { modifiers, .. } => Some(*modifiers),
                    _ => None,
                })
                .unwrap_or_default();
            raw.events.extend(ev);
        }
    }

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
                    "Update" => Action::Update,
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
                    "Crop" => Action::Crop,
                    "SaveAs" => Action::SaveAs,
                    "Mark" => Action::Mark,
                    "MarksDelete" => Action::MarksDelete,
                    _ => return None,
                }),
                "zoom" => Step::Zoom(v.parse().ok()?),
                "print" => Step::PrintAll(v.trim_start_matches("all:").parse().ok()?),
                "more" => Step::More,
                "shot" => Step::Shot,
                "grab" => Step::Grab,
                "key" => Step::Input(key_events(v)?),
                "drag" | "click" => Step::Input(pointer_events(v)?),
                "dest" => Step::Dest(PathBuf::from(v)),
                "name" => Step::Name(v.to_string()),
                "saveas" => Step::SaveAs(PathBuf::from(v)),
                _ => return None,
            };
            steps.push_back(step);
        }
        Some(Capture { out: PathBuf::from(out), steps, until: None, shooting: false, grabs: 0, grabbing: false, inject: VecDeque::new() })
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
                let out = if cap.grabbing {
                    let stem = cap.out.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    cap.out.with_file_name(format!("{stem}-{}.png", cap.grabs))
                } else {
                    cap.out.clone()
                };
                if let Err(e) = rgba.save(&out) {
                    eprintln!("capture: {e}");
                }
            }
            if cap.grabbing {
                cap.grabbing = false;
                return;
            }
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if cap.shooting || cap.grabbing || !cap.inject.is_empty() || cap.until.is_some_and(|t| Instant::now() < t) {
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
            Some(Step::Input(ev)) => cap.inject.extend(ev),
            Some(Step::Dest(d)) => self.dest_dir = Some(d),
            Some(Step::Name(n)) => {
                if let Some(r) = self.rename.as_mut() {
                    r.stem = n;
                }
            }
            Some(Step::SaveAs(p)) => self.export_to(p),
            Some(Step::Grab) => {
                cap.grabbing = true;
                cap.grabs += 1;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot);
            }
            Some(Step::Shot) => {
                cap.shooting = true;
                ctx.send_viewport_cmd(ViewportCommand::Screenshot);
            }
            None => ctx.send_viewport_cmd(ViewportCommand::Close),
        }
    }
}
