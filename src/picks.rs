//! Отбор снимков: отметки, фильтр, копирование и перемещение в папку,
//! переименование и отмена этих действий.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::{
    self, vec2, Align, Align2, Color32, Id, Key, Layout, Margin, Order, Rect, RichText, Sense,
};

use crate::theme::{keys, Palette};
use crate::ui::{icon_button_on, paint_icon, pill, Icon};
use crate::{export, file_name, loader, Action, App, Msg};

/// Действие, которое возвращает Ctrl+Z.
pub struct UndoOp {
    pub at: Instant,
    pub kind: UndoKind,
}

pub enum UndoKind {
    /// Перемещённые файлы (откуда, куда) и те из них, что были отмечены.
    Move(Vec<(PathBuf, PathBuf)>, HashSet<PathBuf>),
    /// Прежнее содержимое перезаписанного файла и состояние файла после записи.
    Content(PathBuf, Vec<u8>, Option<Stamp>),
}

pub type Stamp = (u64, std::time::SystemTime);

pub fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Transfer {
    Copy,
    Move,
    /// Возврат перемещённого на место.
    Back,
}

pub struct RenameUi {
    pub path: PathBuf,
    pub stem: String,
    pub error: Option<String>,
    focused: bool,
}

/// Переносит файл; между дисками — копированием с последующим удалением.
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(t!("файл с таким именем уже есть", "a file with this name already exists").into());
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    copy_file(from, to)?;
    std::fs::remove_file(from).map_err(|e| {
        // Исходник остался на месте — лишняя копия не нужна.
        let _ = std::fs::remove_file(to);
        e.to_string()
    })
}

fn copy_file(from: &Path, to: &Path) -> Result<(), String> {
    if to.exists() {
        return Err(t!("файл с таким именем уже есть", "a file with this name already exists").into());
    }
    let res = std::fs::copy(from, to).map_err(|e| e.to_string());
    if res.is_err() {
        let _ = std::fs::remove_file(to);
        return res.map(|_| ());
    }
    // Дата файла нужна для сортировки по времени.
    if let Ok(t) = std::fs::metadata(from).and_then(|m| m.modified()) {
        if let Ok(f) = std::fs::File::options().write(true).open(to) {
            let _ = f.set_modified(t);
        }
    }
    Ok(())
}

/// Проверяет новое имя (без расширения).
fn check_name(stem: &str) -> Result<(), &'static str> {
    if stem.trim().is_empty() {
        return Err(t!("Введите имя", "Enter a name"));
    }
    let bad: &[char] = if cfg!(windows) { &['\\', '/', ':', '*', '?', '"', '<', '>', '|'] } else { &['/'] };
    if stem.contains(bad) || stem.chars().any(char::is_control) {
        return Err(if cfg!(windows) { t!("Нельзя использовать \\ / : * ? \" < > |", "Not allowed: \\ / : * ? \" < > |") } else { t!("Нельзя использовать /", "Not allowed: /") });
    }
    let base = stem.split('.').next().unwrap_or("").trim().to_uppercase();
    let numbered = |p: &str| base.strip_prefix(p).is_some_and(|n| n.len() == 1 && ("1"..="9").contains(&n));
    if cfg!(windows) && (["CON", "PRN", "AUX", "NUL"].contains(&base.as_str()) || numbered("COM") || numbered("LPT")) {
        return Err(t!("Это имя занято системой", "This name is reserved by the system"));
    }
    Ok(())
}

/// Одно и то же ли это место на диске («a.jpg» и «A.jpg» в Windows).
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

impl App {
    /// Отмеченные файлы открытой папки по порядку имён.
    pub fn marked_here(&self) -> Vec<PathBuf> {
        let Some(dir) = &self.watched_dir else { return Vec::new() };
        let mut v: Vec<PathBuf> = self
            .marks
            .iter()
            .filter(|p| p.parent() == Some(dir) && !self.pending_deletes.iter().any(|d| &d.path == *p))
            .cloned()
            .collect();
        v.sort_by(|a, b| loader::natural_cmp(&file_name(a), &file_name(b)));
        v
    }

    pub fn is_marked(&self) -> bool {
        self.current.as_ref().is_some_and(|c| self.marks.contains(&c.path))
    }

    pub fn toggle_mark(&mut self) {
        let Some(p) = self.current_path() else { return };
        let on = !self.marks.remove(&p);
        if on {
            self.marks.insert(p);
        } else if self.only_marked {
            // Снятый с отметки снимок не исчезает из-под рук, пока его смотрят.
            self.keep_shown = Some(p);
        }
        let n = self.marked_here().len();
        self.show_toast(if on { tf!("Отмечено · всего {n}", "Marked · {n} in total") } else { tf!("Отметка снята · осталось {n}", "Unmarked · {n} left") });
    }

