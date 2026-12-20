#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
out="${1:-$root/target/Vesper.driver}"
targets=(aarch64-apple-darwin x86_64-apple-darwin)
version="$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n1)"

if [[ "$(uname -s)" != "Darwin" ]]; then
	echo "package-macos-driver: must run on macOS" >&2
	exit 1
fi

libs=()
for target in "${targets[@]}"; do
	rustup target add "$target" >/dev/null
	cargo build --manifest-path "$root/Cargo.toml" --release -p driver-macos --target "$target"
	libs+=("$root/target/$target/release/libvesper_driver.dylib")
done

rm -rf "$out"
mkdir -p "$out/Contents/MacOS"
lipo -create "${libs[@]}" -output "$out/Contents/MacOS/Vesper"
sed "s/@VERSION@/$version/g" "$root/crates/driver-macos/bundle/Info.plist" > "$out/Contents/Info.plist"
plutil -lint "$out/Contents/Info.plist" >/dev/null
codesign --force --sign "${VESPER_SIGNING_IDENTITY:--}" "$out"

echo "built $out"
echo "install: sudo cp -R \"$out\" /Library/Audio/Plug-Ins/HAL/ && sudo killall coreaudiod"
