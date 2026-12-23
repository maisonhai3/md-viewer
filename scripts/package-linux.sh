#!/bin/sh
# Đóng gói bản Linux thành .tar.gz và .deb trong thư mục dist/.
# Bản build chỉ chạy trên hệ thống có glibc bằng hoặc mới hơn máy build.
set -eu

cd "$(dirname "$0")/.."
version="$(scripts/version.sh)"
arch="$(uname -m)"
deb_arch="$(dpkg --print-architecture)"

cargo build --locked --release
binary="${CARGO_TARGET_DIR:-target}/release/md-viewer"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p dist

name="md-viewer-$version-linux-$arch"
mkdir "$work/$name"
install -m 755 "$binary" "$work/$name/md-viewer"
install -m 644 packaging/linux/md-viewer.desktop README.md LICENSE "$work/$name/"
tar -C "$work" --owner=0 --group=0 -czf "dist/$name.tar.gz" "$name"

root="$work/deb"
install -D -m 755 "$binary" "$root/usr/bin/md-viewer"
install -D -m 644 packaging/linux/md-viewer.desktop \
    "$root/usr/share/applications/md-viewer.desktop"
install -D -m 644 LICENSE "$root/usr/share/doc/md-viewer/copyright"

# dpkg-shlibdeps suy ra gói cần có từ các thư viện mà file chạy liên kết tới.
mkdir -p "$work/shlibs/debian" "$root/DEBIAN"
printf 'Source: md-viewer\n\nPackage: md-viewer\nArchitecture: any\n' \
    > "$work/shlibs/debian/control"
depends="$(cd "$work/shlibs" && dpkg-shlibdeps -O "$root/usr/bin/md-viewer" |
    sed -n 's/^shlibs:Depends=//p')"
test -n "$depends"

# Vulkan, Wayland và fontconfig được nạp lúc chạy nên phải khai báo thêm bằng tay.
cat > "$root/DEBIAN/control" <<CONTROL
Package: md-viewer
Version: $version
Architecture: $deb_arch
Maintainer: maisonhai3 <maisonhai3@users.noreply.github.com>
Section: text
Priority: optional
Depends: $depends, libvulkan1, libwayland-client0, libfontconfig1, fonts-dejavu-core
Recommends: mesa-vulkan-drivers | vulkan-icd, fonts-dejavu-extra, xdg-desktop-portal
Homepage: https://github.com/maisonhai3/md-viewer
Description: Markdown viewer
 Desktop app for reading Markdown files, built with Rust and GPUI.
CONTROL
dpkg-deb --root-owner-group --build "$root" "dist/md-viewer_${version}_$deb_arch.deb"
