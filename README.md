<p align="center">
  <img src="docs/banner-ru.png" alt="Rilux — быстрый и лёгкий просмотрщик изображений" width="100%">
</p>

<p align="center">
  <a href="https://github.com/vladimirdeynichenko/rilux/releases/latest"><img src="https://img.shields.io/github/v/release/vladimirdeynichenko/rilux?label=%D0%B2%D0%B5%D1%80%D1%81%D0%B8%D1%8F&color=6c63ff" alt="Версия"></a>
  <a href="https://github.com/vladimirdeynichenko/rilux/actions/workflows/ci.yml"><img src="https://github.com/vladimirdeynichenko/rilux/actions/workflows/ci.yml/badge.svg" alt="Сборка"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-555?logo=rust&logoColor=white" alt="Windows · macOS · Linux">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/vladimirdeynichenko/rilux?color=2ea44f" alt="Лицензия MIT"></a>
</p>

<p align="center">
  <b>Русский</b> · <a href="README.en.md">English</a>
</p>

**Rilux** — быстрый просмотрщик изображений без лишнего. Снимок открывается сразу,
а панели сами прячутся, чтобы ничто не отвлекало от картинки. Программа написана на Rust,
это один файл размером около 13 МБ — без браузерного движка и фоновых служб.

Плавный зум, EXIF и гистограмма, сравнение и отбор снимков, обрезка и сохранение в другом
формате, слайд-шоу и печать нескольких фото на листе — одинаково на Windows, macOS и Linux.

<p align="center">
  <a href="https://github.com/vladimirdeynichenko/rilux/releases/latest"><b>⬇ Скачать Rilux</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/main.webp" alt="Rilux: снимок с лентой миниатюр и панелью инструментов" width="100%">
</p>

## Возможности

### Просмотр
- **Мгновенное листание.** Соседние файлы папки загружаются заранее, переход плавный.
- **Плавный зум к курсору** колесом, щипком на тачпаде или двойным щелчком.
- **Лента миниатюр** всей папки с плавной прокруткой.
- **Сравнение двух снимков** рядом с общим зумом и сдвигом.
- **Слайд-шоу** с растворением и выбором интервала от 2 до 15 секунд.
- **Пиксельный режим** с сеткой — для иконок и пиксель-арта; **шахматный фон** под прозрачностью.
- **Тёмная и светлая темы** (по умолчанию — как в системе) и **прозрачность окна** от 20 до 100%.

### Сведения и правка
- **Панель сведений:** размеры, файл, EXIF (камера, объектив, выдержка, диафрагма, ISO, дата),
  GPS со ссылкой на карту и гистограмма RGB и яркости.
- **Поворот и отражение** с сохранением в файл. JPEG — без перекодирования (меняется только
  EXIF-ориентация), PNG, BMP, TIFF, TGA и QOI — перезаписью без потерь.
- **Обрезка** мышью: свободная, в пропорциях снимка, 1:1, 4:3, 3:2, 16:9 — в этот же файл
  (с отменой) или в копию.
- **«Сохранить как»:** JPEG, PNG и WebP (со сжатием или без потерь), размер и качество. Файлы сжимаются
  оптимально, а вес и разница с исходным видны заранее. Цветовой профиль сохраняется, данные съёмки — по желанию.
- **Удаление в Корзину с отменой:** 8 секунд файл можно вернуть.
- **Копирование самого изображения** в буфер обмена.
- **Сортировка** по имени, дате или размеру; **автообновление**, если файлы в папке изменились.

### Отбор снимков
- **Отметки** клавишей M и показ только отмеченных; отметки сохраняются между запусками.
- Отмеченные можно разом **скопировать, переместить или удалить**.
- **Перемещение и копирование в папку одной клавишей**, **переименование** по F2.
  Перемещение и переименование отменяются по Ctrl+Z.

### Печать
- Предпросмотр листа: вписать, заполнить, 10×15, 13×18, A5, A4.
- До 9 снимков на листе, все снимки папки, автоповорот, заполнение листа копиями.