    pub fn toggle_only_marked(&mut self, ctx: &egui::Context) {
        if !self.only_marked && self.marked_here().is_empty() {
            self.show_toast(t!("Сначала отметьте снимки клавишей M", "Mark some images with M first"));
            return;
        }
        self.only_marked = !self.only_marked;
        self.relist(ctx);
        self.show_toast(if self.only_marked { t!("Показаны только отмеченные", "Showing marked images only") } else { t!("Показаны все снимки", "Showing all images") });
    }

    pub fn clear_marks(&mut self, ctx: &egui::Context) {
        for p in self.marked_here() {
            self.marks.remove(&p);
        }
        if self.only_marked {
            self.only_marked = false;
            self.relist(ctx);
        }
        self.show_toast(t!("Отметки сняты", "All marks cleared"));
    }

    /// Заново читает папку; если текущего снимка в списке нет, открывает ближайший.
    pub fn relist(&mut self, ctx: &egui::Context) {
        self.keep_shown = None;
        let Some(dir) = self.watched_dir.clone() else { return };
        let cur = self.current_path();
        self.files = self.listing(&dir);
        self.strip_seen = None;
        match cur.as_ref().and_then(|c| self.files.iter().position(|p| p == c)) {
            Some(i) => {
                self.index = i;
                self.schedule(ctx);
            }
            None => self.go_to(ctx, self.index, 0.0),
        }
    }

    /// Папка для F6/F7: запомненная или выбранная сейчас.
    fn target_dir(&mut self, ask: bool) -> Option<PathBuf> {
        if !ask {
            if let Some(d) = self.dest_dir.clone().filter(|d| d.is_dir()) {
                return Some(d);
            }
        }
        let start = self.dest_dir.clone().filter(|d| d.is_dir()).or_else(|| self.watched_dir.clone());
        let mut dlg = rfd::FileDialog::new().set_title(t!("Выберите папку", "Choose a folder"));
        if let Some(d) = start {
            dlg = dlg.set_directory(d);
        }
        let d = dlg.pick_folder()?;
        self.dest_dir = Some(d.clone());
        Some(d)
    }

    pub fn send_to_folder(&mut self, ctx: &egui::Context, files: Vec<PathBuf>, kind: Transfer, ask: bool) {
        if self.busy || files.is_empty() {
            return;
        }
        let Some(dir) = self.target_dir(ask) else { return };
        if files.iter().any(|f| f.parent() == Some(&dir)) {
            self.show_toast(keys(t!("Снимки уже в этой папке. Другая папка — Shift+F6 или Shift+F7", "The images are already in this folder. Use Shift+F6 or Shift+F7 for another one")));
            return;
        }
        let mut taken = HashSet::new();
        let pairs = files
            .into_iter()
            .map(|f| {
                // Разные файлы не должны получить одно свободное имя.
                let mut to = export::unique(&dir.join(f.file_name().unwrap_or_default()));
                while !taken.insert(to.clone()) {
                    to = export::unique(&to.with_file_name(format!("_{}", file_name(&to))));
                }
                (f, to)
            })
            .collect();
        self.transfer(ctx, pairs, kind);
    }

    fn transfer(&mut self, ctx: &egui::Context, pairs: Vec<(PathBuf, PathBuf)>, kind: Transfer) {
        self.busy = true;
        self.show_toast(if kind == Transfer::Copy { t!("Копирование…", "Copying…") } else { t!("Перемещение…", "Moving…") });
        let (tx, ctx) = (self.msg_tx.clone(), ctx.clone());
        self.jobs.push(std::thread::spawn(move || {
            let (mut done, mut errors) = (Vec::new(), Vec::new());
            for (from, to) in pairs {
                let r = if kind == Transfer::Copy { copy_file(&from, &to) } else { move_file(&from, &to) };
                match r {
                    Ok(()) => done.push((from, to)),
                    Err(e) => errors.push(format!("{}: {e}", file_name(&from))),
                }
            }
            let _ = tx.send(Msg::Transferred(kind, done, errors));
            ctx.request_repaint();
        }));
    }

