//! Оверлеи: панель инструментов, меню «Ещё», лента миниатюр, панель
//! сведений с гистограммой, всплывающие сообщения, подтверждение удаления.

use std::time::Duration;

use eframe::egui::{
    self, epaint::RectShape, epaint::Shadow, pos2, vec2, Align, Align2, Color32, CursorIcon,
    FontFamily, FontId, Id, Layout, Margin, Order, Pos2, Rect, Response, RichText, Rounding, Sense,
    Shape, Stroke, Ui, Vec2,
};

use crate::loader::SortKey;
use crate::theme::{self, Palette};
use crate::{file_name, human_size, Action, App, IDLE_HIDE, SLIDE_INTERVALS, UNDO_WINDOW};

pub const INFO_W: f32 = 320.0;
const TOOLBAR_H: f32 = 46.0;
const STRIP_ITEM: f32 = 64.0;
const STRIP_GAP: f32 = 6.0;
const STRIP_PAD: f32 = 8.0;

#[derive(Clone, Copy)]
pub enum Icon {
    Open,
    Prev,
    Next,
    ZoomIn,
    ZoomOut,
    Fit,
    RotCw,
    RotCcw,
    Print,
    Full,
    Window,
    Photo,
    Warning,
    Delete,
    Info,
    Strip,
    More,
    Close,
    Crop,
    Star,
    StarFill,
    StarOff,
    Free,
    Swap,
    Save,
    SaveCopy,
    CopyTo,
    MoveTo,
    Filter,
    Undo,
    Portrait,
    Landscape,
}

impl Icon {
    /// Глиф в Segoe Fluent Icons / MDL2 Assets.
    fn glyph(self) -> char {
        match self {
            Icon::Open => '\u{E838}',
            Icon::Prev => '\u{E76B}',
            Icon::Next => '\u{E76C}',
            Icon::ZoomIn => '\u{E8A3}',
            Icon::ZoomOut => '\u{E71F}',
            Icon::Fit => '\u{E9A6}',
            Icon::RotCw | Icon::RotCcw => ' ',
            Icon::Print => '\u{E749}',
            Icon::Full => '\u{E740}',
            Icon::Window => '\u{E73F}',
            Icon::Photo => '\u{E91B}',
            Icon::Warning => '\u{E7BA}',
            Icon::Delete => '\u{E74D}',
            Icon::Info => '\u{E946}',
            Icon::Strip => '\u{E8A9}',
            Icon::More => '\u{E712}',
            Icon::Close => '\u{E711}',
            Icon::Crop => '\u{E7A8}',
            Icon::Star => '\u{E734}',
            Icon::StarFill => '\u{E735}',
            Icon::Swap => '\u{E8AB}',
            Icon::Save => '\u{E74E}',
            Icon::SaveCopy => '\u{E792}',
            Icon::CopyTo => '\u{E8C8}',
            Icon::MoveTo => '\u{E8DE}',
            Icon::Filter => '\u{E71C}',
            Icon::Undo => '\u{E7A7}',
            Icon::Free | Icon::Portrait | Icon::Landscape | Icon::StarOff => ' ',
        }
    }
}

pub fn paint_icon(p: &egui::Painter, icons: bool, c: Pos2, icon: Icon, size: f32, color: Color32) {
    match icon {
        Icon::RotCw | Icon::RotCcw => paint_rotate(p, c, size * 0.45, color, matches!(icon, Icon::RotCw)),
        _ => {
            // Для этих значков в шрифте нет подходящих — рисуем сами.
            let own = matches!(icon, Icon::Free | Icon::Portrait | Icon::Landscape | Icon::StarOff);
            if icons && !own {
                let g = icon.glyph();
                p.text(c, Align2::CENTER_CENTER, g, FontId::new(size, FontFamily::Name("icons".into())), color);
            } else {
                paint_vector(p, c, icon, size, color);
            }
        }
    }
}

