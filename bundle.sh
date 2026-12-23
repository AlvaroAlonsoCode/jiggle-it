#!/bin/sh
# Builds "target/release/Jiggle It!.app" so macOS can grant it Accessibility on its own.
set -e
cd "$(dirname "$0")"
command -v cargo >/dev/null || PATH="$(brew --prefix rustup)/bin:$PATH"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
if [ "$1" = "--dmg" ]; then
  # For both Apple silicon and Intel.
  cargo build --release --locked --target aarch64-apple-darwin --target x86_64-apple-darwin
  BINARIES="target/aarch64-apple-darwin/release/jiggle-it target/x86_64-apple-darwin/release/jiggle-it"
else
  cargo build --release
  BINARIES=target/release/jiggle-it
fi
APP="target/release/Jiggle It!.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
lipo -create $BINARIES -output "$APP/Contents/MacOS/jiggle-it"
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
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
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

# --dmg packs it in a disk image, next to a shortcut to Applications to drag it onto.
if [ "$1" = "--dmg" ]; then
  DMG="target/release/Jiggle-It-$VERSION.dmg"
  STAGE=$(mktemp -d)
  cp -R "$APP" "$STAGE/"
  ln -s /Applications "$STAGE/Applications"
  hdiutil create -quiet -ov -format UDZO -volname "Jiggle It!" -srcfolder "$STAGE" "$DMG"
  rm -rf "$STAGE"
  echo "Built $DMG"
fi
