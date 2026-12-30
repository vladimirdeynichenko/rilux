//! Сообщение о новой версии и окно обновления.

use eframe::egui::{self, vec2, Align, Align2, Color32, Id, Layout, Margin, Order, RichText, ScrollArea, ViewportCommand};

use crate::theme::Palette;
use crate::ui::{icon_button, open_url, pill, Icon};
use crate::update::{self, State, Updater, NOW, PAGE};
use crate::{Action, App};

fn primary(ui: &mut egui::Ui, pal: &Palette, text: &str) -> bool {
    let b = egui::Button::new(RichText::new(text).color(Color32::WHITE)).fill(pal.accent);
    ui.add(b.min_size(vec2(110.0, 32.0)).rounding(9.0)).clicked()
}

fn secondary(ui: &mut egui::Ui, text: &str, tip: &str) -> bool {
    let r = ui.add(egui::Button::new(text).min_size(vec2(90.0, 32.0)).rounding(9.0));
    if tip.is_empty() { r } else { r.on_hover_text(tip) }.clicked()
}

impl App {
    /// Плашка под сведениями о снимке; исчезает вместе с панелями.
    pub fn update_notice(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let Some(v) = self.update_news.clone() else { return };
        if self.fullscreen || self.slideshow.is_some() {
            return;
        }
        egui::Area::new(Id::new("update_notice")).fixed_pos(self.area.min + vec2(14.0, 58.0)).order(Order::Foreground).show(ctx, |ui| {
            ui.set_opacity(a);
            pill(pal).inner_margin(Margin { left: 14.0, right: 6.0, top: 4.0, bottom: 4.0 }).show(ui, |ui| {
                // Строка сразу в высоту кнопки, иначе надпись окажется выше середины.
                let usual = std::mem::replace(&mut ui.spacing_mut().interact_size.y, 36.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = usual;
                    ui.spacing_mut().item_spacing.x = 8.0;
                    ui.label(RichText::new(format!("Вышел Rilux {v}")).size(13.5).color(pal.text));
                    let b = egui::Button::new(RichText::new("Обновить").size(13.0).color(Color32::WHITE)).fill(pal.accent).rounding(8.0);
                    if ui.add(b).clicked() {
                        self.actions.push(Action::Update);
                    }
                    if icon_button(ui, self.has_icons, Icon::Close, "Напомнить завтра", true, pal).clicked() {
                        update::later();
                        self.update_news = None;
                    }
                });
            });
        });
    }

    pub fn update_dialog(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let Some(can) = self.update.as_ref().map(|u| u.can) else { return };
        let state = self.update.as_ref().map(Updater::state).unwrap();
        let mut close = false;
        let mut install = None;
        egui::Area::new(Id::new("update"))
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(ctx.screen_rect().center() + vec2(0.0, (1.0 - a) * 12.0))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin::same(22.0)).rounding(16.0).show(ui, |ui| {
                    ui.set_width(440.0);
                    let title = |ui: &mut egui::Ui, t: &str| {
                        ui.label(RichText::new(t).size(18.0).color(pal.text));
                        ui.add_space(6.0);
                    };
                    let dim = |ui: &mut egui::Ui, t: &str| {
                        ui.add(egui::Label::new(RichText::new(t).size(13.5).color(pal.text_dim)).wrap());
                    };
                    let buttons = |ui: &mut egui::Ui, add: &mut dyn FnMut(&mut egui::Ui)| {
                        ui.add_space(14.0);
                        ui.allocate_ui_with_layout(vec2(440.0, 32.0), Layout::right_to_left(Align::Center), add);
                    };
                    match state {
                        State::Checking => {
                            title(ui, "Проверяю обновления");
                            ui.spinner();
                        }
                        State::Latest => {
                            title(ui, "У вас последняя версия");
                            dim(ui, &format!("Rilux {NOW}"));
                            buttons(ui, &mut |ui| close |= secondary(ui, "Закрыть", ""));
                        }
                        State::Offer(r) => {
                            title(ui, &format!("Вышел Rilux {}", r.version));
                            let how = if can {
                                "Rilux закроется и сам откроется снова. Настройки сохранятся."
                            } else {
                                "Эту копию можно обновить только вручную."
                            };
                            dim(ui, &format!("У вас {NOW}. {how}"));
                            ui.add_space(8.0);
                            ScrollArea::vertical().max_height(240.0).auto_shrink([false, true]).show(ui, |ui| {
                                for (head, t) in update::plain(&r.notes) {
                                    if head {
                                        ui.add_space(4.0);
                                    }
                                    let t = RichText::new(t).size(13.5).color(pal.text);
                                    ui.add(egui::Label::new(if head { t.strong() } else { t }).wrap());
                                }
                            });
                            buttons(ui, &mut |ui| {
                                if primary(ui, pal, if can { "Обновить" } else { "Открыть страницу" }) {
                                    if can {
                                        install = Some(r.clone());
                                    } else {
                                        open_url(PAGE);
                                        close = true;
                                    }
                                }
                                if secondary(ui, "Позже", "Напомнить завтра") {
                                    update::later();
                                    self.update_news = None;
                                    close = true;
                                }
                                if secondary(ui, "Пропустить версию", "Не напоминать до следующей версии") {
                                    update::skip(&r.version);
                                    self.update_news = None;
                                    close = true;
                                }
                            });
                        }
                        State::Loading(p) => {
                            title(ui, if p < 1.0 { "Скачиваю обновление" } else { "Устанавливаю" });
                            ui.add(egui::ProgressBar::new(p).show_percentage());
                            if p < 1.0 {
                                buttons(ui, &mut |ui| close |= secondary(ui, "Отмена", ""));
                            }
                        }
                        State::Restart => title(ui, "Перезапускаю Rilux"),
                        State::Failed(e) => {
                            title(ui, "Не получилось обновить");
                            dim(ui, &e);
                            buttons(ui, &mut |ui| {
                                if primary(ui, pal, "Скачать вручную") {
                                    open_url(PAGE);
                                    close = true;
                                }
                                close |= secondary(ui, "Закрыть", "");
                            });
                        }
                    }
                });
            });
        if let (Some(r), Some(u)) = (install, &mut self.update) {
            u.install(ctx, r, self.current.as_ref().map(|c| c.path.clone()));
        }
        if close {
            self.actions.push(Action::Escape);
        }
    }

    /// Обновление готово — закрыться обычным путём: удаления и записи завершатся.
    pub fn update_tick(&mut self, ctx: &egui::Context) {
        if self.update_done.swap(false, std::sync::atomic::Ordering::Relaxed) {
            self.update_news = update::news().filter(|_| self.updates);
        }
        if self.update.as_ref().is_some_and(|u| matches!(u.state(), State::Restart)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
    }
}
