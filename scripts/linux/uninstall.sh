#!/usr/bin/env sh
# Удаление Rilux, установленного install.sh. Настройки (~/.config/Rilux) остаются,
# если не указать --purge.
set -u

data=${XDG_DATA_HOME:-$HOME/.local/share}
pkill -x rilux 2>/dev/null || true
rm -f "$HOME/.local/bin/rilux" "$data/applications/rilux.desktop" \
      "$data/icons/hicolor/256x256/apps/rilux.png" "$data/rilux-uninstall.sh"

# Убираем Rilux из программ по умолчанию.
for f in "${XDG_CONFIG_HOME:-$HOME/.config}/mimeapps.list" "$data/applications/mimeapps.list"; do
    [ -f "$f" ] && sed -i '/rilux\.desktop/d' "$f"
done
command -v update-desktop-database >/dev/null && update-desktop-database "$data/applications" >/dev/null 2>&1 || true

if [ "${1:-}" = --purge ]; then
    rm -rf "${XDG_CONFIG_HOME:-$HOME/.config}/Rilux"
fi
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in ru*) echo "Rilux удалён." ;; *) echo "Rilux has been uninstalled." ;; esac