### Форматы
PNG и APNG, JPEG, GIF и WebP (с анимацией), BMP, TIFF, ICO, TGA, HDR, OpenEXR, PNM, DDS, QOI,
Farbfeld, SVG и SVGZ. HEIC/HEIF, AVIF, JPEG XL и RAW камер — через системные кодеки:
WIC в Windows, ImageIO в macOS.

## Скриншоты

| | |
|:---:|:---:|
| <img src="docs/screenshots/crop.webp" alt="Обрезка с пропорциями 16:9"> | <img src="docs/screenshots/export.webp" alt="Окно «Сохранить как»"> |
| **Обрезка** с выбором пропорций | **«Сохранить как»:** формат, размер и вес файла |
| <img src="docs/screenshots/picks.webp" alt="Отмеченные снимки и панель отбора"> | <img src="docs/screenshots/menu.webp" alt="Меню настроек"> |
| **Отбор:** отметки и действия с отмеченными | **Меню «…»:** прозрачность окна, слайд-шоу, сортировка |
| <img src="docs/screenshots/info.webp" alt="Панель сведений с EXIF и гистограммой"> | <img src="docs/screenshots/compare.webp" alt="Сравнение двух снимков"> |
| **Сведения:** EXIF, GPS и гистограмма | **Сравнение** двух снимков с общим зумом |
| <img src="docs/screenshots/print.webp" alt="Предпросмотр печати, 4 снимка на листе"> | <img src="docs/screenshots/light.webp" alt="Светлая тема"> |
| **Печать:** несколько снимков на листе | **Светлая тема** |
| <img src="docs/screenshots/pixel.webp" alt="Пиксельный режим с сеткой"> | <img src="docs/screenshots/transparent.webp" alt="Шахматный фон под прозрачным PNG"> |
| **Пиксельный режим** с сеткой | **Шахматный фон** под прозрачностью |

<sub>Снимки в демонстрации сгенерированы программно скриптом <code>scripts/docs/demo_images.py</code>.</sub>

## Установка

