#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"
name="vesper-$version-universal-apple-darwin"
dist="$root/target/dist"
stage="$dist/$name"
targets=(aarch64-apple-darwin x86_64-apple-darwin)

rm -rf "$stage"
mkdir -p "$stage"
"$root/scripts/package-macos-driver.sh" "$stage/Vesper.driver"

for target in "${targets[@]}"; do
	cargo build --manifest-path "$root/Cargo.toml" --release -p vesper --target "$target"
done
universal() {
	local paths=()
	for target in "${targets[@]}"; do paths+=("$root/target/$target/release/$1"); done
	lipo -create "${paths[@]}" -output "$2"
}
universal vesper "$stage/vesper"
codesign --force --sign "${VESPER_SIGNING_IDENTITY:--}" "$stage/vesper"

app="$stage/Vesper.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
cp "$root/assets/icon/Vesper.icns" "$app/Resources/Vesper.icns"
universal vesper-tray "$app/MacOS/vesper-tray"
cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIdentifier</key><string>dev.vesper.tray</string>
	<key>CFBundleName</key><string>Vesper</string>
	<key>CFBundleExecutable</key><string>vesper-tray</string>
	<key>CFBundleIconFile</key><string>Vesper</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>CFBundleVersion</key><string>$version</string>
	<key>LSMinimumSystemVersion</key><string>11.0</string>
	<key>LSUIElement</key><true/>
	<key>NSMicrophoneUsageDescription</key><string>Vesper sends your microphone to the paired computer.</string>
	<key>NSLocalNetworkUsageDescription</key><string>Vesper finds the other computer on your network and streams audio to it.</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Info.plist"
codesign --force --sign "${VESPER_SIGNING_IDENTITY:--}" "$stage/Vesper.app"
cp "$root/LICENSE" "$root/README.md" "$stage/"

tar -C "$stage" -czf "$dist/$name.tar.gz" vesper Vesper.app Vesper.driver LICENSE README.md
(cd "$dist" && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")
echo "built $dist/$name.tar.gz"
