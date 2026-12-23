#!/bin/sh
# Đóng gói thành "Markdown Viewer.app" trong thư mục target/.
# Cách dùng: scripts/bundle.sh [release|debug]
set -eu

profile="${1:-release}"
case "$profile" in
    release) flags="--release" ;;
    debug) flags="" ;;
    *) echo "Cách dùng: $0 [release|debug]" >&2; exit 1 ;;
esac

cd "$(dirname "$0")/.."
PATH="$HOME/.cargo/bin:$PATH"

# shellcheck disable=SC2086
cargo build $flags

app="target/Markdown Viewer.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "target/$profile/md-viewer" "$app/Contents/MacOS/md-viewer"

cat > "$app/Contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>Markdown Viewer</string>
    <key>CFBundleDisplayName</key><string>Markdown Viewer</string>
    <key>CFBundleIdentifier</key><string>local.md-viewer</string>
    <key>CFBundleExecutable</key><string>md-viewer</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>0.1.0</string>
    <key>CFBundleVersion</key><string>1</string>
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
