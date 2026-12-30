//! Обрезка: рамка на снимке, пропорции, ручки и панель действий.
//! Рамка хранится в пикселях снимка с учётом поворота вида.

use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CursorIcon, FontId, Id, Margin, Order, PointerButton, Pos2, Rect,
    Response, RichText, Sense, Stroke, Ui, Vec2,
};

use crate::theme::Palette;
use crate::ui::{icon_button, icon_button_on, icon_primary, pill, separator, Icon};
use crate::{Action, App};

/// Место под панелью обрезки и над рамкой, чтобы ручки ничем не закрывались.
pub const BAR_H: f32 = 82.0;
pub const TOP_H: f32 = 34.0;
/// Допуск попадания в край рамки, точек экрана.
const GRAB: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ratio {
    Free,
    Original,
    Fixed(f32, f32),
}

pub fn ratios() -> [(Ratio, &'static str); 6] {
    [
        (Ratio::Free, t!("Свободно", "Free")),
        (Ratio::Original, t!("Исходные", "Original")),
        (Ratio::Fixed(1.0, 1.0), "1:1"),
        (Ratio::Fixed(4.0, 3.0), "4:3"),
        (Ratio::Fixed(3.0, 2.0), "3:2"),
        (Ratio::Fixed(16.0, 9.0), "16:9"),
    ]
}

#[derive(Clone, Copy)]
enum Drag {
    /// Новая рамка от точки.
    New(Pos2),
    /// Перенос: точка захвата и рамка на этот момент.
    Move(Pos2, Rect),
    /// Стороны (лево, верх, право, низ) и рамка на момент захвата.
    Edges([bool; 4], Rect),
}

pub struct CropUi {
    pub rect: Rect,
    /// Размер снимка с учётом поворота.
    pub size: Vec2,
    pub ratio: Ratio,
    /// Пропорции перевёрнуты (3:4 вместо 4:3).
    pub flip: bool,
    drag: Option<Drag>,
}

impl CropUi {
    pub fn new(size: Vec2) -> Self {
        let r = Rect::from_min_size(Pos2::ZERO, size);
        CropUi { rect: snap(r.shrink2(size * 0.05), size), size, ratio: Ratio::Free, flip: false, drag: None }
    }

    pub fn aspect(&self) -> Option<f32> {
        let a = match self.ratio {
            Ratio::Free => return None,
            Ratio::Original => self.size.x / self.size.y.max(1.0),
            Ratio::Fixed(w, h) => w / h,
        };
        Some(if self.flip { 1.0 / a } else { a })
    }

    pub fn apply_aspect(&mut self) {
        if let Some(a) = self.aspect() {
            self.rect = snap(fit_aspect(self.rect, a, self.size), self.size);
        }
    }

    /// [x, y, ширина, высота] в пикселях.
    pub fn pixels(&self) -> [u32; 4] {
        let r = self.rect;
        [r.min.x as u32, r.min.y as u32, r.width() as u32, r.height() as u32]
    }

    pub fn is_full(&self) -> bool {
        self.rect == Rect::from_min_size(Pos2::ZERO, self.size)
    }

    pub fn nudge(&mut self, d: Vec2) {
        self.rect = translate(self.rect, d, self.size);
    }
}

/// Целые пиксели внутри снимка, не меньше одного по каждой стороне.
fn snap(r: Rect, size: Vec2) -> Rect {
    let w = r.width().round().clamp(1.0, size.x);
    let h = r.height().round().clamp(1.0, size.y);
    let x = r.min.x.round().clamp(0.0, size.x - w);
    let y = r.min.y.round().clamp(0.0, size.y - h);
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}

fn translate(r: Rect, d: Vec2, size: Vec2) -> Rect {
    let x = (r.min.x + d.x).round().clamp(0.0, size.x - r.width());
    let y = (r.min.y + d.y).round().clamp(0.0, size.y - r.height());
    Rect::from_min_size(pos2(x, y), r.size())
}

/// Рамка от неподвижного угла `a` до точки `b`.
fn from_corner(a: Pos2, b: Pos2, aspect: Option<f32>, size: Vec2) -> Rect {
    let bounds = Rect::from_min_size(Pos2::ZERO, size);
    let (a, b) = (a.clamp(bounds.min, bounds.max), b.clamp(bounds.min, bounds.max));
    let Some(k) = aspect else { return Rect::from_two_pos(a, b) };
    let d = b - a;
    let dir = vec2(if d.x < 0.0 { -1.0 } else { 1.0 }, if d.y < 0.0 { -1.0 } else { 1.0 });
    let room = vec2(if dir.x > 0.0 { size.x - a.x } else { a.x }, if dir.y > 0.0 { size.y - a.y } else { a.y });
    let w = d.x.abs().max(d.y.abs() * k).min(room.x).min(room.y * k);
    Rect::from_two_pos(a, a + vec2(w * dir.x, w / k * dir.y))
}

fn resize(o: Rect, e: [bool; 4], p: Pos2, aspect: Option<f32>, size: Vec2) -> Rect {
    let [l, t, r, b] = e;
    if (l || r) && (t || b) {
        let anchor = pos2(if l { o.max.x } else { o.min.x }, if t { o.max.y } else { o.min.y });
        return from_corner(anchor, p, aspect, size);
    }
    let p = p.clamp(Pos2::ZERO, size.to_pos2());
    if l || r {
        let ax = if l { o.max.x } else { o.min.x };
        let (mut w, mut h) = ((p.x - ax).abs(), o.height());
        let cy = o.center().y;
        if let Some(k) = aspect {
            w = w.min(2.0 * cy.min(size.y - cy) * k);
            h = w / k;
        }
        let x = if p.x < ax { ax - w } else { ax };
        Rect::from_min_size(pos2(x, cy - h / 2.0), vec2(w, h))
    } else {
        let ay = if t { o.max.y } else { o.min.y };
        let (mut w, mut h) = (o.width(), (p.y - ay).abs());
        let cx = o.center().x;
        if let Some(k) = aspect {
            h = h.min(2.0 * cx.min(size.x - cx) / k);
            w = h * k;
        }
        let y = if p.y < ay { ay - h } else { ay };
        Rect::from_min_size(pos2(cx - w / 2.0, y), vec2(w, h))
    }
}

/// Рамка с пропорциями `k` примерно той же площади и с тем же центром.
fn fit_aspect(r: Rect, k: f32, size: Vec2) -> Rect {
    let area = (r.width() * r.height()).max(1.0);
    let w = (area * k).sqrt().min(size.x).min(size.y * k);
    let wh = vec2(w, w / k);
    let min = r.center() - wh / 2.0;
    Rect::from_min_size(pos2(min.x.clamp(0.0, size.x - wh.x), min.y.clamp(0.0, size.y - wh.y)), wh)
}

fn hit(r: Rect, p: Pos2, tol: f32) -> Option<[bool; 4]> {
    if !r.expand(tol).contains(p) {
        return None;
    }
    // У маленькой рамки середина остаётся для переноса.
    let (tx, ty) = (tol.min(r.width() / 3.0), tol.min(r.height() / 3.0));
    let e = [p.x <= r.min.x + tx, p.y <= r.min.y + ty, p.x >= r.max.x - tx, p.y >= r.max.y - ty];
    e.contains(&true).then_some(e)
}

impl App {
    pub fn start_crop(&mut self, ctx: &egui::Context) {
        let Some(e) = self.entry() else { return };
        let size = App::eff_size(e, self.xf);
        self.stop_slideshow(ctx);
        self.compare = None;
        self.fit = true;
        self.crop = Some(CropUi::new(size));
    }

    /// Левый верхний угол снимка на экране и точек экрана на пиксель.
    fn crop_view(&self, size: Vec2) -> (Pos2, f32) {
        let k = self.zoom / self.ppp;
        (self.canvas.center() + self.offset - size * k / 2.0, k)
    }

    pub fn crop_input(&mut self, ctx: &egui::Context, resp: &Response) {
        let Some(size) = self.crop.as_ref().map(|c| c.size) else { return };
        let (origin, k) = self.crop_view(size);
        let to_img = |p: Pos2| ((p - origin) / k).to_pos2();
        if resp.dragged_by(PointerButton::Middle) {
            self.offset += resp.drag_delta();
            self.target_offset = self.offset;
        }
        let press = ctx.input(|i| i.pointer.press_origin());
        let hover = resp.hover_pos().map(to_img);
        let c = self.crop.as_mut().unwrap();
        let tol = GRAB / k;
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(p) = press.map(to_img) {
                c.drag = Some(match hit(c.rect, p, tol) {
                    Some(e) => Drag::Edges(e, c.rect),
                    None if c.rect.contains(p) => Drag::Move(p, c.rect),
                    None => Drag::New(p),
                });
            }
        }
        if resp.dragged_by(PointerButton::Primary) {
            if let (Some(d), Some(p)) = (c.drag, resp.interact_pointer_pos().map(to_img)) {
                let asp = c.aspect();
                c.rect = match d {
                    Drag::New(a) => snap(from_corner(a, p, asp, size), size),
                    Drag::Move(a, o) => translate(o, p - a, size),
                    Drag::Edges(e, o) => snap(resize(o, e, p, asp, size), size),
                };
            }
        } else {
            c.drag = None;
        }
        let edges = match c.drag {
            Some(Drag::Edges(e, _)) => Some(e),
            Some(_) => None,
            None => hover.and_then(|p| hit(c.rect, p, tol)),
        };
        if resp.hovered() || c.drag.is_some() {
            ctx.set_cursor_icon(match (c.drag, edges) {
                (Some(Drag::Move(..)), _) => CursorIcon::Grabbing,
                (_, Some([l, t, r, b])) if (l && t) || (r && b) => CursorIcon::ResizeNwSe,
                (_, Some([l, t, r, b])) if (r && t) || (l && b) => CursorIcon::ResizeNeSw,
                (_, Some([l, _, r, _])) if l || r => CursorIcon::ResizeHorizontal,
                (_, Some(_)) => CursorIcon::ResizeVertical,
                (None, None) if hover.is_some_and(|p| c.rect.contains(p)) => CursorIcon::Grab,
                _ => CursorIcon::Crosshair,
            });
        }
    }

    pub fn crop_paint(&self, ui: &Ui, pal: &Palette) {
        let Some(c) = &self.crop else { return };
        let (origin, k) = self.crop_view(c.size);
        let to_screen = |r: Rect| Rect::from_min_max(origin + r.min.to_vec2() * k, origin + r.max.to_vec2() * k);
        let img = to_screen(Rect::from_min_size(Pos2::ZERO, c.size));
        let r = to_screen(c.rect);
        let p = ui.painter_at(self.area);
        let shade = Color32::from_black_alpha(150);
        for s in [
            Rect::from_min_max(img.min, pos2(img.max.x, r.min.y)),
            Rect::from_min_max(pos2(img.min.x, r.max.y), img.max),
            Rect::from_min_max(pos2(img.min.x, r.min.y), pos2(r.min.x, r.max.y)),
            Rect::from_min_max(pos2(r.max.x, r.min.y), pos2(img.max.x, r.max.y)),
        ] {
            if s.is_positive() {
                p.rect_filled(s, 0.0, shade);
            }
        }
        // Сетка третей — только пока рамку двигают.
        if c.drag.is_some() {
            let st = Stroke::new(1.0_f32, Color32::from_white_alpha(90));
            for i in 1..3 {
                let f = i as f32 / 3.0;
                let (x, y) = (r.left() + r.width() * f, r.top() + r.height() * f);
                p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], st);
                p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], st);
            }
        }
        p.rect_stroke(r, 0.0, Stroke::new(3.0_f32, Color32::from_black_alpha(90)));
        p.rect_stroke(r, 0.0, Stroke::new(1.5_f32, Color32::WHITE));
        for h in [
            r.left_top(), r.center_top(), r.right_top(), r.left_center(),
            r.right_center(), r.left_bottom(), r.center_bottom(), r.right_bottom(),
        ] {
            p.circle(h, 5.0, Color32::WHITE, Stroke::new(1.5_f32, pal.accent));
        }
        // Размер — над рамкой, а если места нет, внутри неё.
        let [_, _, w, hh] = c.pixels();
        let g = p.layout_no_wrap(format!("{w} × {hh}"), FontId::proportional(13.0), Color32::WHITE);
        let ts = g.size() + vec2(16.0, 6.0);
        let y = if r.top() - ts.y - 8.0 >= self.area.top() { r.top() - ts.y - 8.0 } else { r.top() + 10.0 };
        let tr = Rect::from_min_size(pos2(r.center().x - ts.x / 2.0, y), ts);
        p.rect_filled(tr, 7.0, Color32::from_black_alpha(180));
        p.galley(tr.min + vec2(8.0, 3.0), g, Color32::WHITE);
    }

    pub fn crop_bar(&mut self, ctx: &egui::Context, pal: &Palette) {
        let can_save = self.current.as_ref().is_some_and(|c| crate::edit::can_save(&c.path));
        let animated = self.entry().is_some_and(|e| e.frames.len() > 1);
        let (busy, icons) = (self.busy, self.has_icons);
        let mut acts = Vec::new();
        let pos = pos2(self.area.center().x, self.area.bottom() - 14.0);
        let Some(c) = &mut self.crop else { return };
        egui::Area::new(Id::new("crop_bar"))
            .pivot(Align2::CENTER_BOTTOM)
            .fixed_pos(pos)
            .order(Order::Foreground)
            .show(ctx, |ui| {
                pill(pal).inner_margin(Margin::symmetric(8.0, 5.0)).show(ui, |ui| {
                    // Клик мимо кнопок не должен задевать снимок под панелью.
                    ui.interact(ui.max_rect(), Id::new("crop_bar_bg"), Sense::hover());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (r, name) in ratios() {
                            let on = c.ratio == r;
                            let clicked = match r {
                                Ratio::Free => icon_button_on(ui, icons, Icon::Free, t!("Любые пропорции", "Any proportions"), true, on, pal).clicked(),
                                Ratio::Original => {
                                    icon_button_on(ui, icons, Icon::Photo, t!("Пропорции снимка", "Image proportions"), true, on, pal).clicked()
                                }
                                Ratio::Fixed(..) => {
                                    let t = RichText::new(name).size(13.5).color(if on { pal.accent } else { pal.text });
                                    let b = egui::Button::new(t)
                                        .fill(if on { pal.accent.gamma_multiply(0.16) } else { Color32::TRANSPARENT })
                                        .stroke(Stroke::NONE)
                                        .rounding(9.0)
                                        .min_size(vec2(40.0, 32.0));
                                    ui.add(b).clicked()
                                }
                            };
                            if clicked {
                                c.ratio = r;
                                c.flip = false;
                                c.apply_aspect();
                            }
                        }
                        let en = c.ratio != Ratio::Free && c.ratio != Ratio::Fixed(1.0, 1.0);
                        if icon_button_on(ui, icons, Icon::Swap, t!("Поменять ширину и высоту местами", "Swap width and height"), en, en && c.flip, pal).clicked() {
                            c.flip = !c.flip;
                            c.apply_aspect();
                        }
                        separator(ui, pal);
                        if icon_button(ui, icons, Icon::Close, t!("Отмена  (Esc)", "Cancel  (Esc)"), true, pal).clicked() {
                            acts.push(Action::Escape);
                        }
                        let own = can_save && !animated;
                        let tip = if own {
                            t!("Обрезать этот файл  (Ctrl+S). Отменить — Ctrl+Z", "Crop this file  (Ctrl+S). Undo with Ctrl+Z")
                        } else {
                            t!("Этот формат нельзя перезаписать — сохраните копию", "This format can't be overwritten. Save a copy instead")
                        };
                        if icon_button(ui, icons, Icon::Save, tip, own && !busy && !c.is_full(), pal).clicked() {
                            acts.push(Action::CropSave);
                        }
                        ui.add_space(4.0);
                        let tip = t!("Сохранить копию: формат, размер, качество  (Enter)", "Save a copy: format, size, quality  (Enter)");
                        if icon_primary(ui, icons, Icon::SaveCopy, tip, !busy, pal).clicked() {
                            acts.push(Action::SaveAs);
                        }
                    });
                });
            });
        self.actions.extend(acts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Vec2 = Vec2 { x: 1000.0, y: 600.0 };

    fn inside(r: Rect) -> bool {
        r.min.x >= -0.01 && r.min.y >= -0.01 && r.max.x <= S.x + 0.01 && r.max.y <= S.y + 0.01
    }

    #[test]
    fn aspect_is_kept_and_stays_inside() {
        for k in [1.0, 4.0 / 3.0, 9.0 / 16.0] {
            for a in [pos2(0.0, 0.0), pos2(500.0, 300.0), pos2(990.0, 10.0)] {
                for b in [pos2(-200.0, 900.0), pos2(700.0, 310.0), pos2(1500.0, -50.0)] {
                    let r = from_corner(a, b, Some(k), S);
                    assert!(inside(r), "{r:?}");
                    if r.width() > 1.0 {
                        assert!((r.width() / r.height() - k).abs() < 1e-2);
                    }
                }
            }
            let o = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 200.0 / k));
            for e in [[true, false, false, false], [false, true, false, false], [false, false, true, false], [false, false, false, true]] {
                let r = resize(o, e, pos2(900.0, 580.0), Some(k), S);
                assert!(inside(r), "{r:?}");
                assert!((r.width() / r.height() - k).abs() < 1e-2);
            }
            assert!(inside(fit_aspect(Rect::from_min_size(Pos2::ZERO, S), k, S)));
        }
    }

    #[test]
    fn free_resize_moves_only_dragged_edge() {
        let o = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let r = resize(o, [false, false, true, false], pos2(450.0, 10.0), None, S);
        assert_eq!(r, Rect::from_min_max(pos2(100.0, 100.0), pos2(450.0, 200.0)));
    }

    #[test]
    fn move_and_snap_stay_inside() {
        let o = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 200.0));
        let r = translate(o, vec2(5000.0, -5000.0), S);
        assert_eq!(r, Rect::from_min_max(pos2(800.0, 0.0), pos2(1000.0, 100.0)));
        let z = snap(Rect::from_min_max(pos2(1000.0, 600.0), pos2(1000.0, 600.0)), S);
        assert_eq!(z, Rect::from_min_max(pos2(999.0, 599.0), pos2(1000.0, 600.0)));
    }
}
