#!/bin/bash
# SPDX-FileCopyrightText: 2026 MaxLens contributors
# SPDX-License-Identifier: GPL-3.0-or-later
# Builds MaxLens.app with its two Finder extensions.
#   ./build.sh          universal release build in ../dist
#   ./build.sh quick    Apple silicon only, faster
set -euo pipefail
cd "$(dirname "$0")"
MODE=${1:-release}; VERSION=1.4.0; MIN=14.0
if [ "$MODE" = quick ]; then ARCHS="arm64"; PROFILE=quick; else ARCHS="arm64 x86_64"; PROFILE=release; fi
OUT=../dist; B=../build/mac-$MODE; APP="$OUT/MaxLens.app"
mkdir -p "$B" "$OUT"
rust() { [ "$1" = arm64 ] && echo aarch64-apple-darwin || echo x86_64-apple-darwin; }
for a in $ARCHS; do (cd ../core && MACOSX_DEPLOYMENT_TARGET=$MIN cargo build --quiet --lib --profile $PROFILE --target $(rust $a)); done

SDK=$(xcrun --show-sdk-path)
compile() { # output, arch, extra flags and sources
  local out=$1 a=$2; shift 2
  xcrun swiftc -swift-version 5 -O -whole-module-optimization -target $a-apple-macos$MIN -sdk "$SDK" -import-objc-header ../core/maxcore.h \
    "$@" Shared/*.swift ../core/target/$(rust $a)/$PROFILE/libmaxcore.a -o "$out" 2> "$out.log" || { grep -E "error" "$out.log" >&2; return 1; }
}
pids=()
for a in $ARCHS; do
  compile "$B/MaxLens-$a" $a -module-name MaxLens -parse-as-library App/*.swift & pids+=($!)
  compile "$B/Preview-$a" $a -module-name MaxLensPreview -parse-as-library -application-extension -Xlinker -e -Xlinker _NSExtensionMain -framework Quartz Preview/*.swift & pids+=($!)
  compile "$B/Thumbnail-$a" $a -module-name MaxLensThumbnail -parse-as-library -application-extension -Xlinker -e -Xlinker _NSExtensionMain -framework QuickLookThumbnailing Thumbnail/*.swift & pids+=($!)
done
for p in "${pids[@]}"; do wait $p; done

[ -f "$B/MaxLens.icns" ] || { swift icon.swift "$B/MaxLens.iconset" && iconutil -c icns "$B/MaxLens.iconset" -o "$B/MaxLens.icns"; }

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
join() { local l=(); for a in $ARCHS; do l+=("$B/$1-$a"); done; lipo -create "${l[@]}" -output "$2"; }
join MaxLens "$APP/Contents/MacOS/MaxLens"
cp "$B/MaxLens.icns" "$APP/Contents/Resources/"
cp ../LICENSE ../THIRD-PARTY.md "$APP/Contents/Resources/" 2>/dev/null || true
common="<key>CFBundleShortVersionString</key><string>$VERSION</string><key>CFBundleVersion</key><string>1</string><key>LSMinimumSystemVersion</key><string>$MIN</string><key>CFBundleInfoDictionaryVersion</key><string>6.0</string><key>CFBundleDevelopmentRegion</key><string>en</string><key>CFBundleSupportedPlatforms</key><array><string>MacOSX</string></array>"
head='<?xml version="1.0" encoding="UTF-8"?><!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd"><plist version="1.0"><dict>'
# Not public.3d-content: macOS would then sometimes pick its own SceneKit extension, which cannot read .max.
UTI=com.autodesk.max-scene
# Finder already shows OBJ, STL and PLY by itself. FBX and GLB are public.3d-content for the system, which
# usually sends them to its SceneKit extension even though that one cannot read them.
QL="<string>$UTI</string><string>com.autodesk.3ds</string><string>com.autodesk.mac.fbx</string><string>org.khronos.glb</string><string>org.3mf.3mf</string>"
EXTRA="<string>com.autodesk.3ds</string><string>com.autodesk.mac.fbx</string><string>org.khronos.glb</string><string>org.khronos.gltf</string><string>public.geometry-definition-format</string><string>public.standard-tesselated-geometry-format</string><string>public.polygon-file-format</string><string>org.3mf.3mf</string>"
cat > "$APP/Contents/Info.plist" <<P
$head$common
<key>CFBundleIdentifier</key><string>es.muzzim.maxlens</string><key>CFBundleName</key><string>MaxLens</string><key>CFBundleExecutable</key><string>MaxLens</string><key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>MaxLens</string><key>NSHighResolutionCapable</key><true/><key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string><key>CFBundleLocalizations</key><array><string>en</string><string>es</string></array>
<key>CFBundleDocumentTypes</key><array><dict><key>CFBundleTypeName</key><string>3ds Max Scene</string><key>CFBundleTypeRole</key><string>Viewer</string><key>LSHandlerRank</key><string>Default</string><key>LSItemContentTypes</key><array><string>$UTI</string></array></dict><dict><key>CFBundleTypeName</key><string>3D Model</string><key>CFBundleTypeRole</key><string>Viewer</string><key>LSHandlerRank</key><string>Alternate</string><key>LSItemContentTypes</key><array>$EXTRA</array></dict></array>
<key>UTImportedTypeDeclarations</key><array><dict><key>UTTypeIdentifier</key><string>$UTI</string><key>UTTypeDescription</key><string>3ds Max Scene</string><key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array><key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>max</string></array></dict></dict><dict><key>UTTypeIdentifier</key><string>com.autodesk.3ds</string><key>UTTypeDescription</key><string>3D Studio Scene</string><key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array><key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>3ds</string></array></dict></dict><dict><key>UTTypeIdentifier</key><string>org.3mf.3mf</string><key>UTTypeDescription</key><string>3MF Model</string><key>UTTypeConformsTo</key><array><string>public.data</string><string>public.content</string></array><key>UTTypeTagSpecification</key><dict><key>public.filename-extension</key><array><string>3mf</string></array><key>public.mime-type</key><array><string>model/3mf</string></array></dict></dict></array>
</dict></plist>
P
extension() { # name, point, class, attributes
  local X="$APP/Contents/PlugIns/$1.appex"
  mkdir -p "$X/Contents/MacOS"
  join "$1" "$X/Contents/MacOS/$1"
  cat > "$X/Contents/Info.plist" <<P
$head$common
<key>CFBundleIdentifier</key><string>es.muzzim.maxlens.$(echo $1 | tr A-Z a-z)</string><key>CFBundleName</key><string>MaxLens $1</string><key>CFBundleDisplayName</key><string>MaxLens</string><key>CFBundleExecutable</key><string>$1</string><key>CFBundlePackageType</key><string>XPC!</string>
<key>NSExtension</key><dict><key>NSExtensionPointIdentifier</key><string>$2</string><key>NSExtensionPrincipalClass</key><string>$3</string><key>NSExtensionAttributes</key><dict><key>QLSupportedContentTypes</key><array>$QL</array>$4</dict></dict>
</dict></plist>
P
  codesign --force --sign "${SIGN:--}" --options runtime --entitlements extension.entitlements "$X" 2>/dev/null
}
extension Preview com.apple.quicklook.preview MaxLensPreview.PreviewController "<key>QLSupportsSearchableItems</key><false/>"
extension Thumbnail com.apple.quicklook.thumbnail MaxLensThumbnail.ThumbnailProvider "<key>QLThumbnailMinimumDimension</key><integer>24</integer>"
codesign --force --sign "${SIGN:--}" "$APP" 2>/dev/null
codesign --verify --deep --strict "$APP"
echo "$APP · $(lipo -archs "$APP/Contents/MacOS/MaxLens") · $(du -sh "$APP" | cut -f1)"