/// Контурные значки для систем без Segoe Fluent Icons (macOS, Linux).
/// Координаты — в сетке 16×16 с центром в `c`; масштаб задаёт `size`.
fn paint_vector(p: &egui::Painter, c: Pos2, icon: Icon, size: f32, color: Color32) {
    let u = size / 16.0;
    let at = |x: f32, y: f32| c + vec2(x, y) * u;
    let st = Stroke::new((1.5 * u).max(1.0), color);
    let line = |pts: &[(f32, f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    let closed = |pts: &[(f32, f32)]| {
        p.add(Shape::closed_line(pts.iter().map(|&(x, y)| at(x, y)).collect(), st));
    };
    let rect = |x0: f32, y0: f32, x1: f32, y1: f32, r: f32| {
        p.rect_stroke(Rect::from_two_pos(at(x0, y0), at(x1, y1)), r * u, st);
    };
    let dot = |x: f32, y: f32, r: f32| {
        p.circle_filled(at(x, y), r * u, color);
    };
    match icon {
        Icon::Open => {
            closed(&[(-7.0, -5.0), (-2.5, -5.0), (-1.0, -3.2), (7.0, -3.2), (7.0, 5.5), (-7.0, 5.5)]);
            line(&[(-7.0, -0.8), (7.0, -0.8)]);
        }
        Icon::Prev => line(&[(2.5, -5.5), (-3.0, 0.0), (2.5, 5.5)]),
        Icon::Next => line(&[(-2.5, -5.5), (3.0, 0.0), (-2.5, 5.5)]),
        Icon::ZoomIn | Icon::ZoomOut => {
            p.circle_stroke(at(-1.5, -1.5), 5.0 * u, st);
            line(&[(2.2, 2.2), (6.5, 6.5)]);
            line(&[(-4.0, -1.5), (1.0, -1.5)]);
            if matches!(icon, Icon::ZoomIn) {
                line(&[(-1.5, -4.0), (-1.5, 1.0)]);
            }
        }
        Icon::Fit => {
            rect(-7.0, -5.5, 7.0, 5.5, 2.0);
            line(&[(-4.0, -2.5), (-4.0, 2.5)]);
            line(&[(4.0, -2.5), (4.0, 2.5)]);
        }
        Icon::Print => {
            line(&[(-4.0, -2.0), (-4.0, -6.5), (4.0, -6.5), (4.0, -2.0)]);
            line(&[(-4.0, 3.5), (-7.0, 3.5), (-7.0, -2.0), (7.0, -2.0), (7.0, 3.5), (4.0, 3.5)]);
            rect(-4.0, 1.0, 4.0, 6.5, 0.5);
            dot(4.6, 0.2, 0.9);
        }
        Icon::Full => {
            line(&[(-7.0, -3.0), (-7.0, -6.0), (-4.0, -6.0)]);
            line(&[(4.0, -6.0), (7.0, -6.0), (7.0, -3.0)]);
            line(&[(7.0, 3.0), (7.0, 6.0), (4.0, 6.0)]);
            line(&[(-4.0, 6.0), (-7.0, 6.0), (-7.0, 3.0)]);
        }
        Icon::Window => {
            line(&[(-7.0, -2.5), (-3.5, -2.5), (-3.5, -6.0)]);
            line(&[(3.5, -6.0), (3.5, -2.5), (7.0, -2.5)]);
            line(&[(7.0, 2.5), (3.5, 2.5), (3.5, 6.0)]);
            line(&[(-3.5, 6.0), (-3.5, 2.5), (-7.0, 2.5)]);
        }
        Icon::Photo => {
            rect(-7.0, -5.5, 7.0, 5.5, 1.5);
            line(&[(-7.0, 4.0), (-2.0, -1.0), (1.5, 2.5), (3.5, 0.5), (7.0, 4.0)]);
            dot(3.0, -2.5, 1.3);
        }
        Icon::Warning => {
            closed(&[(0.0, -6.5), (7.5, 6.0), (-7.5, 6.0)]);
            line(&[(0.0, -2.0), (0.0, 1.8)]);
            dot(0.0, 3.9, 0.9);
        }
        Icon::Delete => {
            line(&[(-6.5, -4.0), (6.5, -4.0)]);
            line(&[(-2.2, -4.0), (-2.2, -6.5), (2.2, -6.5), (2.2, -4.0)]);
            line(&[(-4.8, -4.0), (-4.0, 6.5), (4.0, 6.5), (4.8, -4.0)]);
            line(&[(-1.5, -1.0), (-1.5, 3.8)]);
            line(&[(1.5, -1.0), (1.5, 3.8)]);
        }
        Icon::Info => {
            p.circle_stroke(c, 7.0 * u, st);
            line(&[(0.0, -0.8), (0.0, 4.0)]);
            dot(0.0, -3.4, 0.95);
        }
        Icon::Strip => {
            rect(-7.0, -4.0, -2.6, 4.0, 1.0);
            rect(-2.2, -4.0, 2.2, 4.0, 1.0);
            rect(2.6, -4.0, 7.0, 4.0, 1.0);
        }
        Icon::More => {
            for x in [-5.0, 0.0, 5.0] {
                dot(x, 0.0, 1.3);
            }
        }
        Icon::Close => {
            line(&[(-5.0, -5.0), (5.0, 5.0)]);
            line(&[(5.0, -5.0), (-5.0, 5.0)]);
        }
        Icon::Crop => {
            line(&[(-4.0, -7.0), (-4.0, 4.0), (7.0, 4.0)]);
            line(&[(-7.0, -4.0), (4.0, -4.0), (4.0, 7.0)]);
        }
        Icon::Free => {
            // Пунктирная рамка: выделение любой формы.
            for s in [-1.0, 1.0] {
                for (a, b) in [(-7.0, -4.0), (-1.6, 1.6), (4.0, 7.0)] {
                    line(&[(a, 5.5 * s), (b, 5.5 * s)]);
                }
                line(&[(7.0 * s, -5.5), (7.0 * s, -3.0)]);
                line(&[(7.0 * s, -1.2), (7.0 * s, 1.2)]);
                line(&[(7.0 * s, 3.0), (7.0 * s, 5.5)]);
            }
        }
        Icon::Portrait => rect(-4.5, -6.5, 4.5, 6.5, 1.5),
        Icon::Landscape => rect(-6.5, -4.5, 6.5, 4.5, 1.5),
        Icon::Swap => {
            line(&[(-6.5, -3.0), (6.5, -3.0)]);
            line(&[(3.5, -6.0), (6.5, -3.0), (3.5, 0.0)]);
            line(&[(6.5, 3.5), (-6.5, 3.5)]);
            line(&[(-3.5, 0.5), (-6.5, 3.5), (-3.5, 6.5)]);
        }
        Icon::Save | Icon::SaveCopy => {
            closed(&[(-6.0, -6.0), (3.5, -6.0), (6.0, -3.5), (6.0, 6.0), (-6.0, 6.0)]);
            line(&[(-3.0, -6.0), (-3.0, -2.5), (2.0, -2.5), (2.0, -6.0)]);
            if matches!(icon, Icon::Save) {
                line(&[(-3.5, 6.0), (-3.5, 1.0), (3.5, 1.0), (3.5, 6.0)]);
            } else {
                line(&[(-3.0, 2.0), (3.0, 2.0)]);
                line(&[(0.0, -1.0), (0.0, 5.0)]);
            }
        }
        Icon::CopyTo => {
            rect(-3.0, -3.0, 6.0, 6.5, 1.5);
            line(&[(-5.5, 3.0), (-5.5, -6.0), (3.0, -6.0)]);
        }
        Icon::MoveTo => {
            line(&[(-7.0, 0.0), (-7.0, -5.0), (-2.5, -5.0), (-1.0, -3.2), (7.0, -3.2), (7.0, 5.5), (-1.0, 5.5)]);
            line(&[(-7.0, 3.0), (1.5, 3.0)]);
            line(&[(-1.0, 0.5), (1.5, 3.0), (-1.0, 5.5)]);
        }
        Icon::Filter => closed(&[(-6.5, -5.5), (6.5, -5.5), (1.5, 0.5), (1.5, 6.0), (-1.5, 4.0), (-1.5, 0.5)]),
        Icon::Undo => {
            line(&[(-2.5, -6.5), (-6.0, -3.0), (-2.5, 0.5)]);
            line(&[(-6.0, -3.0), (2.0, -3.0), (5.0, -1.8), (6.3, 1.0), (5.0, 3.8), (2.0, 5.0), (-3.0, 5.0)]);
        }
        Icon::Star | Icon::StarFill | Icon::StarOff => {
            let pt = |i: usize, r: f32| {
                let a = (i as f32 * 36.0 - 90.0).to_radians();
                (a.cos() * r, a.sin() * r + 0.5)
            };
            let pts: Vec<(f32, f32)> = (0..10).map(|i| pt(i, if i % 2 == 0 { 7.5 } else { 3.2 })).collect();
            if matches!(icon, Icon::StarFill) {
                // Звезда невыпуклая: заливаем её лучами из центра.
                for i in 0..5 {
                    let (a, b, d) = (pts[(i * 2 + 9) % 10], pts[i * 2], pts[i * 2 + 1]);
                    p.add(Shape::convex_polygon(vec![at(0.0, 0.5), at(a.0, a.1), at(b.0, b.1), at(d.0, d.1)], color, Stroke::NONE));
                }
            }
            closed(&pts);
            if matches!(icon, Icon::StarOff) {
                line(&[(-6.5, -6.5), (6.5, 6.5)]);
            }
        }
        Icon::RotCw | Icon::RotCcw => {}
    }
}

pub fn icon_button(ui: &mut Ui, icons: bool, icon: Icon, tip: &str, enabled: bool, pal: &Palette) -> Response {
    icon_button_on(ui, icons, icon, tip, enabled, false, pal)
}

/// Главное действие панели: значок на цветном фоне.
pub fn icon_primary(ui: &mut Ui, icons: bool, icon: Icon, tip: &str, enabled: bool, pal: &Palette) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(44.0, 36.0), sense);
    let k = if !enabled { 0.4 } else if resp.hovered() { 0.85 } else { 1.0 };
    ui.painter().rect_filled(rect.shrink(2.0), 9.0, pal.accent.gamma_multiply(k));
    paint_icon(ui.painter(), icons, rect.center(), icon, 16.0, Color32::WHITE);
    resp.on_hover_text(keys(tip))
}

pub fn icon_button_on(ui: &mut Ui, icons: bool, icon: Icon, tip: &str, enabled: bool, on: bool, pal: &Palette) -> Response {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(36.0, 36.0), sense);
    let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && enabled, 0.12);
    if on {
        ui.painter().rect_filled(rect.shrink(2.0), 9.0, pal.accent.gamma_multiply(0.16));
    }
    if h > 0.0 {
        ui.painter().rect_filled(rect.shrink(2.0), 9.0, pal.hover.gamma_multiply(h));
    }
    let pressed = resp.is_pointer_button_down_on() && enabled;
    let color = if !enabled {
        pal.text_dim.gamma_multiply(0.45)
    } else if on {
        pal.accent
    } else {
        pal.text
    };
    let size = if pressed { 15.0 } else { 16.0 };
    paint_icon(ui.painter(), icons, rect.center(), icon, size, color);
    resp.on_hover_text(keys(tip))
}

