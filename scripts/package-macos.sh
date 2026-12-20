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

bins=()
for target in "${targets[@]}"; do
	cargo build --manifest-path "$root/Cargo.toml" --release -p vesper --target "$target"
	bins+=("$root/target/$target/release/vesper")
done
lipo -create "${bins[@]}" -output "$stage/vesper"
codesign --force --sign "${VESPER_SIGNING_IDENTITY:--}" "$stage/vesper"
cp "$root/LICENSE" "$root/README.md" "$stage/"

tar -C "$stage" -czf "$dist/$name.tar.gz" vesper Vesper.driver LICENSE README.md
(cd "$dist" && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")
echo "built $dist/$name.tar.gz"
