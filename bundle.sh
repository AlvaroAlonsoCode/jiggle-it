#!/bin/sh
# Builds "target/release/Jiggle It!.app" so macOS can grant it Accessibility on its own.
set -e
cd "$(dirname "$0")"
command -v cargo >/dev/null || PATH="$(brew --prefix rustup)/bin:$PATH"
cargo build --release
APP="target/release/Jiggle It!.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
cp target/release/jiggle-it "$APP/Contents/MacOS/jiggle-it"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Jiggle It!</string>
  <key>CFBundleIdentifier</key><string>local.jiggle</string>
  <key>CFBundleExecutable</key><string>jiggle-it</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>0.1.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
# macOS ties the Accessibility permission to the signature. With a fixed certificate it survives
# rebuilds; ad-hoc signing works too, but has to be allowed again every time.
IDENTITY="Jiggle Local Signing"
security find-identity -p codesigning | grep -qF "\"$IDENTITY\"" || IDENTITY=-
codesign --force --sign "$IDENTITY" "$APP"
echo "Built $APP"

# --install copies it to /Applications so it shows up in Launchpad and Spotlight.
if [ "$1" = "--install" ]; then
  pkill -x jiggle-it || true
  rm -rf "/Applications/Jiggle It!.app"
  cp -R "$APP" /Applications/
  echo "Installed /Applications/Jiggle It!.app"
fi