pub fn pill(pal: &Palette) -> egui::Frame {
    egui::Frame::none()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0_f32, pal.stroke))
        .rounding(14.0)
        .shadow(Shadow { offset: vec2(0.0, 8.0), blur: 28.0, spread: 0.0, color: pal.shadow })
        .inner_margin(Margin::symmetric(6.0, 5.0))
}

pub fn separator(ui: &mut Ui, pal: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(11.0, 36.0), Sense::hover());
    ui.painter().line_segment(
        [r.center_top() + vec2(0.0, 10.0), r.center_bottom() - vec2(0.0, 10.0)],
        Stroke::new(1.0_f32, pal.stroke),
    );
}

/// Круговая стрелка поворота (рисуется вручную — в шрифтах нет пары CW/CCW).
fn paint_rotate(p: &egui::Painter, c: Pos2, r: f32, color: Color32, cw: bool) {
    let mirror = |v: Vec2| if cw { v } else { vec2(-v.x, v.y) };
    let (a0, a1) = ((-240.0f32).to_radians(), 0.0f32);
    let n = 28;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let t = a0 + (a1 - a0) * i as f32 / n as f32;
            c + mirror(vec2(t.cos(), t.sin()) * r)
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(1.6_f32, color)));
    let end = vec2(a1.cos(), a1.sin()) * r;
    let tan = mirror(vec2(-a1.sin(), a1.cos()));
    let nrm = vec2(-tan.y, tan.x);
    let e = c + mirror(end);
    let tip = e + tan * 3.2;
    let l = e - tan * 1.6 + nrm * 3.4;
    let rr = e - tan * 1.6 - nrm * 3.4;
    p.add(Shape::convex_polygon(vec![tip, l, rr], color, Stroke::NONE));
}

#[allow(clippy::too_many_arguments)]
fn tool(ui: &mut Ui, icons: bool, pal: &Palette, acts: &mut Vec<Action>, icon: Icon, tip: &str, en: bool, act: Action) {
    if icon_button(ui, icons, icon, tip, en, pal).clicked() {
        acts.push(act);
    }
}

use crate::theme::keys;

fn menu_item(ui: &mut Ui, text: &str, hint: &str, enabled: bool) -> bool {
    let btn = egui::Button::new(text).shortcut_text(keys(hint)).frame(false);
    ui.add_enabled(enabled, btn).clicked()
}

fn section(ui: &mut Ui, pal: &Palette, title: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(title).size(12.0).color(pal.text_dim).strong());
    ui.add_space(4.0);
}

fn exif_date(v: &str) -> String {
    for fmt in ["%Y-%m-%d %H:%M:%S", "%Y:%m:%d %H:%M:%S"] {
        if let Ok(d) = chrono::NaiveDateTime::parse_from_str(v, fmt) {
            return d.format(t!("%d.%m.%Y, %H:%M:%S", "%Y-%m-%d, %H:%M:%S")).to_string();
        }
    }
    v.to_string()
}

pub fn open_url(url: &str) {
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(url).spawn();
    #[cfg(target_os = "macos")]
    crate::macos::open_url(url);
    #[cfg(all(unix, not(target_os = "macos")))]
    crate::linux::open_url(url);
}

impl App {
    /// Нижняя граница свободного места над панелью инструментов и лентой.
    fn stack_bottom(&self) -> f32 {
        if self.crop.is_some() {
            return self.canvas.bottom();
        }
        let base = self.area.bottom() - 18.0 - TOOLBAR_H - 10.0;
        if self.strip_rect.is_positive() {
            self.strip_rect.top() - 10.0
        } else {
            base
        }
    }

    pub fn overlays(&mut self, ctx: &egui::Context, pal: &Palette) {
        let hover = ctx.input(|i| i.pointer.hover_pos());
        let over = |r: Rect| hover.is_some_and(|p| r.expand(10.0).contains(p));
        let over_bar = over(self.toolbar_rect) || over(self.strip_rect) || over(self.marks_rect);
        let has_img = self.entry().is_some();
        let idle = self.last_activity.elapsed().as_secs_f32();
        let popup = ctx.memory(|m| m.is_popup_open(Id::new("more_popup")));
        let modal = self.modal_open();
        let visible = !modal && (!has_img || over_bar || idle < IDLE_HIDE || self.busy || popup);
        if visible && has_img && !over_bar {
            ctx.request_repaint_after(Duration::from_secs_f32((IDLE_HIDE - idle).max(0.05)));
        }
        if self.crop.is_some() {
            self.toolbar_rect = Rect::NOTHING;
            self.strip_rect = Rect::NOTHING;
            self.marks_rect = Rect::NOTHING;
            if !modal {
                self.crop_bar(ctx, pal);
            }
            self.toasts(ctx, pal);
            return;
        }
        let a = ctx.animate_bool_with_time(Id::new("overlay"), visible, 0.28);
        if !visible && a < 0.01 && (self.fullscreen || self.slideshow.is_some()) && hover.is_some() && !modal {
            ctx.set_cursor_icon(CursorIcon::None);
        }
        if a > 0.01 && !modal {
            self.info_chip(ctx, pal, a);
            self.update_notice(ctx, pal, a);
            self.marks_bar(ctx, pal, a);
            self.toolbar(ctx, pal, a);
            let sa = ctx.animate_bool_with_time(Id::new("strip_t"), self.show_strip && self.files.len() > 1, 0.22);
            if sa > 0.01 {
                self.filmstrip(ctx, pal, a * sa);
            } else {
                self.strip_rect = Rect::NOTHING;
            }
            self.nav_arrows(ctx, pal, a, hover);
        } else {
            self.toolbar_rect = Rect::NOTHING;
            self.strip_rect = Rect::NOTHING;
            self.marks_rect = Rect::NOTHING;
        }
        if !modal {
            self.undo_bar(ctx, pal);
        }
        self.toasts(ctx, pal);
    }

