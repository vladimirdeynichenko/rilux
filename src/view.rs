//! Холст: изображение, переходы, сравнение, шахматный фон, пиксельная сетка.

use std::f32::consts::FRAC_PI_2;
use std::time::{Duration, Instant};

use eframe::egui::{
    self, epaint::Shadow, pos2, vec2, Align2, Color32, ColorImage, CursorIcon, FontId, Id, Mesh,
    PointerButton, Pos2, Rect, RichText, Sense, Shape, Stroke, TextureFilter, TextureHandle,
    TextureOptions, TextureWrapMode, Ui, Vec2,
};

use crate::edit::Xf;
use crate::theme::Palette;
use crate::ui::{paint_icon, Icon};
use crate::{file_name, Action, App, Entry, View};

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn checker_texture(ctx: &egui::Context) -> TextureHandle {
    let id = Id::new("checker_tex");
    if let Some(t) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return t;
    }
    let (a, b) = (Color32::WHITE, Color32::from_gray(204));
    let img = ColorImage { size: [2, 2], pixels: vec![a, b, b, a] };
    let opts = TextureOptions {
        magnification: TextureFilter::Nearest,
        minification: TextureFilter::Nearest,
        wrap_mode: TextureWrapMode::Repeat,
        mipmap_mode: None,
    };
    let tex = ctx.load_texture("checker", img, opts);
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// Параметры отрисовки одного изображения.
pub struct Paint<'a> {
    pub entry: &'a Entry,
    pub since: Instant,
    pub view: View,
    pub center: Pos2,
    pub alpha: f32,
    pub shift: Vec2,
    pub scale: f32,
}

