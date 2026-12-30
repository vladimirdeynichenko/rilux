#!/usr/bin/env sh
# Установка Rilux для текущего пользователя (без root) в ~/.local.
#   ./install.sh               — установить и спросить про программу по умолчанию
#                                (без терминала, например двойным щелчком, — сразу по умолчанию)
#   ./install.sh --default     — установить и сразу открывать изображения в Rilux
#   ./install.sh --no-default  — только установить
set -eu
# Сообщения — на языке системы: русский или английский.
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in ru*) say() { printf '%s\n' "$1"; } ;; *) say() { printf '%s\n' "$2"; } ;; esac

here=$(cd "$(dirname "$0")" && pwd)
bin="$here/rilux"
[ -x "$bin" ] || bin="$here/../../target/release/rilux"
[ -x "$bin" ] || { say "Не найден исполняемый файл rilux рядом со скриптом (или выполните cargo build --release)" "The rilux program is missing next to this script (or run cargo build --release)"; exit 1; }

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
# KDE Plasma читает ярлыки из своего кэша: без пересборки Rilux не виден в «Открыть с помощью».
for k in kbuildsycoca6 kbuildsycoca5; do
    command -v "$k" >/dev/null && { "$k" >/dev/null 2>&1 || true; break; }
done

make_default=${1:-ask}
if [ "$make_default" = ask ]; then
    if [ -t 0 ]; then
        printf '%s ' "$(say 'Открывать изображения в Rilux по умолчанию? [Д/н]' 'Open images in Rilux by default? [Y/n]')"
        read -r answer || answer=
        case "$answer" in n*|N*|н*|Н*) make_default=--no-default ;; *) make_default=--default ;; esac
    else
        # Запуск без терминала (двойной щелчок в файловом менеджере): спросить некого,
        # а установку запускают именно ради этого — назначаем, как при ответе «Да».
        make_default=--default
    fi
fi
if [ "$make_default" = --default ]; then
    mimes=$(sed -n 's/^MimeType=//p' "$apps/rilux.desktop" | tr ';' ' ')
    if command -v xdg-mime >/dev/null; then
        for m in $mimes; do xdg-mime default rilux.desktop "$m" 2>/dev/null || true; done
    elif command -v gio >/dev/null; then
        for m in $mimes; do gio mime "$m" rilux.desktop >/dev/null 2>&1 || true; done
    else
        # Ни xdg-utils, ни gio: пишем ~/.config/mimeapps.list сами.
        list="${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list"
        mkdir -p "$(dirname "$list")"
        [ -f "$list" ] || printf '[Default Applications]\n' > "$list"
        grep -q '^\[Default Applications\]' "$list" || printf '\n[Default Applications]\n' >> "$list"
        for m in $mimes; do
            sed -i "\|^$m=|d" "$list"
            sed -i "/^\[Default Applications\]/a $m=rilux.desktop;" "$list"
        done
    fi
    if command -v xdg-mime >/dev/null && [ "$(xdg-mime query default image/jpeg 2>/dev/null)" != rilux.desktop ]; then
        say "Не удалось назначить Rilux по умолчанию автоматически." "Could not make Rilux the default automatically."
        say "Выберите его вручную: правый щелчок по картинке → «Открыть с помощью» → Rilux → «Всегда»." "Choose it by hand: right-click an image → Open With → Rilux → Always."
    else
        say "Rilux назначен программой по умолчанию для изображений." "Rilux is now the default app for images."
    fi
fi

say "Установлено: $dest_bin" "Installed: $dest_bin"
case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) say "Чтобы запускать rilux из терминала, добавьте ~/.local/bin в PATH." "To run rilux from a terminal, add ~/.local/bin to PATH." ;; esac
say "Удаление: $data/rilux-uninstall.sh" "To uninstall: $data/rilux-uninstall.sh"
