#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

HOST_ARCH="$(uname -m)"
if [[ "$HOST_ARCH" == "arm64" ]]; then
  ARCH="arm64"
else
  ARCH="x86_64"
fi

SIGN_IDENTITY="-"
NOTARIZE_PROFILE=""
VERSION_OVERRIDE="${PANEYE_VERSION:-}"
CREATE_DMG=1
SKIP_BUILD=0

usage() {
  cat << 'EOF'
Usage: scripts/macos/package.sh [OPTIONS]

Build and package PanEye (盘眼) into a signed macOS .app bundle and .dmg installer.

Options:
  --arch <arm64|x86_64|universal>  Target architecture (default: host arch)
  --sign <identity>                Codesign identity (default: "-" ad-hoc)
  --notarize-profile <profile>     Keychain profile for xcrun notarytool (optional)
  --version <ver>                  Override package version (default: derived from git branch)
  --no-dmg                         Only build dist/macos/PanEye.app, skip .dmg creation
  --skip-build                     Reuse already compiled release binary
  -h, --help                       Show this help message

Examples:
  ./scripts/macos/package.sh
  ./scripts/macos/package.sh --arch universal
  ./scripts/macos/package.sh --arch universal --sign "Developer ID Application: Name (TEAMID)" --notarize-profile paneye-notary
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)
      ARCH="${2:?missing value for --arch}"
      shift 2
      ;;
    --sign)
      SIGN_IDENTITY="${2:?missing value for --sign}"
      shift 2
      ;;
    --notarize-profile)
      NOTARIZE_PROFILE="${2:?missing value for --notarize-profile}"
      shift 2
      ;;
    --version)
      VERSION_OVERRIDE="${2:?missing value for --version}"
      shift 2
      ;;
    --no-dmg)
      CREATE_DMG=0
      shift
      ;;
    --skip-build)
      SKIP_BUILD=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Error: unknown option '$1'" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$ARCH" in
  arm64|x86_64|universal) ;;
  *)
    echo "Error: invalid --arch '$ARCH' (expected arm64, x86_64, or universal)" >&2
    exit 1
    ;;
esac

if [[ -n "$NOTARIZE_PROFILE" && "$SIGN_IDENTITY" == "-" ]]; then
  echo "Error: --notarize-profile requires a valid Developer ID --sign identity" >&2
  exit 1
fi

VERSION_LINES=()
while IFS= read -r line; do
  VERSION_LINES+=("$line")
done < <(VERSION_OVERRIDE="$VERSION_OVERRIDE" python3 -c '
import os, pathlib, re, subprocess

SEMVER_RE = re.compile(r"(?:^|/)v?(\d+\.\d+(?:\.\d+)?(?:-[0-9A-Za-z._-]+)?)$")
NUM_RE = re.compile(r"^(\d+)\.(\d+)(?:\.(\d+))?")

def cargo_version():
    text = pathlib.Path("Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r"\[workspace\.package\][\s\S]*?version\s*=\s*\"([^\"]+)\"", text)
    return m.group(1) if m else "0.1.0"

def git_out(args):
    res = subprocess.run(["git", *args], capture_output=True, text=True)
    return res.stdout.strip() if res.returncode == 0 else ""

def extract_semver(raw):
    m = SEMVER_RE.search(raw.strip())
    if not m:
        return None
    ver = m.group(1)
    head, sep, tail = ver.partition("-")
    if head.count(".") == 1:
        head = f"{head}.0"
    return f"{head}{sep}{tail}" if sep else head

def numeric_tuple(raw):
    m = NUM_RE.match(raw.strip())
    if not m:
        return None
    return (int(m.group(1)), int(m.group(2)), int(m.group(3) or 0))

override = os.environ.get("VERSION_OVERRIDE", "").strip()
branch = override or git_out(["symbolic-ref", "--quiet", "--short", "HEAD"])
if not branch:
    branch = git_out(["describe", "--tags", "--exact-match"]) or git_out(["rev-parse", "--short", "HEAD"])

fallback = cargo_version()

if branch:
    semver = extract_semver(branch)
    if semver:
        pkg_version = semver
    else:
        sanitized = re.sub(r"[^0-9A-Za-z._-]+", "-", branch).strip("-")
        pkg_version = sanitized or fallback
else:
    pkg_version = fallback

num = numeric_tuple(pkg_version)
if num is None:
    refs = git_out(["for-each-ref", "--points-at", "HEAD", "--format=%(refname:short)"]).splitlines()
    candidates = []
    for ref in refs:
        cleaned = re.sub(r"^refs/(?:heads|remotes/[^/]+|tags)/", "", ref.strip())
        cleaned = re.sub(r"^origin/", "", cleaned)
        sv = extract_semver(cleaned)
        if sv:
            nt = numeric_tuple(sv)
            if nt:
                candidates.append(nt)
    if candidates:
        num = max(candidates)
    else:
        num = numeric_tuple(fallback) or (0, 1, 0)

bundle_version = f"{num[0]}.{num[1]}.{num[2]}"
print(pkg_version)
print(bundle_version)
')

PKG_VERSION="${VERSION_LINES[0]:-0.1.0}"
BUNDLE_VERSION="${VERSION_LINES[1]:-0.1.0}"
export PANEYE_VERSION="$BUNDLE_VERSION"

ICON_ICNS="$ROOT_DIR/assets/icon/PanEye.icns"
if [[ ! -f "$ICON_ICNS" ]]; then
  echo "==> Generating app icon ($ICON_ICNS)..."
  python3 "$ROOT_DIR/scripts/generate-icon.py"
fi

ensure_rust_target() {
  local target="$1"
  if ! rustup target list --installed | grep -qx "$target"; then
    echo "Error: Rust target '$target' is not installed." >&2
    echo "Install it first with: rustup target add $target" >&2
    exit 1
  fi
}

DIST_DIR="$ROOT_DIR/dist/macos"
APP_BUNDLE="$DIST_DIR/PanEye.app"
APP_EXE="$APP_BUNDLE/Contents/MacOS/PanEye"
PLIST_PATH="$APP_BUNDLE/Contents/Info.plist"
DMG_NAME="PanEye-${PKG_VERSION}-${ARCH}.dmg"
DMG_PATH="$DIST_DIR/$DMG_NAME"

mkdir -p "$DIST_DIR"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  case "$ARCH" in
    arm64)
      ensure_rust_target "aarch64-apple-darwin"
      echo "==> Building release binary for aarch64-apple-darwin..."
      cargo build --release -p paneye-app --target aarch64-apple-darwin
      ;;
    x86_64)
      ensure_rust_target "x86_64-apple-darwin"
      echo "==> Building release binary for x86_64-apple-darwin..."
      cargo build --release -p paneye-app --target x86_64-apple-darwin
      ;;
    universal)
      ensure_rust_target "aarch64-apple-darwin"
      ensure_rust_target "x86_64-apple-darwin"
      echo "==> Building universal release binaries (arm64 + x86_64)..."
      cargo build --release -p paneye-app --target aarch64-apple-darwin
      cargo build --release -p paneye-app --target x86_64-apple-darwin
      ;;
  esac
