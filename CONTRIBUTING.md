# Участие в разработке

Спасибо, что хотите помочь Rilux! Ошибки и идеи — в [Issues](https://github.com/vladimirdeynichenko/rilux/issues),
изменения — через pull request. Писать можно по-русски или по-английски.

## Подготовка

Нужен [Rust](https://rustup.rs) stable.

- **Windows:** подойдёт и MSVC, и GNU-тулчейн.
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Linux (Debian/Ubuntu):**
  ```sh
  sudo apt install libxkbcommon-dev libwayland-dev libxcb1-dev libgl1-mesa-dev
  ```

```sh
cargo run --release -- path/to/image.jpg   # запуск
cargo test --release                       # тесты
```

Перед pull request проверьте, что сборка проходит без предупреждений — так же, как в CI:

```sh
RUSTFLAGS="-D warnings" cargo build --release
```

## Структура

| Файл | Что внутри |
|---|---|
| `src/main.rs` | Состояние программы, действия, клавиши, настройки, один экземпляр |
| `src/view.rs` | Холст: зум, сдвиг, анимации, сравнение |
| `src/ui.rs` | Панель инструментов, лента миниатюр, меню «…», сведения |
| `src/theme.rs` | Цвета, шрифты, значки, подписи клавиш для macOS |
| `src/loader.rs`, `src/pool.rs` | Фоновая загрузка и декодирование, кэш |
| `src/meta.rs` | EXIF, GPS, гистограмма |
| `src/edit.rs` | Поворот и отражение с сохранением в файл |
| `src/crop.rs` | Обрезка: рамка, пропорции, панель |
| `src/export.rs`, `src/exportui.rs` | Кодирование в JPEG, PNG и WebP, окно «Сохранить как» |
| `src/picks.rs` | Отметки, перемещение и копирование в папку, переименование, отмена |
| `src/layout.rs`, `src/printui.rs` | Раскладка листа и окно печати |
| `src/print.rs`, `src/pdf.rs` | Печать в Windows / PDF для macOS и Linux |
| `src/wic.rs`, `src/sysutil.rs` | Windows: кодеки WIC, Корзина, Проводник, один экземпляр |
| `src/macos.rs` | macOS: открытие файлов из Finder, прозрачность, sips |
| `src/linux.rs` | Linux: один экземпляр через сокет, прозрачность X11, файловый менеджер |
| `src/capture.rs` | Служебный режим для скриншотов документации |
| `scripts/` | Установка и упаковка для каждой ОС, генерация скриншотов |

## Скриншоты

Скриншоты README снимаются автоматически (сейчас — в Windows): программа запускается
с отдельной папкой настроек на сгенерированных демо-изображениях и сама сохраняет кадр окна.

```powershell
cargo build --release
scripts\docs\screenshots.ps1              # все сцены
scripts\docs\screenshots.ps1 -Only print  # только одна
```

Нужен Python с `numpy` и `Pillow`.

## Выпуск версии

1. Обновите `version` в `Cargo.toml` и раздел в `CHANGELOG.md`.
2. Создайте и отправьте тег:
   ```sh
   git tag v0.3.0
   git push origin v0.3.0
   ```
3. GitHub Actions соберёт пакеты для трёх систем и создаст черновик выпуска.
   Проверьте его и опубликуйте.

## Стиль

- `cargo fmt` перед коммитом.
- Тексты интерфейса — на русском; клавиши в подсказках оформляйте через `theme::keys()`,
  чтобы в macOS они показывались как ⌘ и ⇧.
- Платформенный код держите в `sysutil.rs` / `macos.rs` / `linux.rs` за `#[cfg(...)]`.
