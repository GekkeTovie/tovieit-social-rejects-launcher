#!/bin/sh
# Builds and runs the launcher inside a distro container with a virtual X server.
#
#   packaging/linux/container-check.sh ubuntu|debian|arch
#
# Needs Docker. The source folder is mounted at /src, artifacts land in ./out.
# The build folder (target) is a bind mount so it can sit on RAM or disk.
set -eu

distro="${1:?usage: container-check.sh ubuntu|debian|arch}"
here=$(cd "$(dirname "$0")/../.." && pwd)
out="$here/out"
mkdir -p "$out"

case "$distro" in
    ubuntu)
        image="ubuntu:24.04"
        pkgs="build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev xvfb xauth libgl1-mesa-dri mesa-utils libxkbcommon0 curl ca-certificates xdg-utils fonts-dejavu-core"
        install_cmd="apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $pkgs"
        ;;
    debian)
        image="debian:12"
        pkgs="build-essential pkg-config libx11-dev libxi-dev libgl1-mesa-dev libasound2-dev xvfb xauth libgl1-mesa-dri mesa-utils libxkbcommon0 curl ca-certificates xdg-utils fonts-dejavu-core"
        install_cmd="apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends $pkgs"
        ;;
    arch)
        image="archlinux:latest"
        pkgs="base-devel pkgconf libx11 libxi mesa alsa-lib libxkbcommon xorg-server-xvfb xorg-xauth mesa-utils curl xdg-utils ttf-dejavu"
        install_cmd="pacman -Sy --noconfirm --needed $pkgs"
        ;;
    *)
        echo "unknown distro: $distro" >&2
        exit 2
        ;;
esac

target_dir="${TARGET_DIR:-/dev/shm/tsrl-target-$distro}"
mkdir -p "$target_dir" "$out"

docker run --rm \
    -v "$here":/src \
    -v "$out":/src/out \
    -v "$target_dir":/src/target \
    -w /src \
    "$image" \
    sh -c "set -e
$install_cmd >/tmp/install.log 2>&1 || { tail -40 /tmp/install.log; exit 1; }
command -v rustc >/dev/null 2>&1 || { curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal >/tmp/rustup.log 2>&1; }
export PATH=\"\$HOME/.cargo/bin:\$PATH\"
echo \"== rust: \$(rustc --version)\"
echo \"== build\"
cargo build --release 2>&1 | tail -5
echo \"== tests\"
cargo test --release > out/tests-$distro.txt 2>&1 || { grep -E '^test .*FAILED|panicked at|assertion|left:|right:' out/tests-$distro.txt | head -30; }
tail -3 out/tests-$distro.txt
echo \"== linux-check\"
./target/release/tovieit-social-rejects-launcher --linux-check > out/linux-check-$distro.txt 2>&1 || true
cat out/linux-check-$distro.txt
echo \"== window test under Xvfb\"
xvfb-run -a -s '-screen 0 1440x900x24' env LIBGL_ALWAYS_SOFTWARE=1 ./target/release/tovieit-social-rejects-launcher --lang nl --screenshot out/news-nl-$distro.png 2>out/xvfb-$distro.log || true
ls -la out/news-nl-$distro.png 2>/dev/null || echo 'no screenshot'
echo \"== install.sh into a clean home\"
rm -rf /tmp/cleanhome && mkdir -p /tmp/cleanhome/pkg/assets/community
cp target/release/tovieit-social-rejects-launcher /tmp/cleanhome/pkg/
cp assets/news.json /tmp/cleanhome/pkg/assets/
cp assets/community/sidetone-logo.png /tmp/cleanhome/pkg/assets/community/
cp assets/launcher-icon-256.png /tmp/cleanhome/pkg/assets/
cp packaging/linux/install.sh /tmp/cleanhome/pkg/
HOME=/tmp/cleanhome XDG_DATA_HOME=/tmp/cleanhome/.local/share sh /tmp/cleanhome/pkg/install.sh
HOME=/tmp/cleanhome /tmp/cleanhome/.local/bin/tovieit-social-rejects-launcher --linux-check > out/clean-install-$distro.txt 2>&1 || true
head -4 out/clean-install-$distro.txt
find /tmp/cleanhome -name '*.desktop' -o -name 'tovieit-social-rejects-launcher' | sort
"
echo "done: $distro"