    pub fn transferred(&mut self, ctx: &egui::Context, kind: Transfer, done: Vec<(PathBuf, PathBuf)>, errors: Vec<String>) {
        self.busy = false;
        let what = match done.as_slice() {
            [(from, _)] => tf!("«{}»", "“{}”", file_name(from)),
            _ => tf!("Снимков: {}", "{} images", done.len()),
        };
        let to = done.first().and_then(|d| d.1.parent()).map(file_name).unwrap_or_default();
        if !done.is_empty() {
            match kind {
                Transfer::Copy => self.show_toast(tf!("{what} — скопировано в «{to}»", "{what} copied to “{to}”")),
                Transfer::Move => {
                    let from: Vec<PathBuf> = done.iter().map(|d| d.0.clone()).collect();
                    let marked = from.iter().filter(|p| self.marks.remove(*p)).cloned().collect();
                    self.remove_from_list(ctx, &from);
                    self.undo_ops.push(UndoOp { at: Instant::now(), kind: UndoKind::Move(done, marked) });
                    self.show_toast(keys(&tf!("{what} — перемещено в «{to}». Отменить — Ctrl+Z", "{what} moved to “{to}”. Undo with Ctrl+Z")));
                }
                Transfer::Back => {
                    self.show_restored(ctx, &done[0].1);
                    self.show_toast(t!("Снимки возвращены на место", "Images moved back"));
                }
            }
        }
        if let Some(e) = errors.first() {
            let more = if errors.len() > 1 { tf!(" (и ещё {})", " (and {} more)", errors.len() - 1) } else { String::new() };
            self.show_toast(tf!("Не удалось: {e}{more}", "Failed: {e}{more}"));
        }
    }

    /// Открывает вернувшийся файл вместе с его папкой.
    pub fn show_restored(&mut self, ctx: &egui::Context, path: &Path) {
        if self.only_marked && !self.marks.contains(path) {
            self.only_marked = false;
        }
        if let Some(dir) = path.parent() {
            if self.watched_dir.as_deref() != Some(dir) {
                self.watch(ctx, dir);
            }
            self.files = self.listing(dir);
        }
        if !self.files.iter().any(|p| p == path) {
            self.files.push(path.to_path_buf());
        }
        self.strip_seen = None;
        let i = self.files.iter().position(|p| p == path).unwrap_or(0);
        self.go_to(ctx, i, -1.0);
    }

    /// Убирает файлы из списка; если среди них текущий, показывает следующий.
    pub fn remove_from_list(&mut self, ctx: &egui::Context, gone: &[PathBuf]) {
        let set: HashSet<&PathBuf> = gone.iter().collect();
        let cur = self.current_path();
        let before = self.files[..self.index.min(self.files.len())].iter().filter(|p| !set.contains(p)).count();
        self.files.retain(|p| !set.contains(p));
        for p in gone {
            self.cache.remove(p);
            self.thumbs.remove(p);
        }
        if self.compare.as_ref().is_some_and(|c| set.contains(&c.0.path)) {
            self.compare = None;
        }
        if self.files.is_empty() && self.only_marked {
            self.only_marked = false;
            if let Some(dir) = self.watched_dir.clone() {
                self.files = self.listing(&dir);
                self.files.retain(|p| !set.contains(p));
            }
        }
        self.strip_seen = None;
        if self.files.is_empty() {
            let view = self.view();
            self.prev = self.current.take().map(|s| (s, view));
            self.trans_start = Instant::now();
            self.pending = None;
            self.index = 0;
            return;
        }
        self.index = before.min(self.files.len() - 1);
        if cur.is_some_and(|c| set.contains(&c)) {
            self.go_to(ctx, self.index, 1.0);
        } else {
            self.schedule(ctx);
        }
    }

    pub fn undo_op(&mut self, ctx: &egui::Context) {
        let Some(op) = self.undo_ops.pop() else { return };
        match op.kind {
            UndoKind::Move(pairs, marked) => {
                self.marks.extend(marked);
                self.transfer(ctx, pairs.into_iter().map(|(a, b)| (b, a)).collect(), Transfer::Back);
            }
            UndoKind::Content(path, bytes, after) => {
                if stamp(&path) != after {
                    self.show_toast(t!("Файл с тех пор изменился — отменить обрезку нельзя", "The file has changed since then, the crop can't be undone"));
                    return;
                }
                let r = crate::edit::write_atomic(&path, |tmp| std::fs::write(tmp, &bytes).map_err(|e| e.to_string()));
                match r {
                    Ok(()) => {
                        self.reload(ctx, path);
                        self.show_toast(t!("Прежний снимок возвращён", "The previous image is back"));
                    }
                    Err(e) => self.show_toast(tf!("Не удалось вернуть снимок: {e}", "Couldn't restore the image: {e}")),
                }
            }
        }
    }

