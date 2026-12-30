//! Предпросмотр печати: выбор макета, листание листов, запуск печати.

use eframe::egui::{
    self, epaint::Shadow, vec2, Align, Align2, Color32, FontId, Id, Layout, Order,
    Rect, RichText, Sense, Stroke, Ui,
};

use crate::edit::Xf;
use crate::layout::{self, Fit, PER_SHEET};
use crate::theme::Palette;
use crate::ui::{icon_button, icon_button_on, segmented, Icon};
use crate::view::{corner_uvs, textured_quad};
use crate::{file_name, Action, App, Msg};

/// Примерная область печати A4 для предпросмотра (поля ≈ 4 мм).
const A4: (f32, f32) = (202.0, 289.0);

#[derive(Default)]
pub struct PrintUi {
    pub all: bool,
    pub page: usize,
}

impl App {
    pub fn print_preview(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let Some(state) = self.print_ui.as_ref() else { return };
        let (all, mut page) = (state.all, state.page);
        let mut opts = self.print_opts;
        let mut acts = Vec::new();
        let mut start = false;

        let items: Vec<std::path::PathBuf> = match (&self.current, all) {
            (_, true) => self.files.clone(),
            (Some(c), false) => vec![c.path.clone()],
            _ => Vec::new(),
        };
        let (pw, ph) = if opts.landscape { (A4.1, A4.0) } else { A4 };
        let cells = layout::cells(pw, ph, &opts);
        let pages = layout::pages(items.len(), cells.len(), opts.repeat && !all);
        page = page.min(pages.len().saturating_sub(1));
        if let Some(pg) = pages.get(page) {
            for &(i, _) in pg {
                if self.current.as_ref().map(|c| &c.path) != Some(&items[i]) {
                    self.thumb_want.push(items[i].clone());
                }
            }
        }

        let screen = ctx.screen_rect();
        let card_size = vec2((screen.width() - 24.0).min(900.0), (screen.height() - 24.0).min(640.0)).max(vec2(280.0, 300.0));
        let card = Rect::from_center_size(screen.center() + vec2(0.0, (1.0 - a) * 12.0), card_size);
        let inner = card.shrink(18.0);
        let footer = Rect::from_min_max(egui::pos2(inner.left(), inner.bottom() - 36.0), inner.max);
        let body = Rect::from_min_max(inner.min, egui::pos2(inner.right(), footer.top() - 12.0));
        // Широкое окно — лист слева, параметры справа; узкое — лист сверху.
        let wide = inner.width() >= 600.0;
        let (sheet_rect, settings_rect) = if wide {
            let sw = 300.0;
            (
                Rect::from_min_max(body.min, egui::pos2(body.right() - sw - 18.0, body.bottom())),
                Rect::from_min_max(egui::pos2(body.right() - sw, body.top()), body.max),
            )
        } else {
            let h = (body.height() * 0.42).max(120.0).min(body.height() - 80.0);
            (
                Rect::from_min_max(body.min, egui::pos2(body.right(), body.top() + h)),
                Rect::from_min_max(egui::pos2(body.left(), body.top() + h + 12.0), body.max),
            )
        };
        let mut new_all = all;
        egui::Area::new(Id::new("print_preview"))
            .fixed_pos(card.min)
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                let _ = ui.allocate_exact_size(card.size(), Sense::click());
                let p = ui.painter();
                p.add(Shadow { offset: vec2(0.0, 8.0), blur: 28.0, spread: 0.0, color: pal.shadow }.as_shape(card, 16.0));
                p.rect(card, 16.0, pal.surface, Stroke::new(1.0_f32, pal.stroke));

                // ── лист ──
                let s = ((sheet_rect.width() - 16.0) / pw).min((sheet_rect.height() - 16.0) / ph).max(0.1);
                let sheet = Rect::from_center_size(sheet_rect.center(), vec2(pw, ph) * s);
                let sp = ui.painter_at(sheet_rect);
                sp.add(Shadow { offset: vec2(0.0, 6.0), blur: 24.0, spread: 0.0, color: pal.shadow }.as_shape(sheet.expand(4.0 * s), 2.0));
                sp.rect_filled(sheet.expand(4.0 * s), 2.0, Color32::WHITE);
                if let Some(pg) = pages.get(page) {
                    for &(i, ci) in pg {
                        self.paint_cell(&sp, &items[i], cells[ci], sheet.min, s, &opts);
                    }
                }

                // ── параметры (прокручиваются, если не помещаются) ──
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(settings_rect).layout(Layout::top_down(Align::LEFT)));
                child.set_clip_rect(settings_rect);
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut child, |ui| {
                    ui.set_width(settings_rect.width() - 12.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if wide {
                        ui.label(RichText::new(t!("Печать", "Print")).size(19.0).color(pal.text));
                        ui.add_space(6.0);
                    }
                    let label = |ui: &mut Ui, t: &str| {
                        ui.add_space(4.0);
                        ui.label(RichText::new(t).size(12.0).color(pal.text_dim));
                    };
                    label(ui, t!("Снимки", "Images"));
                    let n_all = tf!("Все в папке ({})", "All in folder ({})", self.files.len());
                    if let Some(i) = segmented(ui, pal, &[t!("Текущий", "Current"), &n_all], all as usize, true) {
                        new_all = i == 1;
                        page = 0;
                    }
                    label(ui, t!("Размер на листе", "Size on the sheet"));
                    let names: Vec<&str> = Fit::all().iter().map(|f| f.1).collect();
                    let cur = Fit::all().iter().position(|f| f.0 == opts.fit).unwrap_or(0);
                    if let Some(i) = segmented(ui, pal, &names, cur, true) {
                        opts.fit = Fit::all()[i].0;
                        page = 0;
                    }
                    let sized = matches!(opts.fit, Fit::Size(..));
                    label(ui, if sized { t!("На листе — сколько поместится", "As many as fit on the sheet") } else { t!("Снимков на листе", "Images per sheet") });
                    let per: Vec<String> = PER_SHEET.iter().map(|n| n.to_string()).collect();
                    let per: Vec<&str> = per.iter().map(String::as_str).collect();
                    let sel = PER_SHEET.iter().position(|&n| n == opts.per_sheet).unwrap_or(0);
                    if let Some(i) = segmented(ui, pal, &per, sel, !sized) {
                        opts.per_sheet = PER_SHEET[i];
                        page = 0;
                    }
                    label(ui, t!("Ориентация", "Orientation"));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (icon, tip, land) in [(Icon::Portrait, t!("Книжная", "Portrait"), false), (Icon::Landscape, t!("Альбомная", "Landscape"), true)] {
                            if icon_button_on(ui, self.has_icons, icon, tip, true, opts.landscape == land, pal).clicked() {
                                opts.landscape = land;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.checkbox(&mut opts.auto_rotate, t!("Поворачивать снимки по листу", "Rotate images to fit the sheet"));
                    ui.add_enabled(!all && cells.len() > 1, egui::Checkbox::new(&mut opts.repeat, t!("Заполнить лист копиями", "Fill the sheet with copies")));
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(tf!("Листов: {}. Поля и размер бумаги — в настройках принтера.", "Sheets: {}. Set margins and paper size in the printer settings.", pages.len()))
                                .size(12.0)
                                .color(pal.text_dim),
                        )
                        .wrap(),
                    );
                });