Готовые сборки — на странице [Releases](https://github.com/vladimirdeynichenko/rilux/releases/latest).

| Система | Файл |
|---|---|
| Windows 10 и 11 (x64) | `Rilux-<версия>-windows.zip` |
| macOS 11+ (Apple Silicon и Intel) | `Rilux-<версия>-macos.dmg` |
| Linux x86-64 (X11 и Wayland) | `Rilux-<версия>-linux-x86_64.tar.gz` |

<details>
<summary><b>Windows</b></summary>

1. Распакуйте архив и запустите `install.cmd`. Права администратора не нужны: программа
   ставится в `%LOCALAPPDATA%\Programs\Rilux`.
2. Откроется «Параметры → Приложения по умолчанию → Rilux». Нажмите «Установить по умолчанию».

Если появится «Система Windows защитила ваш компьютер», нажмите «Подробнее» →
«Выполнить в любом случае»: сборка не подписана сертификатом.
Удаление — «Параметры → Приложения → Установленные приложения» или `uninstall.cmd`.
</details>

<details>
<summary><b>macOS</b></summary>

1. Откройте `.dmg` и перетащите Rilux в «Программы».
2. Сборка не нотариозована Apple, поэтому первый запуск macOS заблокирует. Откройте
   «Системные настройки → Конфиденциальность и безопасность» и нажмите «Всё равно открыть».
   Или выполните в Терминале:
   ```sh
   xattr -dr com.apple.quarantine /Applications/Rilux.app
   ```
3. Чтобы снимки открывались в Rilux по двойному щелчку: выберите файл в Finder → ⌘I →
   «Открывать в программе» → Rilux → «Заменить все».
</details>

<details>
<summary><b>Linux</b></summary>

```sh
tar xzf Rilux-*-linux-x86_64.tar.gz
cd Rilux-*-linux-x86_64
./install.sh
```

Права root не нужны: программа ставится в `~/.local`, появляется в меню приложений, а скрипт
предлагает сделать её программой по умолчанию для изображений (при запуске двойным щелчком,
без терминала, — назначает сразу). Удаление —
`~/.local/share/rilux-uninstall.sh`. Выбор файлов работает через xdg-desktop-portal
(есть в GNOME, KDE и большинстве окружений). HEIC и RAW в Linux пока не поддерживаются,
прозрачность окна — только в сеансе X11.
</details>

## Управление

В macOS вместо Ctrl используется ⌘.

| Действие | Клавиши и мышь |
|---|---|
| Следующий / предыдущий снимок | → ←, PgDn / PgUp, Пробел / Backspace, клик по миниатюре |
| Первый / последний | Home / End |
| Зум | колесо мыши, + / −, щипок на тачпаде |
| Вписать / 100% | 0 / 1, двойной щелчок |
| Перемещение | перетаскивание; в macOS — два пальца на тачпаде |
| Поворот / отражение | R / Shift+R, H / V |
| Сохранить поворот в файл | Ctrl+S |
| Копировать изображение / путь | Ctrl+C / Ctrl+Shift+C |
| Обрезать | X; Enter — сохранить копию, Ctrl+S — в этот же файл |
| Сохранить как | Ctrl+Shift+S |
| Отметить / только отмеченные | M / Shift+M |
| Переместить / скопировать в папку | F6 / F7 (с Shift — выбрать другую папку) |
| Переименовать | F2 |
| В Корзину / отменить | Delete (в macOS ⌘⌫) / Ctrl+Z |
| Лента миниатюр / сведения | S / I |
| Сравнение | C (← → меняют правый снимок) |
| Слайд-шоу / пауза | F5 / Пробел |
| Шахматный фон / пиксельный режим | B / P |
| Печать / открыть | Ctrl+P / Ctrl+O |
| Тема | T |
| Полный экран | F, F11 (в macOS также ⌃⌘F) |
| Выйти из режима | Esc |

Правый клик по снимку открывает контекстное меню, кнопка «…» — настройки.

## Вопросы и ответы

<details>
<summary>Где хранятся настройки?</summary>

Windows — `%APPDATA%\Rilux`, macOS — `~/Library/Application Support/Rilux`,
Linux — `~/.config/Rilux`. Программа ничего не отправляет в сеть.
</details>

<details>
<summary>Как открывать каждый файл в отдельном окне?</summary>

Снимите флажок «Открывать файлы в одном окне» в меню «…» (Windows и Linux). В macOS
система всегда открывает файлы в уже запущенной программе.
</details>

<details>
<summary>Почему в macOS печать открывает «Просмотр»?</summary>

Rilux собирает листы в PDF по выбранному макету и открывает его в «Просмотре». Там работает
стандартный диалог печати macOS (⌘P) со всеми принтерами и настройками бумаги.
</details>

## Сборка из исходников

Нужен [Rust](https://rustup.rs) (stable).

```sh
git clone https://github.com/vladimirdeynichenko/rilux.git
cd rilux
cargo run --release -- path/to/image.jpg
```

| Система | Пакет | Команда |
|---|---|---|
| Windows | `dist\Rilux-<версия>-windows.zip` | `scripts\windows\package.ps1` |
| macOS | `dist/Rilux-<версия>-macos.dmg` | `scripts/macos/bundle.sh` |
| Linux | `dist/Rilux-<версия>-linux-<арх>.tar.gz` | `scripts/linux/package.sh` |

Подробнее о структуре кода, тестах и выпуске версий — в [CONTRIBUTING.md](CONTRIBUTING.md).

## Участие

Сообщения об ошибках и идеи — в [Issues](https://github.com/vladimirdeynichenko/rilux/issues),
изменения — через pull request. Перед этим прочитайте [CONTRIBUTING.md](CONTRIBUTING.md).

## Лицензия

[MIT](LICENSE) © 2026 Vladimir Deynichenko
