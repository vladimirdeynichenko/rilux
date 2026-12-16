#!/usr/bin/env bash
# Собирает dist/Rilux-<версия>-linux-<архитектура>.tar.gz
# Запуск из корня репозитория: scripts/linux/package.sh
set -euo pipefail

cd "$(dirname "$0")/../.."
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
ARCH=$(uname -m)

cargo build --release

NAME=Rilux-$VERSION-linux-$ARCH
STAGE=dist/$NAME
rm -rf "$STAGE" && mkdir -p "$STAGE"
install -m 755 target/release/rilux "$STAGE/rilux"
target/release/rilux --write-icon "$STAGE/rilux.png"
install -m 644 scripts/linux/rilux.desktop "$STAGE/"
install -m 755 scripts/linux/install.sh scripts/linux/uninstall.sh "$STAGE/"

cat > "$STAGE/README.txt" <<EOF
Rilux $VERSION — просмотрщик изображений для Linux (X11 и Wayland)

Установка: ./install.sh (права root не нужны, всё ставится в ~/.local).
Скрипт предложит сделать Rilux программой по умолчанию для изображений.
Удаление: ~/.local/share/rilux-uninstall.sh

Можно запускать и без установки: ./rilux [файл или папка]
EOF

tar -C dist -czf "dist/$NAME.tar.gz" "$NAME"
echo "Готово: dist/$NAME.tar.gz"
