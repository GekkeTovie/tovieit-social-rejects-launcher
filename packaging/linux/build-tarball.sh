#!/bin/sh
# Builds the Linux release binary and packs it with its assets.
# Usage: packaging/linux/build-tarball.sh   (from the repository root)
set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
cd "$root"

# VERSION holds the release number and may carry any count of numbers, so it
# comes first; Cargo.toml only holds the first three.
version="${VERSION:-$(tr -d '\r\n' < VERSION 2>/dev/null || true)}"
if [ -z "$version" ]; then
    version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1 | tr -d '\r')
fi
name="tovieit-social-rejects-launcher-${version}-linux-x86_64"

cargo build --release

stage="dist/$name"
rm -rf "$stage"
mkdir -p "$stage/assets/community"

cp target/release/tovieit-social-rejects-launcher "$stage/"
cp assets/news.json "$stage/assets/"
cp assets/community/sidetone-logo.png "$stage/assets/community/"
cp assets/launcher-icon-256.png "$stage/assets/"
cp packaging/linux/install.sh "$stage/"
cp packaging/linux/README.txt "$stage/"
chmod +x "$stage/install.sh"
echo "$version" > "$stage/VERSION"

tar -C dist -czf "dist/$name.tar.gz" "$name"
sha256sum "dist/$name.tar.gz" > "dist/$name.tar.gz.sha256"
echo "built dist/$name.tar.gz"
