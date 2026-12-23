#!/bin/sh
# Đóng gói thành "Markdown Viewer.app" trong thư mục target/.
# Cách dùng: scripts/bundle.sh [release|debug|universal]
# `universal` là bản release chạy được trên cả Apple Silicon và Intel.
set -eu

profile="${1:-release}"
cd "$(dirname "$0")/.."
PATH="$HOME/.cargo/bin:$PATH"
# Khớp với LSMinimumSystemVersion bên dưới.
export MACOSX_DEPLOYMENT_TARGET=12.0

case "$profile" in
    release) cargo build --locked --release; binary="target/release/md-viewer" ;;
    debug) cargo build --locked; binary="target/debug/md-viewer" ;;
    universal)
        arm=aarch64-apple-darwin
        intel=x86_64-apple-darwin
        rustup target add "$arm" "$intel"
        cargo build --locked --release --target "$arm" --target "$intel"
        binary="target/md-viewer-universal"
        lipo -create -output "$binary" \
            "target/$arm/release/md-viewer" "target/$intel/release/md-viewer"
        ;;
    *) echo "Cách dùng: $0 [release|debug|universal]" >&2; exit 1 ;;
esac
version="$(scripts/version.sh)"

app="target/Markdown Viewer.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$binary" "$app/Contents/MacOS/md-viewer"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Markdown Viewer</string>
    <key>CFBundleDisplayName</key><string>Markdown Viewer</string>
    <key>CFBundleIdentifier</key><string>local.md-viewer</string>
    <key>CFBundleExecutable</key><string>md-viewer</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$version</string>
    <key>CFBundleVersion</key><string>$version</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key><string>Markdown</string>
            <key>CFBundleTypeRole</key><string>Viewer</string>
            <key>LSHandlerRank</key><string>Alternate</string>
            <key>LSItemContentTypes</key>
            <array><string>net.daringfireball.markdown</string></array>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>md</string>
                <string>markdown</string>
                <string>mdown</string>
                <string>mkd</string>
                <string>mdx</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
PLIST

# Ký tạm (ad-hoc) để macOS chấp nhận cả gói.
codesign --force --sign - "$app"
echo "Đã tạo: $(pwd)/$app"
