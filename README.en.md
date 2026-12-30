<p align="center">
  <img src="docs/banner-en.png" alt="Rilux — fast, lightweight image viewer" width="100%">
</p>

<p align="center">
  <a href="https://github.com/vladimirdeynichenko/rilux/releases/latest"><img src="https://img.shields.io/github/v/release/vladimirdeynichenko/rilux?color=6c63ff" alt="Release"></a>
  <a href="https://github.com/vladimirdeynichenko/rilux/actions/workflows/ci.yml"><img src="https://github.com/vladimirdeynichenko/rilux/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-555?logo=rust&logoColor=white" alt="Windows · macOS · Linux">
  <a href="LICENSE"><img src="https://img.shields.io/github/license/vladimirdeynichenko/rilux?color=2ea44f" alt="MIT license"></a>
</p>

<p align="center">
  <a href="README.md">Русский</a> · <b>English</b>
</p>

**Rilux** is a fast, no-frills image viewer. Images open instantly, and the panels hide
themselves so nothing distracts from the picture. It is written in Rust and ships as a single
~13 MB file — no browser engine, no background services.

Smooth zoom, EXIF and histogram, side-by-side comparison and picking, cropping and saving to
other formats, slideshow and multi-photo printing — the same on Windows, macOS and Linux.

<p align="center">
  <a href="https://github.com/vladimirdeynichenko/rilux/releases/latest"><b>⬇ Download Rilux</b></a>
</p>

<p align="center">
  <img src="docs/screenshots/en/main.webp" alt="Rilux: image with thumbnail strip and toolbar" width="100%">
</p>

## Features

### Viewing
- **Instant browsing.** Neighbouring files are preloaded; transitions are smooth.
- **Smooth zoom to cursor** with the wheel, a trackpad pinch or a double click.
- **Thumbnail strip** for the whole folder with smooth scrolling.
- **Compare two images** side by side with shared zoom and pan.
- **Slideshow** with cross-fade and a 2–15 second interval.
- **Pixel mode** with a grid for icons and pixel art; **checkerboard** behind transparency.
- **Dark and light themes** (follows the system by default) and **window opacity** from 20 to 100%.

### Info and editing
- **Info panel:** dimensions, file, EXIF (camera, lens, shutter, aperture, ISO, date),
  GPS with a map link, and RGB/luminance histogram.
- **Rotate and flip** and save to file. JPEG is not re-encoded (only the EXIF orientation
  changes); PNG, BMP, TIFF, TGA and QOI are rewritten losslessly.
- **Crop** with the mouse: free, original ratio, 1:1, 4:3, 3:2, 16:9 — into the same file
  (with undo) or a copy.
- **Save As:** JPEG, PNG and WebP (lossy or lossless) with size and quality. Files are
  optimised, and the size and difference from the original are shown in advance. The colour profile is kept, shooting data is optional.
- **Delete to Trash with undo:** the file can be restored for 8 seconds.
- **Copy the image itself** to the clipboard.
- **Sort** by name, date or size; **auto-refresh** when files in the folder change.
- **Updates from the app:** Rilux tells you about a new version and installs it when you click Update.
  Check by hand or turn the daily check off in the “…” menu.
- **English and Russian interface:** follows the system language, or pick one in the “…” menu.

### Picking
- **Mark** images with M and show only the marked ones; marks persist between launches.
- **Copy, move or delete** all marked images at once.
- **Move or copy to a folder with one key**, **rename** with F2. Moves and renames can be
  undone with Ctrl+Z.

### Printing
- Sheet preview: fit, fill, 10×15, 13×18, A5, A4.
- Up to 9 images per sheet, the whole folder, auto-rotate, fill the sheet with copies.

### Formats
PNG and APNG, JPEG, GIF and WebP (animated), BMP, TIFF, ICO, TGA, HDR, OpenEXR, PNM, DDS, QOI,
Farbfeld, SVG and SVGZ. HEIC/HEIF, AVIF, JPEG XL and camera RAW through system codecs:
WIC on Windows, ImageIO on macOS.

## Screenshots

| | |
|:---:|:---:|
| <img src="docs/screenshots/en/crop.webp" alt="Cropping with a 16:9 ratio"> | <img src="docs/screenshots/en/export.webp" alt="Save As dialog"> |
| **Crop** with a choice of ratios | **Save As:** format, dimensions and file size |
| <img src="docs/screenshots/en/picks.webp" alt="Marked images and the picking panel"> | <img src="docs/screenshots/en/menu.webp" alt="Settings menu"> |
| **Picking:** marks and batch actions | **“…” menu:** window opacity, slideshow, sorting |
| <img src="docs/screenshots/en/info.webp" alt="Info panel with EXIF and histogram"> | <img src="docs/screenshots/en/compare.webp" alt="Comparing two images"> |
| **Info:** EXIF, GPS and histogram | **Compare** two images with shared zoom |
| <img src="docs/screenshots/en/print.webp" alt="Print preview, 4 images per sheet"> | <img src="docs/screenshots/en/light.webp" alt="Light theme"> |
| **Print:** several images per sheet | **Light theme** |
| <img src="docs/screenshots/en/pixel.webp" alt="Pixel mode with grid"> | <img src="docs/screenshots/en/transparent.webp" alt="Checkerboard behind a transparent PNG"> |
| **Pixel mode** with grid | **Checkerboard** behind transparency |