    // ───────────── переименование ─────────────

    pub fn open_rename(&mut self) {
        let Some(cur) = &self.current else { return };
        let stem = cur.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.rename = Some(RenameUi { path: cur.path.clone(), stem, error: None, focused: false });
    }

    pub fn apply_rename(&mut self, ctx: &egui::Context) {
        let Some(st) = &mut self.rename else { return };
        let stem = st.stem.trim().trim_end_matches('.').to_string();
        if let Err(e) = check_name(&stem) {
            st.error = Some(e.into());
            return;
        }
        let from = st.path.clone();
        let ext = from.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let to = from.with_file_name(format!("{stem}{ext}"));
        if to == from {
            self.rename = None;
            return;
        }
        // Смена только регистра букв — это тот же файл.
        let res = if to.exists() && !same_file(&from, &to) {
            Err(t!("Файл с таким именем уже есть", "A file with this name already exists").to_string())
        } else {
            std::fs::rename(&from, &to).map_err(|e| e.to_string())
        };
        if let Err(e) = res {
            st.error = Some(e);
            return;
        }
        self.rename = None;
        self.renamed(ctx, &from, &to);
        let marked = HashSet::new();
        self.undo_ops.push(UndoOp { at: Instant::now(), kind: UndoKind::Move(vec![(from, to)], marked) });
        self.show_toast(keys(t!("Файл переименован. Отменить — Ctrl+Z", "File renamed. Undo with Ctrl+Z")));
    }

    fn renamed(&mut self, ctx: &egui::Context, from: &Path, to: &Path) {
        if self.marks.remove(from) {
            self.marks.insert(to.to_path_buf());
        }
        if let Some(c) = self.cache.remove(from) {
            self.cache.insert(to.to_path_buf(), c);
        }
        if let Some(t) = self.thumbs.remove(from) {
            self.thumbs.insert(to.to_path_buf(), t);
        }
        if let Some(c) = self.current.as_mut().filter(|c| c.path == from) {
            c.path = to.to_path_buf();
        }
        if let Some(p) = self.pending.as_mut().filter(|p| p.path == from) {
            p.path = to.to_path_buf();
        }
        if let Some((c, _)) = self.compare.as_mut().filter(|c| c.0.path == from) {
            c.path = to.to_path_buf();
        }
        for p in self.files.iter_mut().filter(|p| *p == from) {
            *p = to.to_path_buf();
        }
        self.relist(ctx);
    }