fi

echo "==> Assembling $APP_BUNDLE ($PKG_VERSION, bundle $BUNDLE_VERSION, $ARCH)..."
rm -rf "$APP_BUNDLE"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"

case "$ARCH" in
  arm64)
    BIN_SRC="$ROOT_DIR/target/aarch64-apple-darwin/release/paneye-app"
    [[ -f "$BIN_SRC" ]] || BIN_SRC="$ROOT_DIR/target/release/paneye-app"
    cp "$BIN_SRC" "$APP_EXE"
    ;;
  x86_64)
    BIN_SRC="$ROOT_DIR/target/x86_64-apple-darwin/release/paneye-app"
    [[ -f "$BIN_SRC" ]] || BIN_SRC="$ROOT_DIR/target/release/paneye-app"
    cp "$BIN_SRC" "$APP_EXE"
    ;;
  universal)
    lipo -create \
      "$ROOT_DIR/target/aarch64-apple-darwin/release/paneye-app" \
      "$ROOT_DIR/target/x86_64-apple-darwin/release/paneye-app" \
      -output "$APP_EXE"
    ;;
esac

chmod +x "$APP_EXE"
cp "$ICON_ICNS" "$APP_BUNDLE/Contents/Resources/PanEye.icns"

cat > "$PLIST_PATH" << EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>PanEye</string>
    <key>CFBundleDisplayName</key>
    <string>盘眼 PanEye</string>
    <key>CFBundleIdentifier</key>
    <string>io.paneye.app</string>
    <key>CFBundleVersion</key>
    <string>${BUNDLE_VERSION}</string>
    <key>CFBundleShortVersionString</key>
    <string>${BUNDLE_VERSION}</string>
    <key>CFBundleExecutable</key>
    <string>PanEye</string>
    <key>CFBundleIconFile</key>
    <string>PanEye</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>LSUIElement</key>
    <true/>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSHumanReadableCopyright</key>
    <string>Copyright © 2026 PanEye Contributors. Apache-2.0 License.</string>
</dict>
</plist>
EOF

plutil -lint "$PLIST_PATH"

echo "==> Signing $APP_BUNDLE with identity '$SIGN_IDENTITY'..."
CODESIGN_ARGS=(--force --deep --sign "$SIGN_IDENTITY")
if [[ "$SIGN_IDENTITY" != "-" ]]; then
  CODESIGN_ARGS+=(--options runtime --timestamp)
fi
codesign "${CODESIGN_ARGS[@]}" "$APP_BUNDLE"
codesign --verify --deep --strict "$APP_BUNDLE"

if [[ "$CREATE_DMG" -eq 1 ]]; then
  echo "==> Creating $DMG_PATH..."
  STAGING_DIR="$(mktemp -d "${TMPDIR:-/tmp}/paneye-dmg.XXXXXX")"
  trap 'rm -rf "$STAGING_DIR"' EXIT

  cp -R "$APP_BUNDLE" "$STAGING_DIR/PanEye.app"
  ln -s /Applications "$STAGING_DIR/Applications"

  rm -f "$DMG_PATH"
  hdiutil create \
    -volname "PanEye" \
    -srcfolder "$STAGING_DIR" \
    -ov -format UDZO \
    "$DMG_PATH" >/dev/null

  hdiutil verify "$DMG_PATH" >/dev/null

  if [[ -n "$NOTARIZE_PROFILE" ]]; then
    echo "==> Submitting $DMG_PATH for notarization..."
    xcrun notarytool submit "$DMG_PATH" --keychain-profile "$NOTARIZE_PROFILE" --wait
    xcrun stapler staple "$DMG_PATH"
  fi
fi

echo ""
echo "=== Packaging Complete ==="
echo "Version    : $PKG_VERSION (bundle $BUNDLE_VERSION)"
echo "App Bundle : $APP_BUNDLE ($(du -sh "$APP_BUNDLE" | awk '{print $1}'))"
echo "Binary Arch: $(lipo -info "$APP_EXE")"
if [[ "$CREATE_DMG" -eq 1 ]]; then
  echo "DMG Image  : $DMG_PATH ($(du -sh "$DMG_PATH" | awk '{print $1}'))"
fi
