#!/bin/sh
set -eu

if [ "$#" -ne 1 ] || [ ! -f "$1" ] || [ ! -x "$1" ]; then
    echo "usage: $0 <verified Mapper executable>" >&2
    exit 2
fi

binary=$1
script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
icon="$script_dir/../assets/Mapper.icns"
app=/Applications/Mapper.app
bundle_id=local.mapper.app

if [ -e "$app" ]; then
    current_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Contents/Info.plist")
    if [ "$current_id" != "$bundle_id" ]; then
        echo "Mapper.app has a different bundle identifier: $current_id" >&2
        exit 1
    fi
fi

stage=$(mktemp -d /Applications/.mapper-install.XXXXXX)
trap 'rm -rf "$stage"' EXIT
contents="$stage/Mapper.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp "$icon" "$contents/Resources/Mapper.icns"
cp -c "$binary" "$contents/MacOS/mapper"
cmp "$binary" "$contents/MacOS/mapper"
/usr/bin/codesign --verify "$contents/MacOS/mapper"

if [ -d "$app" ]; then
    cp -p "$app/Contents/Info.plist" "$contents/Info.plist"
else
    cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>mapper</string>
    <key>CFBundleIdentifier</key>
    <string>local.mapper.app</string>
    <key>CFBundleName</key>
    <string>Mapper</string>
    <key>CFBundleDisplayName</key>
    <string>Mapper</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
fi

/usr/bin/plutil -replace CFBundleIconFile -string Mapper.icns "$contents/Info.plist"
/usr/bin/plutil -replace NSDocumentsFolderUsageDescription -string "Mapper opens maps and models you keep in Documents." "$contents/Info.plist"
/usr/bin/plutil -lint "$contents/Info.plist"
if [ -d "$app" ]; then
    mkdir -p "$app/Contents/Resources"
    mv -f "$contents/Resources/Mapper.icns" "$app/Contents/Resources/Mapper.icns"
    mv -f "$contents/Info.plist" "$app/Contents/Info.plist"
    mv -f "$contents/MacOS/mapper" "$app/Contents/MacOS/mapper"
    touch "$app"
else
    mv "$stage/Mapper.app" "$app"
fi

cmp "$binary" "$app/Contents/MacOS/mapper"
cmp "$icon" "$app/Contents/Resources/Mapper.icns"

# macOS ties folder permissions to the app's signature. An ad-hoc signature
# changes on every build; a certificate keeps them across installs.
identity=${MAPPER_SIGN_IDENTITY:-Mapper Local Signing}
if security find-identity -p codesigning | grep -qF "\"$identity\""; then
    /usr/bin/codesign --force --sign "$identity" --identifier "$bundle_id" "$app"
    /usr/bin/codesign --verify --strict "$app"
else
    echo "No signing identity \"$identity\": macOS will ask for folder access again after each install." >&2
fi
"$app/Contents/MacOS/mapper" --help >/dev/null
echo "Installed verified Mapper build to $app"
