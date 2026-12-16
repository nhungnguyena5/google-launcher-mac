#!/bin/bash
# Build universal (Intel + Apple Silicon) và đóng gói "Google Launcher.app"
set -e
rustup target add aarch64-apple-darwin x86_64-apple-darwin
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
APP="Google Launcher.app"; rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS"
lipo -create -output "$APP/Contents/MacOS/gsuite-launcher" \
  target/aarch64-apple-darwin/release/gsuite-launcher \
  target/x86_64-apple-darwin/release/gsuite-launcher
cat > "$APP/Contents/Info.plist" <<PL
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Google Launcher</string>
<key>CFBundleIdentifier</key><string>local.gsuite-launcher</string>
<key>CFBundleExecutable</key><string>gsuite-launcher</string>
<key>CFBundleVersion</key><string>0.1.0</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PL
codesign --force --sign - "$APP"   # ad-hoc sign để Gatekeeper dễ chấp nhận
ls -lh "$APP/Contents/MacOS/gsuite-launcher"
echo "Xong: $APP"