impl App {
    pub fn canvas_ui(&mut self, ui: &mut Ui, pal: &Palette, panel_w: f32) {
        let full = ui.max_rect();
        let area = Rect::from_min_max(full.min, pos2(full.right() - panel_w, full.bottom()));
        self.area = area;
        let cropping = self.crop.is_some();
        let comparing = self.compare.is_some();
        let left_half = comparing.then(|| Rect::from_min_max(area.min, pos2(area.center().x, area.bottom())));
        self.canvas = match left_half {
            Some(l) => Rect::from_min_max(pos2(l.right(), area.top()), area.max),
            // Рамка и её ручки не должны попадать под панель обрезки.
            None if cropping => Rect::from_min_max(
                pos2(area.left(), area.top() + crate::crop::TOP_H),
                pos2(area.right(), area.bottom() - crate::crop::BAR_H),
            ),
            None => area,
        };
        let ctx = ui.ctx().clone();
        let sense = if self.modal_open() { Sense::hover() } else { Sense::click_and_drag() };
        let resp = ui.interact(area, Id::new("canvas"), sense);
        let has_image = self.entry().is_some();
        // В режиме сравнения точка на левой половине соответствует такой же на правой.
        let canvas = self.canvas;
        let map = move |p: Pos2| if comparing && p.x < canvas.left() { p + vec2(canvas.width(), 0.0) } else { p };

        if has_image && !self.modal_open() {
            if resp.hovered() {
                let (scroll, zd, hover) =
                    ctx.input(|i| (i.raw_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
                let hover = hover.map(map);
                // На тачпаде Mac два пальца двигают снимок, щипок масштабирует;
                // колесо мыши по-прежнему масштабирует.
                let trackpad = cfg!(target_os = "macos")
                    && ctx.input(|i| {
                        i.events.iter().any(|e| {
                            matches!(e, egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, .. })
                        })
                    });
                if (zd - 1.0).abs() > 1e-4 {
                    self.zoom_by(zd, hover);
                } else if trackpad {
                    let o = self.clamp_offset(self.offset + scroll, self.zoom);
                    self.offset = o;
                    self.target_offset = o;
                } else if scroll.y.abs() > 0.0 {
                    self.zoom_by((scroll.y * 0.0036).exp(), hover);
                }
            }
            if cropping {
                self.crop_input(&ctx, &resp);
            }
            self.dragging = !cropping && resp.dragged_by(PointerButton::Primary);
            if self.dragging {
                let mut d = resp.drag_delta();
                // «Резинка» за краями изображения.
                if self.clamp_offset(self.offset + d, self.zoom) != self.offset + d {
                    d *= 0.35;
                }
                self.offset += d;
                self.target_offset = self.offset;
            }
            if resp.double_clicked() && !cropping {
                let hover = resp.interact_pointer_pos().map(map);
                let fz = self.fit_zoom();
                if self.fit || (self.target_zoom - fz).abs() < 1e-3 {
                    let z = if fz >= 0.999 { 2.0 } else { 1.0 };
                    self.zoom_to(z, hover);
                } else {
                    self.fit = true;
                }
            }
            let s = App::eff_size(self.entry().unwrap(), self.xf) * self.zoom / self.ppp;
            let big = s.x > self.canvas.width() + 1.0 || s.y > self.canvas.height() + 1.0;
            if self.dragging {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            } else if big && resp.hovered() && !cropping {
                ctx.set_cursor_icon(CursorIcon::Grab);
            }
        } else {
            self.dragging = false;
        }

        if !self.modal_open() && !cropping {
            resp.context_menu(|ui| self.context_menu(ui));
        }

        self.animate(&ctx);

        // Левая половина в режиме сравнения.
        if let (Some(left), Some((pinned, pxf))) = (left_half, &self.compare) {
            if let Ok(pe) = &pinned.content {
                let k = match self.entry() {
                    Some(ce) => {
                        self.fit_for(App::eff_size(pe, *pxf), left) / self.fit_for(App::eff_size(ce, self.xf), self.canvas)
                    }
                    None => 1.0,
                };
                let view = View {
                    zoom: self.zoom * k,
                    offset: self.offset * k,
                    angle: pxf.rot as f32 * FRAC_PI_2,
                    sx: if pxf.fx { -1.0 } else { 1.0 },
                    sy: if pxf.fy { -1.0 } else { 1.0 },
                };
                let painter = ui.painter_at(left);
                self.paint_entry(
                    &painter,
                    pal,
                    Paint { entry: pe, since: pinned.since, view, center: left.center(), alpha: 1.0, shift: Vec2::ZERO, scale: 1.0 },
                );
            }
            ui.painter().line_segment(
                [pos2(left.right(), area.top()), pos2(left.right(), area.bottom())],
                Stroke::new(1.0_f32, pal.stroke),
            );
        }

        // Переход между изображениями.
        let painter = ui.painter_at(self.canvas);
        let t = (self.trans_start.elapsed().as_secs_f32() / self.trans_dur).min(1.0);
        let e = if self.trans_fade { t * t * (3.0 - 2.0 * t) } else { ease_out_cubic(t) };
        if t < 1.0 {
            ctx.request_repaint();
        } else {
            self.prev = None;
        }
        let dir = self.trans_dir;
        let slide = 90.0;
        let center = self.canvas.center();

        if let Some((prev, view)) = &self.prev {
            if let Ok(entry) = &prev.content {
                let (alpha, shift, scale) = if self.trans_fade {
                    (1.0 - e, Vec2::ZERO, 1.0)
                } else {
                    let scale = if dir == 0.0 { 1.0 + 0.02 * e } else { 1.0 - 0.04 * e };
                    ((1.0 - e).powf(1.4), vec2(-dir * slide * e, 0.0), scale)
                };
                self.paint_entry(&painter, pal, Paint { entry, since: prev.since, view: *view, center, alpha, shift, scale });
            }
        }

        if let Some(cur) = &self.current {
            match &cur.content {
                Ok(entry) => {
                    let (shift, scale) = if self.trans_fade {
                        (Vec2::ZERO, 1.0)
                    } else {
                        (vec2(dir * slide * (1.0 - e), 0.0), 0.965 + 0.035 * e)
                    };
                    let next = self.paint_entry(
                        &painter,
                        pal,
                        Paint { entry, since: cur.since, view: self.view(), center, alpha: e, shift, scale },
                    );
                    if let Some(n) = next {
                        ctx.request_repaint_after(Duration::from_secs_f32(n.max(0.005)));
                    }
                }
                Err(msg) => {
                    let name = file_name(&cur.path);
                    let body = format!("{name}\n{msg}");
                    self.message_card(&painter, self.canvas, Icon::Warning, t!("Не удалось открыть файл", "Couldn't open the file"), &body, e, pal);
                }
            }
        } else if self.pending.is_none() {
            self.empty_state(ui, self.canvas, pal);
        }

        if let (Some(left), Some((pinned, _))) = (left_half, &self.compare) {
            label_chip(ui, pal, left, &file_name(&pinned.path));
            if let Some(cur) = &self.current {
                label_chip(ui, pal, self.canvas, &file_name(&cur.path));
            }
        }

        self.crop_paint(ui, pal);

        // Индикатор загрузки, если декодирование затянулось.
        if let Some(p) = &self.pending {
            let el = p.since.elapsed().as_secs_f32();
            if el > 0.15 {
                let a = ((el - 0.15) / 0.2).min(1.0);
                let r = Rect::from_center_size(self.canvas.center(), vec2(64.0, 64.0));
                painter.add(Shadow { offset: vec2(0.0, 6.0), blur: 24.0, spread: 0.0, color: pal.shadow.gamma_multiply(a) }.as_shape(r, 18.0));
                painter.rect_filled(r, 18.0, pal.surface.gamma_multiply(a));
                ui.put(r.shrink(18.0), egui::Spinner::new().size(28.0).color(pal.accent.gamma_multiply(a)));
            }
            ctx.request_repaint();
        }

        // Прогресс слайд-шоу — тонкая линия внизу.
        if let Some(s) = &self.slideshow {
            if !s.paused && self.pending.is_none() {
                let f = (s.shown_at.elapsed().as_secs_f32() / self.slide_interval).min(1.0);
                let y = area.bottom() - 2.0;
                let x1 = area.left() + area.width() * f;
                ui.painter().line_segment([pos2(area.left(), y), pos2(x1, y)], Stroke::new(2.0_f32, pal.accent.gamma_multiply(0.55)));
                ctx.request_repaint_after(Duration::from_millis(33));
            }
        }

        // Подсветка при перетаскивании файла в окно.
        let hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let da = ctx.animate_bool_with_time(Id::new("drop_hl"), hovering_files, 0.18);
        if da > 0.0 {
            let r = area.shrink(14.0);
            let p = ui.painter();
            p.rect_filled(r, 18.0, pal.accent.gamma_multiply(0.10 * da));
            p.rect_stroke(r, 18.0, Stroke::new(2.0_f32, pal.accent.gamma_multiply(da)));
            p.text(r.center(), Align2::CENTER_CENTER, t!("Отпустите, чтобы открыть", "Drop to open"), FontId::proportional(20.0), pal.text.gamma_multiply(da));
        }
    }

    /// Рисует изображение; возвращает время до следующего кадра анимации.
    pub fn paint_entry(&self, painter: &egui::Painter, pal: &Palette, p: Paint<'_>) -> Option<f32> {
        if p.alpha <= 0.002 {
            return None;
        }
        let e = p.entry;
        let v = p.view;
        let size = e.orig * v.zoom / self.ppp * p.scale;
        let center = p.center + v.offset + p.shift;
        let (tex, next) = e.texture_at(p.since.elapsed().as_secs_f32());

        let q = v.angle / FRAC_PI_2;
        let aligned = (q - q.round()).abs() < 0.01;
        let swapped = (q.round() as i32).rem_euclid(2) == 1;
        let screen = if swapped { vec2(size.y, size.x) } else { size } * vec2(v.sx.abs(), v.sy.abs());

        // Мягкая тень (только для непрозрачных картинок и без промежуточного поворота).
        if !e.has_alpha && aligned {
            let r = Rect::from_center_size(center, screen);
            painter.add(
                Shadow { offset: vec2(0.0, 10.0), blur: 40.0, spread: 0.0, color: pal.shadow.gamma_multiply(p.alpha) }
                    .as_shape(r, 2.0),
            );
        }

        let rot = egui::emath::Rot2::from_angle(v.angle);
        let place = |mesh: &mut Mesh| {
            for vert in &mut mesh.vertices {
                let r = rot * vert.pos.to_vec2();
                vert.pos = center + vec2(r.x * v.sx, r.y * v.sy);
            }
        };
        let local = Rect::from_center_size(Pos2::ZERO, size);

        if self.checker && e.has_alpha {
            let tile = 8.0;
            let ctex = checker_texture(painter.ctx());
            let mut mesh = Mesh::with_texture(ctex.id());
            let uv = Rect::from_min_max(Pos2::ZERO, (size / (2.0 * tile)).to_pos2());
            mesh.add_rect_with_uv(local, uv, pal.checker.gamma_multiply(p.alpha));
            place(&mut mesh);
            painter.add(Shape::mesh(mesh));
        }

        let mut mesh = Mesh::with_texture(tex.id());
        mesh.add_rect_with_uv(local, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(p.alpha));
        place(&mut mesh);
        painter.add(Shape::mesh(mesh));

        // Сетка пикселей при сильном увеличении.
        let step = v.zoom / self.ppp * p.scale;
        if self.pixel && aligned && step >= 8.0 && p.alpha > 0.5 {
            let r = Rect::from_center_size(center, screen);
            let clip = painter.clip_rect().intersect(r);
            let col = Color32::from_rgba_unmultiplied(128, 128, 128, (70.0 * p.alpha) as u8);
            let stroke = Stroke::new(1.0_f32, col);
            let first = |lo: f32, clip_lo: f32| lo + ((clip_lo - lo) / step).ceil().max(0.0) * step;
            let mut x = first(r.left(), clip.left());
            while x <= clip.right() {
                painter.line_segment([pos2(x, clip.top()), pos2(x, clip.bottom())], stroke);
                x += step;
            }
            let mut y = first(r.top(), clip.top());
            while y <= clip.bottom() {
                painter.line_segment([pos2(clip.left(), y), pos2(clip.right(), y)], stroke);
                y += step;
            }
        }
        next
    }

    #[allow(clippy::too_many_arguments)]
    fn message_card(&self, painter: &egui::Painter, rect: Rect, icon: Icon, title: &str, body: &str, alpha: f32, pal: &Palette) {
        let c = rect.center() - vec2(0.0, 40.0);
        paint_icon(painter, self.has_icons, c - vec2(0.0, 40.0), icon, 46.0, pal.text_dim.gamma_multiply(alpha));
        painter.text(c + vec2(0.0, 12.0), Align2::CENTER_CENTER, title, FontId::proportional(22.0), pal.text.gamma_multiply(alpha));
        let galley = painter.layout(
            body.to_string(),
            FontId::proportional(14.0),
            pal.text_dim.gamma_multiply(alpha),
            (rect.width() - 80.0).max(200.0),
        );
        let pos = c + vec2(-galley.size().x / 2.0, 34.0);
        painter.galley(pos, galley, pal.text_dim);
    }

    fn empty_state(&mut self, ui: &mut Ui, rect: Rect, pal: &Palette) {
        let a = ui.ctx().animate_bool_with_time(Id::new("empty_in"), true, 0.4);
        let painter = ui.painter_at(rect);
        let c = rect.center() - vec2(0.0, 30.0);
        let ring = Rect::from_center_size(c - vec2(0.0, 56.0), vec2(96.0, 96.0));
        painter.rect_filled(ring, 28.0, pal.surface.gamma_multiply(a));
        painter.rect_stroke(ring, 28.0, Stroke::new(1.0_f32, pal.stroke.gamma_multiply(a)));
        paint_icon(&painter, self.has_icons, ring.center(), Icon::Photo, 40.0, pal.accent.gamma_multiply(a));
        painter.text(c + vec2(0.0, 20.0), Align2::CENTER_CENTER, t!("Нет открытого изображения", "No image open"), FontId::proportional(22.0), pal.text.gamma_multiply(a));
        painter.text(
            c + vec2(0.0, 48.0),
            Align2::CENTER_CENTER,
            t!("Нажмите Ctrl+O или перетащите файл в окно", "Press Ctrl+O or drop a file here"),
            FontId::proportional(14.0),
            pal.text_dim.gamma_multiply(a),
        );
        let btn_rect = Rect::from_center_size(c + vec2(0.0, 96.0), vec2(170.0, 38.0));
        let btn = egui::Button::new(RichText::new(t!("Открыть файл…", "Open a file…")).color(Color32::WHITE).size(14.5))
            .fill(pal.accent)
            .stroke(Stroke::NONE)
            .rounding(10.0);
        if ui.put(btn_rect, btn).clicked() {
            self.actions.push(Action::Open);
        }
    }
}

fn label_chip(ui: &Ui, pal: &Palette, rect: Rect, text: &str) {
    let p = ui.painter_at(rect);
    let galley = p.layout_no_wrap(text.to_string(), FontId::proportional(13.0), pal.text);
    let size = galley.size() + vec2(20.0, 10.0);
    let r = Rect::from_center_size(pos2(rect.center().x, rect.top() + 18.0 + size.y / 2.0), size);
    p.rect(r, 9.0, pal.surface, Stroke::new(1.0_f32, pal.stroke));
    p.galley(r.min + vec2(10.0, 5.0), galley, pal.text);
}

/// Прямоугольник текстуры для участка (u0,v0)-(u1,v1) снимка с учётом
/// автоповорота макета и поворота/отражения вида. Возвращает UV четырёх углов.
pub fn corner_uvs(rotate: bool, crop: [f32; 4], xf: Xf) -> [Pos2; 4] {
    let corners = [(crop[0], crop[1]), (crop[2], crop[1]), (crop[2], crop[3]), (crop[0], crop[3])];
    corners.map(|(u, v)| {
        let (u, v) = crate::layout::unrotate(rotate, u, v);
        let (u, v) = xf.src_uv(u, v);
        pos2(u, v)
    })
}

/// Текстурированный прямоугольник с произвольными UV углов.
pub fn textured_quad(painter: &egui::Painter, tex: egui::TextureId, rect: Rect, uvs: [Pos2; 4], tint: Color32) {
    let mut mesh = Mesh::with_texture(tex);
    let pts = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()];
    for (p, uv) in pts.iter().zip(uvs) {
        mesh.vertices.push(egui::epaint::Vertex { pos: *p, uv, color: tint });
    }
    mesh.indices.extend_from_slice(&[0, 1, 2, 0, 2, 3]);
    painter.add(Shape::mesh(mesh));
}