<sub>Demo images are generated procedurally by <code>scripts/docs/demo_images.py</code>.</sub>

## Installation

Builds are on the [Releases](https://github.com/vladimirdeynichenko/rilux/releases/latest) page.

| System | File |
|---|---|
| Windows 10 and 11 (x64) | `Rilux-<version>-windows.zip` |
| macOS 11+ (Apple Silicon and Intel) | `Rilux-<version>-macos.dmg` |
| Linux x86-64 (X11 and Wayland) | `Rilux-<version>-linux-x86_64.tar.gz` |

<details>
<summary><b>Windows</b></summary>

1. Unzip and run `install.cmd`. No administrator rights needed: Rilux installs to
   `%LOCALAPPDATA%\Programs\Rilux`.
2. Settings → Apps → Default apps → Rilux opens. Click “Set default”.

If “Windows protected your PC” appears, click “More info” → “Run anyway”: the build is not
code-signed. Uninstall from Settings → Apps → Installed apps or with `uninstall.cmd`.
</details>

<details>
<summary><b>macOS</b></summary>

1. Open the `.dmg` and drag Rilux to Applications.
2. The build is not notarized, so macOS blocks the first launch. Open System Settings →
   Privacy & Security and click “Open Anyway”, or run:
   ```sh
   xattr -dr com.apple.quarantine /Applications/Rilux.app
   ```
3. To open images in Rilux by double-click: select a file in Finder → ⌘I → “Open with” →
   Rilux → “Change All”.
</details>

<details>
<summary><b>Linux</b></summary>

```sh
tar xzf Rilux-*-linux-x86_64.tar.gz
cd Rilux-*-linux-x86_64
./install.sh
```

No root needed: Rilux installs to `~/.local`, appears in the application menu, and the script
offers to make it the default image viewer (when launched by double-click, without a terminal,
it does so right away). Uninstall with `~/.local/share/rilux-uninstall.sh`.
File dialogs use xdg-desktop-portal (available in GNOME, KDE and most desktops). HEIC and RAW
are not supported on Linux yet; window opacity works only in an X11 session.
</details>

## Controls

On macOS use ⌘ instead of Ctrl.

| Action | Keys and mouse |
|---|---|
| Next / previous image | → ←, PgDn / PgUp, Space / Backspace, click a thumbnail |
| First / last | Home / End |
| Zoom | mouse wheel, + / −, trackpad pinch |
| Fit / 100% | 0 / 1, double click |
| Pan | drag; on macOS two fingers on the trackpad |
| Rotate / flip | R / Shift+R, H / V |
| Save rotation to file | Ctrl+S |
| Copy image / path | Ctrl+C / Ctrl+Shift+C |
| Crop | X; Enter saves a copy, Ctrl+S writes to the same file |
| Save As | Ctrl+Shift+S |
| Mark / show marked only | M / Shift+M |
| Move / copy to folder | F6 / F7 (with Shift — choose another folder) |
| Rename | F2 |
| Move to Trash / undo | Delete (⌘⌫ on macOS) / Ctrl+Z |
| Thumbnail strip / info | S / I |
| Compare | C (← → change the right image) |
| Slideshow / pause | F5 / Space |
| Checkerboard / pixel mode | B / P |
| Print / open | Ctrl+P / Ctrl+O |
| Theme | T |
| Full screen | F, F11 (also ⌃⌘F on macOS) |
| Leave current mode | Esc |

Right-click an image for the context menu; the “…” button opens settings.

## FAQ

<details>
<summary>Where are settings stored?</summary>

Windows — `%APPDATA%\Rilux`, macOS — `~/Library/Application Support/Rilux`,
Linux — `~/.config/Rilux`.
</details>

<details>
<summary>Does Rilux send anything over the network?</summary>

No. Once a day Rilux asks GitHub for the latest version number, and it downloads a new version from there only when
you click the button. Your images, their names and any data about you are never sent. You can turn the check off in the “…” menu.
</details>

<details>
<summary>How do I open every file in its own window?</summary>

Untick “Open files in one window” in the “…” menu (Windows and Linux). On macOS the system
always opens files in the running app.
</details>

<details>
<summary>Why does printing on macOS open Preview?</summary>

Rilux lays out the sheets as a PDF and opens it in Preview, where the standard macOS print
dialog (⌘P) offers every printer and paper setting.
</details>

## Building from source

You need [Rust](https://rustup.rs) (stable).

```sh
git clone https://github.com/vladimirdeynichenko/rilux.git
cd rilux
cargo run --release -- path/to/image.jpg
```

| System | Package | Command |
|---|---|---|
| Windows | `dist\Rilux-<version>-windows.zip` | `scripts\windows\package.ps1` |
| macOS | `dist/Rilux-<version>-macos.dmg` | `scripts/macos/bundle.sh` |
| Linux | `dist/Rilux-<version>-linux-<arch>.tar.gz` | `scripts/linux/package.sh` |

Code structure, tests and releases are described in [CONTRIBUTING.md](CONTRIBUTING.md).

## Contributing

Bug reports and ideas go to [Issues](https://github.com/vladimirdeynichenko/rilux/issues),
changes via pull requests. Please read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## License

[MIT](LICENSE) © 2026 Vladimir Deynichenko
