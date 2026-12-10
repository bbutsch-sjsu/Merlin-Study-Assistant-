#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "$(uname -sm)" in
  "Darwin arm64") arch=arm64; target=aarch64-apple-darwin ;;
  "Darwin x86_64") arch=x86_64; target=x86_64-apple-darwin ;;
  *) echo 'Build on Intel or Apple Silicon macOS with Rust and Xcode Command Line Tools.' >&2; exit 1 ;;
esac
export MACOSX_DEPLOYMENT_TARGET=11.0
cargo test --locked --release --target "$target"
cargo build --locked --release --bins --target "$target"
mkdir -p dist
stage=$(mktemp -d "$PWD/dist/mac-stage.XXXXXX")
trap 'rm -rf "$stage"' EXIT
app="$stage/Academic Enhancement Wizard.app"
bin="$app/Contents/MacOS"
assets="$app/Contents/Resources/browser"
mkdir -p "$bin" "$assets"
cp desktop/study-assistant.icns "$app/Contents/Resources/"
cp macos/Info.plist "$app/Contents/"
for exe in study-assistant study-browser-link; do
  cp "target/$target/release/$exe" "$bin/"
  lipo "$bin/$exe" -verify_arch "$arch"
done
folder="$assets/gecko"
mkdir -p "$folder"
cp browser/gecko.json "$folder/manifest.json"
cp browser/{background.js,site-policy.js,content.js,debloat-rules.js,study.css,blocked.html,blocked.js,blocked-wizard.png,LICENSE} desktop/{study-layout.css,study-assistant-logo.png} "$folder/"
if [[ -f browser/study-filters.xpi ]]; then
  cp browser/study-filters.xpi "$assets/"
fi
mkdir -p "$app/Contents/Resources/catalog"
cp catalog/apps/LICENSE-Homebrew.txt "$app/Contents/Resources/catalog/"
cp catalog/web/sources/{hagezi-social.txt,LICENSE-HaGeZi.txt} "$app/Contents/Resources/catalog/"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$bin/study-browser-link"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
python3 macos/check-release.py "$app"
archive="$PWD/dist/Study-Assistant-macOS-$arch.zip"
ditto -c -k --keepParent "$app" "$stage/release.zip"
mv -f "$stage/release.zip" "$archive"
echo "$archive"