    pub fn rename_dialog(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let mut acts = Vec::new();
        let Some(st) = &mut self.rename else { return };
        egui::Area::new(Id::new("rename"))
            .pivot(Align2::CENTER_CENTER)
            .fixed_pos(ctx.screen_rect().center() + vec2(0.0, (1.0 - a) * 12.0))
            .order(Order::Tooltip)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin::same(22.0)).rounding(16.0).show(ui, |ui| {
                    ui.set_width(400.0);
                    ui.label(RichText::new(t!("Переименовать", "Rename")).size(18.0).color(pal.text));
                    ui.add_space(8.0);
                    let id = Id::new("rename_edit");
                    let v = ui.visuals_mut();
                    v.extreme_bg_color = pal.surface_hover;
                    v.selection.bg_fill = pal.accent.gamma_multiply(0.35);
                    ui.horizontal(|ui| {
                        let ext = st.path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
                        let edit = egui::TextEdit::singleline(&mut st.stem)
                            .id(id)
                            .desired_width(340.0)
                            .margin(Margin::symmetric(8.0, 7.0));
                        let r = ui.add(edit);
                        ui.label(RichText::new(ext).color(pal.text_dim));
                        if !st.focused {
                            st.focused = true;
                            r.request_focus();
                            let mut s = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                            let all = egui::text::CCursorRange::two(
                                egui::text::CCursor::new(0),
                                egui::text::CCursor::new(st.stem.chars().count()),
                            );
                            s.cursor.set_char_range(Some(all));
                            s.store(ui.ctx(), id);
                        }
                        if r.changed() {
                            st.error = None;
                        }
                    });
                    ui.add_space(4.0);
                    let note = st.error.clone().unwrap_or_else(|| t!("Расширение не меняется", "The extension stays the same").into());
                    let col = if st.error.is_some() { Color32::from_rgb(230, 90, 80) } else { pal.text_dim };
                    ui.add(egui::Label::new(RichText::new(note).size(12.5).color(col)).wrap());
                    ui.add_space(10.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let ok = egui::Button::new(RichText::new(t!("Переименовать", "Rename")).color(Color32::WHITE))
                            .fill(pal.accent)
                            .min_size(vec2(130.0, 32.0))
                            .rounding(9.0);
                        if ui.add(ok).clicked() {
                            acts.push(Action::ConfirmRename);
                        }
                        if ui.add(egui::Button::new(t!("Отмена", "Cancel")).min_size(vec2(90.0, 32.0)).rounding(9.0)).clicked() {
                            acts.push(Action::Escape);
                        }
                    });
                });
            });
        self.actions.extend(acts);
    }

    // ───────────── панель отметок ─────────────

    pub fn marks_bar(&mut self, ctx: &egui::Context, pal: &Palette, a: f32) {
        let n = self.marked_here().len();
        if n == 0 && !self.only_marked {
            self.marks_rect = Rect::NOTHING;
            return;
        }
        let mut acts = Vec::new();
        let on = self.only_marked;
        let en = !self.busy && n > 0;
        let icons = self.has_icons;
        let r = egui::Area::new(Id::new("marks_bar"))
            .fixed_pos(self.area.min + vec2(14.0, 58.0))
            .order(Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(a);
                pill(pal).inner_margin(Margin { left: 12.0, right: 6.0, top: 2.0, bottom: 2.0 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let (star, _) = ui.allocate_exact_size(vec2(18.0, 36.0), Sense::hover());
                        paint_icon(ui.painter(), icons, star.center(), Icon::StarFill, 15.0, pal.accent);
                        ui.label(RichText::new(n.to_string()).size(15.0).color(pal.accent)).on_hover_text(t!("Отмечено снимков", "Marked images"));
                        ui.add_space(4.0);
                        for (icon, tip, en, on, act) in [
                            (Icon::Filter, t!("Показать только отмеченные  (Shift+M)", "Show marked only  (Shift+M)"), true, on, Action::OnlyMarked),
                            (Icon::CopyTo, t!("Скопировать отмеченные в папку…", "Copy marked to a folder…"), en, false, Action::MarksCopy),
                            (Icon::MoveTo, t!("Переместить отмеченные в папку…", "Move marked to a folder…"), en, false, Action::MarksMove),
                            (Icon::Delete, t!("Удалить отмеченные в корзину", "Move marked to the trash"), en, false, Action::MarksDelete),
                            (Icon::StarOff, t!("Снять все отметки", "Clear all marks"), n > 0, false, Action::MarksClear),
                        ] {
                            if icon_button_on(ui, icons, icon, tip, en, on, pal).clicked() {
                                acts.push(act);
                            }
                        }
                    });
                });
            });
        self.marks_rect = r.response.rect;
        self.actions.extend(acts);
    }

    /// Клавиши отбора; вызывается из `handle_input`.
    pub fn pick_keys(i: &egui::InputState, acts: &mut Vec<Action>) {
        let shift = i.modifiers.shift;
        for (key, plain, shifted) in [
            (Key::M, Action::Mark, Action::OnlyMarked),
            (Key::F6, Action::MoveTo, Action::MoveToOther),
            (Key::F7, Action::CopyTo, Action::CopyToOther),
        ] {
            if i.key_pressed(key) {
                acts.push(if shift { shifted } else { plain });
            }
        }
        if i.key_pressed(Key::F2) {
            acts.push(Action::Rename);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(check_name("отпуск 2026").is_ok());
        assert!(check_name("  ").is_err());
        assert!(check_name("a/b").is_err());
        #[cfg(windows)]
        {
            assert!(check_name("a?b").is_err());
            assert!(check_name("nul").is_err());
            assert!(check_name("com1.x").is_err());
            assert!(check_name("com10").is_ok());
        }
    }

    #[test]
    fn move_never_overwrites() {
        let d = std::env::temp_dir().join(format!("rilux-test-{}-move", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let (a, b, c) = (d.join("a"), d.join("b"), d.join("c"));
        std::fs::write(&a, "A").unwrap();
        std::fs::write(&b, "B").unwrap();
        assert!(move_file(&a, &b).is_err());
        assert!(copy_file(&a, &b).is_err());
        assert_eq!(std::fs::read(&b).unwrap(), b"B");
        assert!(a.exists());
        move_file(&a, &c).unwrap();
        assert!(!a.exists());
        assert_eq!(std::fs::read(&c).unwrap(), b"A");
        let _ = std::fs::remove_dir_all(d);
    }
}
