#!/usr/bin/env sh
# Установка Rilux для текущего пользователя (без root) в ~/.local.
#   ./install.sh               — установить и спросить про программу по умолчанию
#   ./install.sh --default     — установить и сразу открывать изображения в Rilux
#   ./install.sh --no-default  — только установить
set -eu

here=$(cd "$(dirname "$0")" && pwd)
bin="$here/rilux"
[ -x "$bin" ] || bin="$here/../../target/release/rilux"
[ -x "$bin" ] || { echo "Не найден исполняемый файл rilux рядом со скриптом (или выполните cargo build --release)"; exit 1; }

data=${XDG_DATA_HOME:-$HOME/.local/share}
dest_bin="$HOME/.local/bin/rilux"
apps="$data/applications"
icons="$data/icons/hicolor/256x256/apps"
mkdir -p "$HOME/.local/bin" "$apps" "$icons"

install -m 755 "$bin" "$dest_bin"
if [ -f "$here/rilux.png" ]; then
    install -m 644 "$here/rilux.png" "$icons/rilux.png"
else
    "$dest_bin" --write-icon "$icons/rilux.png"
fi
sed "s|@EXEC@|$dest_bin|" "$here/rilux.desktop" > "$apps/rilux.desktop"
cp "$here/uninstall.sh" "$data/rilux-uninstall.sh" 2>/dev/null && chmod +x "$data/rilux-uninstall.sh" || true

command -v update-desktop-database >/dev/null && update-desktop-database "$apps" >/dev/null 2>&1 || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$data/icons/hicolor" >/dev/null 2>&1 || true

make_default=${1:-ask}
if [ "$make_default" = ask ]; then
    if [ -t 0 ]; then
        printf 'Открывать изображения в Rilux по умолчанию? [Д/н] '
        read -r answer || answer=
        case "$answer" in n*|N*|н*|Н*) make_default=--no-default ;; *) make_default=--default ;; esac
    else
        make_default=--no-default
    fi
fi
if [ "$make_default" = --default ] && command -v xdg-mime >/dev/null; then
    mimes=$(sed -n 's/^MimeType=//p' "$apps/rilux.desktop" | tr ';' ' ')
    for m in $mimes; do xdg-mime default rilux.desktop "$m"; done
    echo "Rilux назначен программой по умолчанию для изображений."
fi

echo "Установлено: $dest_bin"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) echo "Чтобы запускать rilux из терминала, добавьте ~/.local/bin в PATH." ;; esac
echo "Удаление: $data/rilux-uninstall.sh"
