#!/usr/bin/env bash
# Собирает Rilux.app (universal: Apple Silicon + Intel) и dist/Rilux-<версия>-macos.dmg.
# Запуск на Mac из корня репозитория: scripts/macos/bundle.sh
# Нужны Xcode Command Line Tools (xcode-select --install) и Rust (rustup).
set -euo pipefail

cd "$(dirname "$0")/../.."
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -1)
BUNDLE_ID=${BUNDLE_ID:-io.github.${GITHUB_REPOSITORY_OWNER:-rilux}.rilux}
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

for t in "${TARGETS[@]}"; do
    rustup target add "$t" >/dev/null
    MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release --target "$t"
done

APP=dist/Rilux.app
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create -output "$APP/Contents/MacOS/Rilux" \
    target/aarch64-apple-darwin/release/rilux target/x86_64-apple-darwin/release/rilux
"$APP/Contents/MacOS/Rilux" --write-icon "$APP/Contents/Resources/AppIcon.icns"

sed -e "s/@VERSION@/$VERSION/g" -e "s/@BUNDLE_ID@/$BUNDLE_ID/g" \
    scripts/macos/Info.plist > "$APP/Contents/Info.plist"
printf 'APPL????' > "$APP/Contents/PkgInfo"

# Подпись «ad hoc»: без неё Apple Silicon не запустит программу вовсе.
# Для распространения без предупреждений нужна подпись Developer ID и нотаризация.
codesign --force --deep --sign - "$APP"

DMG=dist/Rilux-$VERSION-macos.dmg
STAGE=$(mktemp -d)
cp -R "$APP" "$STAGE/"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -volname "Rilux $VERSION" -srcfolder "$STAGE" -ov -format UDZO "$DMG" >/dev/null
rm -rf "$STAGE"
echo "Готово: $APP и $DMG"
