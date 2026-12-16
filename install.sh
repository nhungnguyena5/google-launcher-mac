#!/bin/bash
# Cài / cập nhật Google Launcher — tải bằng curl nên macOS KHÔNG hỏi "Open Anyway".
set -e
REPO="nhungnguyena5/google-launcher-mac"
DIR="/Applications"
if ! touch "$DIR/.glauncher_test" 2>/dev/null; then DIR="$HOME/Applications"; mkdir -p "$DIR"; else rm -f "$DIR/.glauncher_test"; fi
APP="$DIR/Google Launcher.app"
TMP="$(mktemp -d)"
trap 'hdiutil detach -quiet -force "$TMP/mnt" 2>/dev/null; rm -rf "$TMP"' EXIT

echo "→ Tìm bản mới nhất..."
URL="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest" | grep -o '"browser_download_url": *"[^"]*\.dmg"' | head -1 | sed 's/.*"\(https[^"]*\)"/\1/')"
[ -n "$URL" ] || { echo "Không tìm thấy bản phát hành."; exit 1; }

echo "→ Đang tải..."
curl -fL --progress-bar "$URL" -o "$TMP/app.dmg"
mkdir -p "$TMP/mnt"
hdiutil attach -nobrowse -quiet -readonly -mountpoint "$TMP/mnt" "$TMP/app.dmg"

pkill -x gsuite-launcher 2>/dev/null || true
sleep 1
rm -rf "$APP"
ditto "$TMP/mnt/Google Launcher.app" "$APP"
xattr -cr "$APP" 2>/dev/null || true

echo "✓ Đã cài vào $APP"
open "$APP"
echo "Icon 3x3 chấm màu đã xuất hiện trên menu bar. Phím tắt: Option + G"