                // ── листание и кнопки ──
                let mut foot = ui.new_child(egui::UiBuilder::new().max_rect(footer).layout(Layout::left_to_right(Align::Center)));
                foot.set_clip_rect(footer);
                let ui = &mut foot;
                if pages.len() > 1 {
                    if icon_button(ui, self.has_icons, Icon::Prev, t!("Предыдущий лист", "Previous sheet"), page > 0, pal).clicked() {
                        page -= 1;
                    }
                    ui.label(RichText::new(format!("{} / {}", page + 1, pages.len())).size(13.0).color(pal.text_dim));
                    if icon_button(ui, self.has_icons, Icon::Next, t!("Следующий лист", "Next sheet"), page + 1 < pages.len(), pal).clicked() {
                        page += 1;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let go = egui::Button::new(RichText::new(t!("Печать…", "Print…")).color(Color32::WHITE))
                        .fill(pal.accent)
                        .min_size(vec2(110.0, 34.0))
                        .rounding(9.0);
                    if ui.add_enabled(!items.is_empty() && !self.busy, go).clicked() {
                        start = true;
                    }
                    if ui.add(egui::Button::new(t!("Отмена", "Cancel")).min_size(vec2(84.0, 34.0)).rounding(9.0)).clicked() {
                        acts.push(Action::Escape);
                    }
                });
            });

        self.print_opts = opts;
        if let Some(st) = &mut self.print_ui {
            st.all = new_all;
            st.page = page;
        }
        self.actions.extend(acts);
        if start {
            let cur_path = self.current.as_ref().map(|c| c.path.clone());
            let xf = self.xf;
            let items: Vec<(std::path::PathBuf, Xf)> = items
                .into_iter()
                .map(|p| {
                    let x = if Some(&p) == cur_path.as_ref() { xf } else { Xf::default() };
                    (p, x)
                })
                .collect();
            self.print_ui = None;
            self.start_print(ctx, items, opts);
        }
    }

    /// Рисует снимок в ячейке листа предпросмотра.
    fn paint_cell(&self, p: &egui::Painter, path: &std::path::Path, cell: layout::R, origin: egui::Pos2, s: f32, opts: &layout::Opts) {
        let to_screen = |r: layout::R| Rect::from_min_size(origin + vec2(r[0], r[1]) * s, vec2(r[2], r[3]) * s);
        // Текстура, её размер (с учётом поворота вида) и преобразование.
        let src = match &self.current {
            Some(c) if c.path == path => self.entry().map(|e| {
                let (tex, _) = e.texture_at(c.since.elapsed().as_secs_f32());
                (tex.id(), App::eff_size(e, self.xf), self.xf)
            }),
            _ => match self.thumbs.get(path) {
                Some(Some(t)) => {
                    let [w, h] = t.size();
                    Some((t.id(), vec2(w as f32, h as f32), Xf::default()))
                }
                _ => None,
            },
        };
        match src {
            Some((tex, size, xf)) => {
                let pl = layout::place(size.x, size.y, cell, opts.fit, opts.auto_rotate);
                textured_quad(p, tex, to_screen(pl.rect), corner_uvs(pl.rotate, pl.crop, xf), Color32::WHITE);
            }
            None => {
                let r = to_screen(cell).shrink(2.0);
                p.rect_filled(r, 2.0, Color32::from_gray(232));
                let name = file_name(path);
                p.text(r.center(), Align2::CENTER_CENTER, name, FontId::proportional(10.0), Color32::from_gray(140));
            }
        }
        if matches!(opts.fit, Fit::Size(..)) {
            p.rect_stroke(to_screen(cell), 0.0, Stroke::new(0.5_f32, Color32::from_gray(200)));
        }
    }

    fn start_print(&mut self, ctx: &egui::Context, items: Vec<(std::path::PathBuf, Xf)>, opts: layout::Opts) {
        #[cfg(windows)]
        {
            let owner = self.hwnd;
            let tx = self.msg_tx.clone();
            let ctx = ctx.clone();
            let title = match items.as_slice() {
                [(p, _)] => file_name(p),
                _ => tf!("Rilux — {} снимков", "Rilux — {} images", items.len()),
            };
            self.busy = true;
            self.show_toast(t!("Выберите принтер…", "Choose a printer…"));
            std::thread::spawn(move || {
                let job = crate::print::Job { items, opts, title };
                let progress = |s: String| {
                    let _ = tx.send(Msg::Toast(s));
                    ctx.request_repaint();
                };
                let res = crate::print::print_job(&job, owner, &progress);
                let msg = match res {
                    Ok(true) => Some(t!("Задание отправлено на принтер", "Sent to the printer").to_string()),
                    Ok(false) => None,
                    Err(e) => Some(tf!("Ошибка печати: {e}", "Printing failed: {e}")),
                };
                let _ = tx.send(Msg::PrintDone(msg));
                ctx.request_repaint();
            });
        }
        // macOS и Linux: PDF во временной папке → системный просмотрщик → ⌘P.
        #[cfg(not(windows))]
        {
            let tx = self.msg_tx.clone();
            let ctx = ctx.clone();
            let stem = match items.as_slice() {
                [(p, _)] => file_name(p),
                _ => tf!("{} снимков", "{} images", items.len()),
            };
            let safe: String = stem.chars().map(|c| if c == '/' || c == ':' { '_' } else { c }).collect();
            let out = std::env::temp_dir().join(format!("Rilux — {safe}.pdf"));
            self.busy = true;
            self.show_toast(t!("Готовлю листы к печати…", "Preparing sheets for printing…"));
            std::thread::spawn(move || {
                let progress = |s: String| {
                    let _ = tx.send(Msg::Toast(s));
                    ctx.request_repaint();
                };
                let msg = match crate::pdf::render(&items, &opts, &out, &progress) {
                    Ok(_) => {
                        #[cfg(target_os = "macos")]
                        let opened = std::process::Command::new("open").arg("-a").arg("Preview").arg(&out).status();
                        #[cfg(not(target_os = "macos"))]
                        let opened = std::process::Command::new("xdg-open").arg(&out).status();
                        if opened.is_ok_and(|s| s.success()) {
                            if cfg!(target_os = "macos") {
                                t!("Листы открыты в «Просмотре» — нажмите ⌘P", "The sheets are open in Preview. Press ⌘P").to_string()
                            } else {
                                t!("Листы открыты в просмотрщике PDF — распечатайте оттуда", "The sheets are open in the PDF viewer. Print them from there").to_string()
                            }
                        } else {
                            tf!("PDF сохранён: {}", "PDF saved: {}", out.display())
                        }
                    }
                    Err(e) => tf!("Ошибка печати: {e}", "Printing failed: {e}"),
                };
                let _ = tx.send(Msg::PrintDone(Some(msg)));
                ctx.request_repaint();
            });
        }
    }
}