    fn info_chip(&self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let Some(cur) = &self.current else { return };
        let name = file_name(&cur.path);
        let meta = match &cur.content {
            Ok(e) => format!(
                "{} × {}   ·   {}   ·   {}",
                e.orig.x as u32,
                e.orig.y as u32,
                human_size(e.file_size),
                e.format
            ),
            Err(_) => t!("ошибка", "error").into(),
        };
        let counter = (self.files.len() > 1).then(|| format!("{} / {}", self.index + 1, self.files.len()));
        let max_w = (self.area.width() - 40.0).max(200.0);
        let badge = if let Some(s) = &self.slideshow {
            Some(if s.paused { t!("⏸ пауза", "⏸ paused") } else { t!("▶ слайд-шоу", "▶ slideshow") })
        } else if self.compare.is_some() {
            Some(t!("сравнение", "compare"))
        } else {
            None
        };
        egui::Area::new(Id::new("info"))
            .fixed_pos(self.area.min + vec2(14.0, 14.0))
            .order(Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin::symmetric(14.0, 8.0)).show(ui, |ui| {
                    ui.set_max_width(max_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 14.0;
                        if self.is_marked() {
                            let (r, _) = ui.allocate_exact_size(vec2(14.0, 16.0), Sense::hover());
                            paint_icon(ui.painter(), self.has_icons, r.center(), Icon::StarFill, 14.0, pal.accent);
                        }
                        ui.add(egui::Label::new(RichText::new(name).color(pal.text).size(14.5)).truncate());
                        ui.label(RichText::new(meta).color(pal.text_dim).size(13.0));
                        if let Some(c) = counter {
                            ui.label(RichText::new(c).color(pal.accent).size(13.0));
                        }
                        if let Some(b) = badge {
                            ui.label(RichText::new(b).color(pal.accent).size(13.0));
                        }
                    });
                });
            });
    }

    fn toolbar(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let has = self.entry().is_some();
        let multi = self.files.len() > 1;
        // Узкое окно (или открыта панель сведений): прячем то, что есть в меню и на клавишах.
        let compact = self.area.width() < 700.0;
        let tiny = self.area.width() < 470.0;
        let roomy = self.area.width() >= 780.0;
        let marked = self.is_marked();
        let zoom_text = format!("{:.0}%", self.target_zoom * 100.0);
        let icons = self.has_icons;
        let mut acts = Vec::new();
        let pos = pos2(self.area.center().x, self.area.bottom() - 18.0);
        let resp = egui::Area::new(Id::new("toolbar"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(2.0, 0.0);
                        let acts = &mut acts;
                        tool(ui, icons, pal, acts, Icon::Open, t!("Открыть  (Ctrl+O)", "Open  (Ctrl+O)"), true, Action::Open);
                        separator(ui, pal);
                        tool(ui, icons, pal, acts, Icon::Prev, t!("Предыдущее  (←)", "Previous  (←)"), multi, Action::Prev);
                        tool(ui, icons, pal, acts, Icon::Next, t!("Следующее  (→)", "Next  (→)"), multi, Action::Next);
                        separator(ui, pal);
                        if !compact { tool(ui, icons, pal, acts, Icon::ZoomOut, t!("Уменьшить  (−)", "Zoom out  (−)"), has, Action::ZoomOut); }
                        let (r, resp) = ui.allocate_exact_size(vec2(58.0, 36.0), Sense::click());
                        let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered() && has, 0.12);
                        if h > 0.0 {
                            ui.painter().rect_filled(r.shrink(2.0), 9.0, pal.hover.gamma_multiply(h));
                        }
                        let col = if has { pal.text } else { pal.text_dim.gamma_multiply(0.5) };
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, if has { &zoom_text } else { "—" }, FontId::proportional(13.5), col);
                        if has && resp.on_hover_text(t!("Вписать / 100%  (двойной клик)", "Fit / 100%  (double-click)")).clicked() {
                            acts.push(if self.fit { Action::Actual } else { Action::Fit });
                        }
                        if !compact { tool(ui, icons, pal, acts, Icon::ZoomIn, t!("Увеличить  (+)", "Zoom in  (+)"), has, Action::ZoomIn); }
                        if !compact { tool(ui, icons, pal, acts, Icon::Fit, t!("Вписать в окно  (0)", "Fit to window  (0)"), has, Action::Fit); }
                        if !tiny { separator(ui, pal); }
                        if !compact { tool(ui, icons, pal, acts, Icon::RotCcw, t!("Повернуть влево  (Shift+R)", "Rotate left  (Shift+R)"), has, Action::RotCcw); }
                        tool(ui, icons, pal, acts, Icon::RotCw, t!("Повернуть вправо  (R)", "Rotate right  (R)"), has, Action::RotCw);
                        if roomy {
                            tool(ui, icons, pal, acts, Icon::Crop, t!("Обрезать  (X)", "Crop  (X)"), has && !self.busy, Action::Crop);
                            let star = if marked { Icon::StarFill } else { Icon::Star };
                            if icon_button_on(ui, icons, star, t!("Отметить для отбора  (M)", "Mark  (M)"), has, marked, pal).clicked() {
                                acts.push(Action::Mark);
                            }
                        }
                        separator(ui, pal);
                        if icon_button_on(ui, icons, Icon::Strip, t!("Лента миниатюр  (S)", "Thumbnails  (S)"), multi, self.show_strip, pal).clicked() {
                            acts.push(Action::Strip);
                        }
                        if icon_button_on(ui, icons, Icon::Info, t!("Сведения  (I)", "Details  (I)"), true, self.show_info, pal).clicked() {
                            acts.push(Action::Info);
                        }
                        tool(ui, icons, pal, acts, Icon::Delete, t!("В корзину  (Del)", "Move to trash  (Del)"), self.current.is_some(), Action::Delete);
                        tool(ui, icons, pal, acts, Icon::Print, t!("Печать  (Ctrl+P)", "Print  (Ctrl+P)"), has && !self.busy, Action::Print);
                        let (fi, ft) = if self.fullscreen {
                            (Icon::Window, t!("Выйти из полноэкранного  (Esc)", "Exit full screen  (Esc)"))
                        } else {
                            (Icon::Full, t!("Полноэкранный режим  (F11)", "Full screen  (F11)"))
                        };
                        if !compact { tool(ui, icons, pal, acts, fi, ft, true, Action::Fullscreen); }
                        let more_id = Id::new("more_popup");
                        let more = icon_button(ui, icons, Icon::More, t!("Ещё", "More"), true, pal);
                        if more.clicked() {
                            ui.memory_mut(|m| m.toggle_popup(more_id));
                        }
                        egui::popup_above_or_below_widget(
                            ui,
                            more_id,
                            &more,
                            egui::AboveOrBelow::Above,
                            egui::PopupCloseBehavior::CloseOnClickOutside,
                            |ui| {
                                // В маленьком окне меню целиком не помещается — тогда прокручивается.
                                let room = (more.rect.top() - ui.ctx().screen_rect().top() - 28.0).max(160.0);
                                egui::ScrollArea::vertical().min_scrolled_height(room).max_height(room).show(ui, |ui| self.more_menu(ui, pal, acts));
                            },
                        );
                    });
                });
            });
        self.toolbar_rect = resp.response.rect;
        self.actions.extend(acts);
    }

    fn more_menu(&mut self, ui: &mut Ui, pal: &Palette, acts: &mut Vec<Action>) {
        ui.set_min_width(290.0);
        let has = self.entry().is_some();
        let multi = self.files.len() > 1;
        ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            if self.opacity_supported() {
                ui.label(RichText::new(t!("Прозрачность окна", "Window opacity")).size(12.0).color(pal.text_dim));
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = 200.0;
                    ui.add(
                        egui::Slider::new(&mut self.opacity, 0.2..=1.0)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            .custom_parser(|s| s.trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)),
                    );
                });
                ui.separator();
            }
            let ss = if self.slideshow.is_some() { t!("Остановить слайд-шоу", "Stop slideshow") } else { t!("Слайд-шоу", "Slideshow") };
            if menu_item(ui, ss, "F5", multi) {
                acts.push(Action::Slideshow);
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(t!("Интервал, с:", "Interval, s:")).size(12.5).color(pal.text_dim));
                for v in SLIDE_INTERVALS {
                    if ui.selectable_label((self.slide_interval - v).abs() < 0.01, format!("{v:.0}")).clicked() {
                        self.slide_interval = v;
                    }
                }
            });
            let cmp = if self.compare.is_some() { t!("Выйти из сравнения", "Exit compare") } else { t!("Сравнить со следующим", "Compare with next") };
            if menu_item(ui, cmp, "C", has && multi) {
                acts.push(Action::Compare);
            }
            ui.separator();
            if menu_item(ui, t!("Обрезать", "Crop"), "X", has && !self.busy) {
                acts.push(Action::Crop);
            }
            if menu_item(ui, t!("Сохранить как…", "Save as…"), "Ctrl+Shift+S", has && !self.busy) {
                acts.push(Action::SaveAs);
            }
            if menu_item(ui, t!("Отразить по горизонтали", "Flip horizontally"), "H", has) {
                acts.push(Action::FlipH);
            }
            if menu_item(ui, t!("Отразить по вертикали", "Flip vertically"), "V", has) {
                acts.push(Action::FlipV);
            }
            if menu_item(ui, t!("Сохранить поворот в файл", "Save rotation to the file"), "Ctrl+S", has && !self.xf.is_identity()) {
                acts.push(Action::Save);
            }
            if menu_item(ui, t!("Копировать изображение", "Copy image"), "Ctrl+C", has) {
                acts.push(Action::CopyImage);
            }
            if menu_item(ui, t!("Реальный размер", "Actual size"), "1", has) {
                acts.push(Action::Actual);
            }
            ui.separator();
            ui.label(RichText::new(t!("Сортировка", "Sort by")).size(12.0).color(pal.text_dim));
            ui.horizontal(|ui| {
                for (key, name) in [(SortKey::Name, t!("Имя", "Name")), (SortKey::Modified, t!("Дата", "Date")), (SortKey::Size, t!("Размер", "Size"))] {
                    if ui.selectable_label(self.sort == key, name).clicked() && self.sort != key {
                        acts.push(Action::Sort(key));
                    }
                }
                let mut rev = self.sort_rev;
                if ui.checkbox(&mut rev, t!("по убыванию", "descending")).changed() {
                    acts.push(Action::SortReverse);
                }
            });
            ui.separator();
            let mut checker = self.checker;
            if ui.checkbox(&mut checker, t!("Шахматный фон под прозрачностью  (B)", "Checkerboard behind transparency  (B)")).changed() {
                acts.push(Action::Checker);
            }
            let mut pixel = self.pixel;
            if ui.checkbox(&mut pixel, t!("Пиксельный режим и сетка  (P)", "Pixel mode with a grid  (P)")).changed() {
                acts.push(Action::Pixel);
            }
            let mut dark = self.dark;
            if ui.checkbox(&mut dark, t!("Тёмная тема  (T)", "Dark theme  (T)")).changed() {
                acts.push(Action::Theme);
            }
            ui.checkbox(&mut self.confirm_delete, t!("Спрашивать перед удалением", "Ask before deleting"));
            #[cfg(not(target_os = "macos"))]
            {
                let mut single = self.single_window;
                if ui.checkbox(&mut single, t!("Открывать файлы в одном окне", "Open files in one window")).changed() {
                    self.set_single_window(single);
                }
            }
            ui.separator();
            ui.checkbox(&mut self.updates, t!("Раз в день проверять обновления", "Check for updates once a day"))
                .on_hover_text(t!("Rilux спрашивает у GitHub номер последней версии и ничего о вас не отправляет", "Rilux asks GitHub for the latest version number and sends nothing about you"));
            let news = self.update_news.as_ref().map(|v| tf!("Обновить до {v}…", "Update to {v}…"));
            if menu_item(ui, news.as_deref().unwrap_or(t!("Проверить обновления…", "Check for updates…")), crate::update::NOW, true) {
                ui.memory_mut(|m| m.close_popup());
                acts.push(Action::Update);
            }
            ui.separator();
            ui.label(RichText::new("Язык · Language").size(12.0).color(pal.text_dim));
            ui.horizontal(|ui| {
                for (key, name) in [("", t!("Как в системе", "Same as system")), ("ru", "Русский"), ("en", "English")] {
                    if ui.selectable_label(self.lang == key, name).clicked() {
                        self.lang = key.into();
                        crate::i18n::set(key);
                    }
                }
            });
        });
    }

    pub fn context_menu(&mut self, ui: &mut Ui) {
        let has = self.entry().is_some();
        let cur = self.current.is_some();
        let multi = self.files.len() > 1;
        let mut acts = Vec::new();
        ui.set_min_width(250.0);
        let mut item = |ui: &mut Ui, text: &str, hint: &str, en: bool, act: Action| {
            if ui.add_enabled(en, egui::Button::new(text).shortcut_text(keys(hint))).clicked() {
                acts.push(act);
                ui.close_menu();
            }
        };
        item(ui, t!("Открыть…", "Open…"), "Ctrl+O", true, Action::Open);
        item(ui, t!("Печать…", "Print…"), "Ctrl+P", has, Action::Print);
        item(ui, t!("Копировать изображение", "Copy image"), "Ctrl+C", has, Action::CopyImage);
        item(ui, t!("Сохранить как…", "Save as…"), "Ctrl+Shift+S", has && !self.busy, Action::SaveAs);
        item(ui, if self.is_marked() { t!("Снять отметку", "Unmark") } else { t!("Отметить", "Mark") }, "M", cur, Action::Mark);
        ui.menu_button(t!("Файл", "File"), |ui| {
            ui.set_min_width(250.0);
            let en = cur && !self.busy;
            item(ui, t!("Переименовать…", "Rename…"), "F2", en, Action::Rename);
            item(ui, t!("Переместить в папку", "Move to folder"), "F6", en, Action::MoveTo);
            item(ui, t!("Переместить в другую папку…", "Move to another folder…"), "Shift+F6", en, Action::MoveToOther);
            item(ui, t!("Скопировать в папку", "Copy to folder"), "F7", en, Action::CopyTo);
            item(ui, t!("Скопировать в другую папку…", "Copy to another folder…"), "Shift+F7", en, Action::CopyToOther);
        });
        item(ui, t!("В корзину", "Move to trash"), "Del", cur, Action::Delete);
        ui.separator();
        item(ui, t!("Обрезать", "Crop"), "X", has && !self.busy, Action::Crop);
        item(ui, t!("Повернуть вправо", "Rotate right"), "R", has, Action::RotCw);
        item(ui, t!("Повернуть влево", "Rotate left"), "Shift+R", has, Action::RotCcw);
        item(ui, t!("Отразить по горизонтали", "Flip horizontally"), "H", has, Action::FlipH);
        item(ui, t!("Отразить по вертикали", "Flip vertically"), "V", has, Action::FlipV);
        item(ui, t!("Сохранить поворот в файл", "Save rotation to the file"), "Ctrl+S", has && !self.xf.is_identity(), Action::Save);
        ui.separator();
        item(ui, t!("Вписать в окно", "Fit to window"), "0", has, Action::Fit);
        item(ui, t!("Реальный размер", "Actual size"), "1", has, Action::Actual);
        item(ui, t!("Сведения", "Details"), "I", true, Action::Info);
        item(ui, t!("Сравнить со следующим", "Compare with next"), "C", has && multi, Action::Compare);
        item(ui, t!("Слайд-шоу", "Slideshow"), "F5", multi, Action::Slideshow);
        ui.separator();
        item(ui, crate::theme::reveal(), "", cur, Action::Reveal);
        item(ui, t!("Копировать путь", "Copy path"), "Ctrl+Shift+C", cur, Action::CopyPath);
        ui.separator();
        let theme = if self.dark { t!("Светлая тема", "Light theme") } else { t!("Тёмная тема", "Dark theme") };
        item(ui, theme, "T", true, Action::Theme);
        let fs = if self.fullscreen { t!("Выйти из полноэкранного", "Exit full screen") } else { t!("Полноэкранный режим", "Full screen") };
        item(ui, fs, "F11", true, Action::Fullscreen);
        self.actions.extend(acts);
    }

    fn nav_arrows(&mut self, ctx: &egui::Context, pal: &Palette, a: f32, hover: Option<Pos2>) {
        if self.files.len() < 2 {
            return;
        }
        let area = self.area;
        let zone = (area.width() * 0.18).clamp(90.0, 200.0);
        let in_bar = hover.is_some_and(|p| self.toolbar_rect.expand(10.0).contains(p) || self.strip_rect.expand(10.0).contains(p));
        let inside = hover.is_some_and(|p| area.contains(p));
        let left = inside && hover.is_some_and(|p| p.x < area.left() + zone) && !in_bar;
        let right = inside && hover.is_some_and(|p| p.x > area.right() - zone) && !in_bar;
        let la = ctx.animate_bool_with_time(Id::new("nav_l"), left, 0.2) * a;
        let ra = ctx.animate_bool_with_time(Id::new("nav_r"), right, 0.2) * a;
        let y = area.center().y - 24.0;
        if la > 0.02 && self.nav_button(ctx, pal, "nav_left", pos2(area.left() + 18.0 - (1.0 - la) * 12.0, y), Icon::Prev, la) {
            self.actions.push(Action::Prev);
        }
        if ra > 0.02 && self.nav_button(ctx, pal, "nav_right", pos2(area.right() - 66.0 + (1.0 - ra) * 12.0, y), Icon::Next, ra) {
            self.actions.push(Action::Next);
        }
    }

    fn nav_button(&self, ctx: &egui::Context, pal: &Palette, id: &str, pos: Pos2, icon: Icon, a: f32) -> bool {
        egui::Area::new(Id::new(id))
            .fixed_pos(pos)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                let (rect, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
                let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                let p = ui.painter();
                p.add(Shadow { offset: vec2(0.0, 4.0), blur: 16.0, spread: 0.0, color: pal.shadow }.as_shape(rect.shrink(3.0), 24.0));
                let fill = theme::lerp_color(pal.surface, pal.surface_hover, h);
                p.circle(rect.center(), 23.0 + h, fill, Stroke::new(1.0_f32, pal.stroke));
                paint_icon(p, self.has_icons, rect.center(), icon, 17.0, pal.text);
                resp.clicked()
            })
            .inner
    }

    // ───────────── лента миниатюр ─────────────

    fn filmstrip(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let n = self.files.len();
        let pitch = STRIP_ITEM + STRIP_GAP;
        let total = n as f32 * pitch - STRIP_GAP;
        let inner_w = total.min((self.area.width() - 48.0 - 2.0 * STRIP_PAD).max(STRIP_ITEM));
        let size = vec2(inner_w + 2.0 * STRIP_PAD, STRIP_ITEM + 2.0 * STRIP_PAD);
        let bottom = self.area.bottom() - 18.0 - TOOLBAR_H - 10.0;
        let rect = Rect::from_min_size(pos2(self.area.center().x - size.x / 2.0, bottom - size.y), size);
        self.strip_rect = rect;

        let max_scroll = (total - inner_w).max(0.0);
        if self.strip_seen != Some(self.index) {
            self.strip_target = self.index as f32 * pitch + STRIP_ITEM / 2.0 - inner_w / 2.0;
            if self.strip_seen.is_none() {
                self.strip_scroll = self.strip_target.clamp(0.0, max_scroll);
            }
            self.strip_seen = Some(self.index);
        }
        let hovered = ctx.input(|i| i.pointer.hover_pos()).is_some_and(|p| rect.contains(p));
        if hovered {
            let d = ctx.input(|i| i.smooth_scroll_delta);
            self.strip_target -= d.y + d.x;
        }
        self.strip_target = self.strip_target.clamp(0.0, max_scroll);
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let k = 1.0 - (-dt * 14.0).exp();
        if (self.strip_target - self.strip_scroll).abs() > 0.3 {
            self.strip_scroll += (self.strip_target - self.strip_scroll) * k;
            ctx.request_repaint();
        } else {
            self.strip_scroll = self.strip_target;
        }
        let scroll = self.strip_scroll;
        let first = ((scroll / pitch).floor().max(0.0)) as usize;
        let last = (((scroll + inner_w) / pitch).ceil() as usize).min(n.saturating_sub(1));
        for i in first.saturating_sub(10)..=(last + 10).min(n - 1) {
            self.thumb_want.push(self.files[i].clone());
        }

        let mut clicked = None;
        egui::Area::new(Id::new("strip"))
            .fixed_pos(rect.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                let p = ui.painter();
                p.add(Shadow { offset: vec2(0.0, 8.0), blur: 28.0, spread: 0.0, color: pal.shadow }.as_shape(r, 14.0));
                p.rect(r, 14.0, pal.surface, Stroke::new(1.0_f32, pal.stroke));
                let inner = r.shrink(STRIP_PAD);
                let clip = ui.painter_at(inner.expand2(vec2(0.0, 3.0)));
                for i in first..=last {
                    let x = inner.left() + i as f32 * pitch - scroll;
                    let cell = Rect::from_min_size(pos2(x, inner.top()), Vec2::splat(STRIP_ITEM));
                    let vis = cell.intersect(inner);
                    if !vis.is_positive() {
                        continue;
                    }
                    let resp = ui.interact(vis, Id::new("strip_item").with(i), Sense::click());
                    let h = ui.ctx().animate_bool_with_time(resp.id.with("h"), resp.hovered(), 0.12);
                    let path = &self.files[i];
                    match self.thumbs.get(path) {
                        Some(Some(tex)) => {
                            let [w, hh] = tex.size();
                            let aspect = w as f32 / hh.max(1) as f32;
                            let uv = if aspect > 1.0 {
                                let d = (1.0 - 1.0 / aspect) / 2.0;
                                Rect::from_min_max(pos2(d, 0.0), pos2(1.0 - d, 1.0))
                            } else {
                                let d = (1.0 - aspect) / 2.0;
                                Rect::from_min_max(pos2(0.0, d), pos2(1.0, 1.0 - d))
                            };
                            let mut shape = RectShape::filled(cell, Rounding::same(8.0), Color32::WHITE);
                            shape.fill_texture_id = tex.id();
                            shape.uv = uv;
                            clip.add(shape);
                        }
                        Some(None) => {
                            clip.rect_filled(cell, 8.0, pal.surface_hover);
                            paint_icon(&clip, self.has_icons, cell.center(), Icon::Warning, 18.0, pal.text_dim);
                        }
                        None => {
                            clip.rect_filled(cell, 8.0, pal.surface_hover);
                        }
                    }
                    if i == self.index {
                        clip.rect_stroke(cell.shrink(1.0), 8.0, Stroke::new(2.5_f32, pal.accent));
                    } else {
                        clip.rect_filled(cell, 8.0, pal.canvas.gamma_multiply(0.28 * (1.0 - h)));
                        if h > 0.0 {
                            clip.rect_stroke(cell.shrink(0.5), 8.0, Stroke::new(1.0_f32, pal.text_dim.gamma_multiply(h)));
                        }
                    }
                    if self.marks.contains(path) {
                        let c = cell.right_top() + vec2(-12.0, 12.0);
                        clip.circle_filled(c, 9.0, pal.accent);
                        paint_icon(&clip, self.has_icons, c, Icon::StarFill, 10.0, Color32::WHITE);
                    }
                    if resp.on_hover_text(file_name(path)).clicked() {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            self.actions.push(Action::GoTo(i));
        }
    }

    // ───────────── сообщения ─────────────

    fn undo_bar(&mut self, ctx: &egui::Context, pal: &Palette) {
        let Some(d) = self.pending_deletes.last() else { return };
        let left = (UNDO_WINDOW - d.at.elapsed().as_secs_f32()).max(0.0);
        let name = file_name(&d.path);
        let more = self.pending_deletes.len() - 1;
        let text = if more > 0 {
            tf!("«{name}» и ещё {more} — в корзину через {left:.0} с", "“{name}” and {more} more go to the trash in {left:.0} s")
        } else {
            tf!("«{name}» — в корзину через {left:.0} с", "“{name}” goes to the trash in {left:.0} s")
        };
        let pos = pos2(self.area.center().x, self.stack_bottom());
        let mut undo = false;
        egui::Area::new(Id::new("undo_bar"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                pill(pal).inner_margin(Margin::symmetric(14.0, 6.0)).show(ui, |ui| {
                    ui.spacing_mut().interact_size.y = 36.0;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(text).size(13.5).color(pal.text));
                        if icon_button_on(ui, self.has_icons, Icon::Undo, t!("Отменить  (Ctrl+Z)", "Undo  (Ctrl+Z)"), true, true, pal).clicked() {
                            undo = true;
                        }
                    });
                });
            });
        if undo {
            self.actions.push(Action::UndoDelete);
        }
    }

    fn toasts(&mut self, ctx: &egui::Context, pal: &Palette) {
        if let Some(t0) = self.zoom_toast {
            let el = t0.elapsed().as_secs_f32();
            let a = if el < 0.8 { (el / 0.1).min(1.0) } else { 1.0 - (el - 0.8) / 0.3 };
            if a <= 0.0 {
                self.zoom_toast = None;
            } else if self.entry().is_some() {
                ctx.request_repaint();
                let text = format!("{:.0}%", self.target_zoom * 100.0);
                egui::Area::new(Id::new("zoom_toast"))
                    .pivot(Align2::CENTER_TOP)
                    .fixed_pos(pos2(self.canvas.center().x, self.area.top() + 16.0))
                    .order(Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.set_opacity(a);
                        pill(pal).inner_margin(Margin::symmetric(16.0, 7.0)).show(ui, |ui| {
                            ui.label(RichText::new(text).size(16.0).color(pal.text));
                        });
                    });
            }
        }
        if let Some((text, t0)) = &self.toast {
            let el = t0.elapsed().as_secs_f32();
            let hold = if self.busy { f32::INFINITY } else { 2.6 };
            let a = if el < hold { (el / 0.15).min(1.0) } else { 1.0 - (el - hold) / 0.35 };
            if a <= 0.0 {
                self.toast = None;
            } else {
                ctx.request_repaint();
                let text = text.clone();
                let mut y = self.stack_bottom() + (1.0 - a.min(1.0)) * 10.0;
                if !self.pending_deletes.is_empty() {
                    y -= 56.0;
                }
                egui::Area::new(Id::new("toast"))
                    .pivot(Align2::CENTER_BOTTOM)
                    .fixed_pos(pos2(self.area.center().x, y))
                    .order(Order::Tooltip)
                    .interactable(false)
                    .show(ctx, |ui| {
                        ui.set_opacity(a);
                        pill(pal).inner_margin(Margin::symmetric(16.0, 9.0)).show(ui, |ui| {
                            // Область запоминает ширину прошлого сообщения — задаём свою.
                            let max = self.area.width() - 60.0;
                            let g = ui.painter().layout(text.clone(), FontId::proportional(14.0), pal.text, max);
                            ui.set_width(g.size().x.ceil() + 1.0);
                            ui.label(RichText::new(text).size(14.0).color(pal.text));
                        });
                    });
            }
        }
    }

    // ───────────── панель сведений ─────────────

    pub fn info_panel(&mut self, ctx: &egui::Context, pal: &Palette, w: f32) {
        let screen = ctx.screen_rect();
        let rect = Rect::from_min_size(pos2(screen.right() - w, screen.top()), vec2(INFO_W, screen.height()));
        let mut acts = Vec::new();
        egui::Area::new(Id::new("info_panel"))
            .fixed_pos(rect.min)
            .order(Order::Middle)
            .show(ctx, |ui| {
                let (r, _) = ui.allocate_exact_size(rect.size(), Sense::click_and_drag());
                ui.painter().rect_filled(r, 0.0, pal.panel);
                ui.painter().line_segment([r.left_top(), r.left_bottom()], Stroke::new(1.0_f32, pal.stroke));
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(18.0, 14.0))).layout(Layout::top_down(Align::LEFT)));
                let ui = &mut child;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(t!("Сведения", "Details")).size(17.0).color(pal.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icon_button(ui, self.has_icons, Icon::Close, t!("Закрыть  (I)", "Close  (I)"), true, pal).clicked() {
                            acts.push(Action::Info);
                        }
                    });
                });
                ui.add_space(4.0);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    ui.set_width(INFO_W - 36.0);
                    self.info_contents(ui, pal, &mut acts);
                });
            });
        self.actions.extend(acts);
    }

    fn info_contents(&mut self, ui: &mut Ui, pal: &Palette, acts: &mut Vec<Action>) {
        let Some(cur) = &self.current else {
            ui.label(RichText::new(t!("Нет открытого изображения", "No image open")).color(pal.text_dim));
            return;
        };
        let path = cur.path.clone();
        ui.add(egui::Label::new(RichText::new(file_name(&path)).size(14.5).color(pal.text).strong()).wrap());
        if let Some(dir) = path.parent() {
            ui.add(egui::Label::new(RichText::new(dir.display().to_string()).size(12.0).color(pal.text_dim)).wrap());
        }
        let row = |ui: &mut Ui, k: &str, v: String| {
            ui.label(RichText::new(k).size(12.5).color(pal.text_dim));
            ui.add(egui::Label::new(RichText::new(v).size(13.0).color(pal.text)).wrap());
            ui.end_row();
        };
        let grid = |ui: &mut Ui, id: &str, f: &mut dyn FnMut(&mut Ui)| {
            egui::Grid::new(id).num_columns(2).spacing(vec2(12.0, 5.0)).min_col_width(84.0).show(ui, |ui| f(ui));
        };
        let Ok(e) = &cur.content else {
            section(ui, pal, t!("ОШИБКА", "ERROR"));
            if let Err(msg) = &cur.content {
                ui.add(egui::Label::new(RichText::new(msg).color(pal.text)).wrap());
            }
            return;
        };
        let e = e.clone();

        section(ui, pal, t!("ФАЙЛ", "FILE"));
        grid(ui, "info_file", &mut |ui| {
            let (w, h) = (e.orig.x as u32, e.orig.y as u32);
            row(ui, t!("Формат", "Format"), e.format.clone());
            row(ui, t!("Размеры", "Dimensions"), tf!("{w} × {h}  ({:.1} Мп)", "{w} × {h}  ({:.1} MP)", w as f64 * h as f64 / 1e6));
            row(ui, t!("Объём", "File size"), tf!("{}  ({} байт)", "{}  ({} bytes)", human_size(e.file_size), group_digits(e.file_size)));
            if let Some(m) = e.modified {
                let d = chrono::DateTime::<chrono::Local>::from(m);
                row(ui, t!("Изменён", "Modified"), d.format(t!("%d.%m.%Y, %H:%M", "%Y-%m-%d, %H:%M")).to_string());
            }
            row(ui, t!("Прозрачность", "Transparency"), if e.has_alpha { t!("есть", "yes") } else { t!("нет", "no") }.into());
            if e.frames.len() > 1 {
                row(ui, t!("Анимация", "Animation"), tf!("{} кадров, {:.1} с", "{} frames, {:.1} s", e.frames.len(), e.total));
            }
        });

        if !e.meta.fields.is_empty() {
            section(ui, pal, t!("СЪЁМКА", "EXIF"));
            grid(ui, "info_exif", &mut |ui| {
                for (k, v) in &e.meta.fields {
                    let v = match *k {
                        "Taken" => exif_date(v),
                        "Exposure" if !crate::i18n::en() => v.replace(" s", " с"),
                        "Focal length" if !crate::i18n::en() => v.replace(" mm", " мм"),
                        _ => v.clone(),
                    };
                    row(ui, crate::meta::label(k), v);
                }
                if let Some((lat, lon)) = e.meta.gps {
                    row(ui, t!("Координаты", "Coordinates"), format!("{lat:.5}, {lon:.5}"));
                }
            });
            if let Some((lat, lon)) = e.meta.gps {
                ui.add_space(4.0);
                if ui.link(RichText::new(t!("Открыть на карте ↗", "Open on the map ↗")).color(pal.accent)).clicked() {
                    open_url(&format!("https://www.openstreetmap.org/?mlat={lat:.6}&mlon={lon:.6}#map=16/{lat:.6}/{lon:.6}"));
                }
            }
        }

        section(ui, pal, t!("ГИСТОГРАММА", "HISTOGRAM"));
        histogram(ui, pal, &e.hist);

        ui.add_space(14.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(crate::theme::reveal()).clicked() {
                acts.push(Action::Reveal);
            }
            if ui.button(t!("Копировать путь", "Copy path")).clicked() {
                acts.push(Action::CopyPath);
            }
        });
        ui.add_space(10.0);
    }

    // ───────────── модальные окна ─────────────

    pub fn modals(&mut self, ctx: &egui::Context, pal: &Palette) {
        let open = self.modal_open();
        let a = ctx.animate_bool_with_time(Id::new("modal_t"), open, 0.18);
        if a <= 0.001 {
            return;
        }
        let screen = ctx.screen_rect();
        let mut dismiss = false;
        egui::Area::new(Id::new("scrim"))
            .fixed_pos(screen.min)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                let resp = ui.allocate_response(screen.size(), Sense::click());
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha((110.0 * a) as u8));
                dismiss = resp.clicked();
            });
        if dismiss {
            self.actions.push(Action::Escape);
        }
        if self.confirm.is_some() {
            self.confirm_dialog(ctx, pal, a);
        } else if self.print_ui.is_some() {
            self.print_preview(ctx, pal, a);
        } else if self.export.is_some() {
            self.export_dialog(ctx, pal, a);
        } else if self.rename.is_some() {
            self.rename_dialog(ctx, pal, a);
        } else if self.update.is_some() {
            self.update_dialog(ctx, pal, a);
        }
    }

    fn confirm_dialog(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let Some(files) = self.confirm.clone() else { return };
        let what = match files.as_slice() {
            [f] => tf!("«{}»", "“{}”", file_name(f)),
            _ => tf!("Отмеченных снимков: {}", "{} marked images", files.len()),
        };
        let mut acts = Vec::new();
        egui::Area::new(Id::new("confirm"))
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(ctx.screen_rect().center() + vec2(0.0, (1.0 - a) * 12.0))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin::same(22.0)).rounding(16.0).show(ui, |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new(t!("Переместить в корзину?", "Move to the trash?")).size(18.0).color(pal.text));
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(keys(&tf!(
                                "{what}\nОтменить можно в течение {UNDO_WINDOW:.0} с (Ctrl+Z), а потом — из корзины.", "{what}\nYou can undo this for {UNDO_WINDOW:.0} s (Ctrl+Z), and later restore it from the trash."
                            )))
                            .size(13.5)
                            .color(pal.text_dim),
                        )
                        .wrap(),
                    );
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.dont_ask, t!("Больше не спрашивать", "Don't ask again"));
                    ui.add_space(12.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let del = egui::Button::new(RichText::new(t!("В корзину", "Move to trash")).color(Color32::WHITE))
                            .fill(pal.accent)
                            .min_size(vec2(110.0, 32.0))
                            .rounding(9.0);
                        if ui.add(del).clicked() {
                            acts.push(Action::ConfirmDelete);
                        }
                        if ui.add(egui::Button::new(t!("Отмена", "Cancel")).min_size(vec2(90.0, 32.0)).rounding(9.0)).clicked() {
                            acts.push(Action::Escape);
                        }
                    });
                });
            });
        self.actions.extend(acts);
    }
}

fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('\u{202F}');
        }
        out.push(c);
    }
    out
}

fn histogram(ui: &mut Ui, pal: &Palette, h: &[[u32; 256]; 4]) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(vec2(w, 110.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, 8.0, pal.surface_hover);
    let inner = r.shrink2(vec2(6.0, 6.0));
    // Нормируем без крайних корзин: пики чистого чёрного/белого не сплющивают график.
    let max = (1..255).flat_map(|i| (0..4).map(move |c| h[c][i])).max().unwrap_or(1).max(1) as f32;
    let bw = inner.width() / 256.0;
    let colors = [
        Color32::from_rgba_unmultiplied(235, 70, 70, 110),
        Color32::from_rgba_unmultiplied(60, 200, 90, 110),
        Color32::from_rgba_unmultiplied(70, 120, 255, 110),
    ];
    let mut mesh = egui::Mesh::default();
    for (c, col) in colors.iter().enumerate() {
        for i in 0..256 {
            let v = (h[c][i] as f32 / max).min(1.0);
            if v <= 0.0 {
                continue;
            }
            let x = inner.left() + i as f32 * bw;
            let rr = Rect::from_min_max(pos2(x, inner.bottom() - v * inner.height()), pos2(x + bw + 0.3, inner.bottom()));
            mesh.add_colored_rect(rr, *col);
        }
    }
    p.add(Shape::mesh(mesh));
    let pts: Vec<Pos2> = (0..256)
        .map(|i| {
            let v = (h[3][i] as f32 / max).min(1.0);
            pos2(inner.left() + (i as f32 + 0.5) * bw, inner.bottom() - v * inner.height())
        })
        .collect();
    p.add(Shape::line(pts, Stroke::new(1.2_f32, pal.text.gamma_multiply(0.75))));
}

pub fn segmented(ui: &mut Ui, pal: &Palette, items: &[&str], selected: usize, enabled: bool) -> Option<usize> {
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, name) in items.iter().enumerate() {
            let on = i == selected;
            let text = RichText::new(*name).size(13.0).color(if on { Color32::WHITE } else { pal.text });
            let b = egui::Button::new(text)
                .fill(if on { pal.accent } else { pal.surface_hover })
                .stroke(Stroke::NONE)
                .rounding(8.0)
                .min_size(vec2(0.0, 28.0));
            if ui.add_enabled(enabled, b).clicked() && !on {
                out = Some(i);
            }
        }
    });
    out
}
