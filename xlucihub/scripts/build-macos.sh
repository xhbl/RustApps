#!/usr/bin/env bash
#
# Builds the macOS release package for XLuciHub. One archive is the whole deliverable, as on Windows:
#
#     src-tauri/target/xlucihub-<version>-macos-<arch>.zip
#     └── XLuciHub.app/
#
# The zip holds XLuciHub.app, ready to run after unpacking. The frontend is embedded in the
# bundle's executable and no library has to travel with it: the bundle uses the system's
# WKWebView, exactly as Windows uses WebView2. No .dmg is produced: one zip holding one .app
# corresponds to one zip holding one exe on Windows.
#
# Signing: ad-hoc by default (codesign --sign -), enough to run locally and to hand the app to
# someone directly. Distribution over the network needs a Developer ID certificate plus
# notarisation; --sign does the signing step only, and notarytool remains manual.
#
# Must run on macOS - Windows cannot produce this.
#
# Usage:
#     scripts/build-macos.sh                    # host architecture
#     scripts/build-macos.sh --arch universal   # x86_64 + arm64 in one binary
#     scripts/build-macos.sh --arch arm64
#     scripts/build-macos.sh --no-build         # archive an existing build only
#     scripts/build-macos.sh --sign "Developer ID Application: X (TEAMID)"
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

TAURI_CONF="$REPO_ROOT/src-tauri/tauri.conf.json"
OUT="$REPO_ROOT/src-tauri/target"

ARCH_RAW="$(uname -m)"
case "$ARCH_RAW" in
  arm64|aarch64) ARCH="$ARCH_RAW" ;;
  x86_64|amd64)  ARCH="x86_64" ;;
  *)             ARCH="$ARCH_RAW" ;;
esac
[[ "$ARCH" == "aarch64" ]] && ARCH="arm64"

NO_BUILD=0
SIGN_IDENTITY=""
TARGET_ARG=""
while [[ $# -gt 0 ]]; do
  case "$1" in
    --arch)     ARCH="${2:?--arch needs a value}"; shift ;;
    --arch=*)   ARCH="${1#*=}" ;;
    --sign)     SIGN_IDENTITY="${2:?--sign needs a value}"; shift ;;
    --sign=*)   SIGN_IDENTITY="${1#*=}" ;;
    --no-build) NO_BUILD=1 ;;
    -h|--help)  sed -n '2,29p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

case "$ARCH" in
  arm64|x86_64) ;;
  universal) TARGET_ARG="universal-apple-darwin" ;;
  *) echo "error: --arch takes arm64, x86_64 or universal, not '$ARCH'" >&2; exit 2 ;;
esac

step() { printf '\033[36m==> %s\033[0m\n' "$1"; }

# The version is read once from tauri.conf.json and the package name follows it, so they cannot drift.
# Plain sed rather than node: a build machine may have the Rust and Xcode tool chain without ever
# installing Node.js, and `version` appears exactly once in that file.
VERSION="$(sed -n 's/^[[:space:]]*"version":[[:space:]]*"\([^"]*\)".*/\1/p' "$TAURI_CONF" | head -n 1)"
if [[ -z "$VERSION" ]]; then
  echo "error: cannot read the version from $TAURI_CONF" >&2
  exit 1
fi

PACKAGE_NAME="xlucihub-$VERSION-macos-$ARCH"
ZIP="$OUT/$PACKAGE_NAME.zip"

# A universal build lands under a target-named directory, a single-arch build in target/release.
if [[ -n "$TARGET_ARG" ]]; then
  BUNDLE_MACOS="$OUT/$TARGET_ARG/release/bundle/macos"
else
  BUNDLE_MACOS="$OUT/release/bundle/macos"
fi

# ---------------------------------------------------------------- build
if [[ "$NO_BUILD" -eq 0 ]]; then
  # Only the .app bundle: the .dmg is no longer wanted (it just wraps this .app in a disk
  # image, one more layer for nothing).
  if [[ -n "$TARGET_ARG" ]]; then
    # A universal binary is two compiles, so both SDK targets have to be installed; rustup is
    # the one that knows and it is a no-op when they already are.
    if command -v rustup >/dev/null 2>&1; then
      step "Installing the two targets a universal build needs"
      rustup target add aarch64-apple-darwin x86_64-apple-darwin
    fi
    step "Building (tauri build --target $TARGET_ARG --bundles app, x86_64 + arm64)"
    npm run tauri build -- --target "$TARGET_ARG" --bundles app
  else
    step "Building (tauri build --bundles app)"
    npm run tauri build -- --bundles app
  fi
fi

APP_SRC="$(find "$BUNDLE_MACOS" -maxdepth 1 -type d -name '*.app' 2>/dev/null | head -n 1 || true)"
if [[ -z "$APP_SRC" ]]; then
  echo "error: no .app under $BUNDLE_MACOS; run again without --no-build to build it" >&2
  exit 1
fi
APP_NAME="$(basename "$APP_SRC")"

# ---------------------------------------------------------------- sign
step "Signing (${SIGN_IDENTITY:-ad-hoc})"
if ! command -v codesign >/dev/null 2>&1; then
  echo "    (skip: codesign not found - install the Xcode Command Line Tools)"
elif [[ -n "$SIGN_IDENTITY" ]]; then
  codesign --force --deep --options runtime --sign "$SIGN_IDENTITY" "$APP_SRC"
  echo "    $APP_NAME（$SIGN_IDENTITY）"
else
  # Ad-hoc: no certificate and no keychain, runs locally and after a plain copy. A 2>/dev/null keeps a re-sign in place.
  codesign --force --deep --sign - "$APP_SRC" 2>/dev/null || true
  echo "    $APP_NAME（ad-hoc）"
fi

# ---------------------------------------------------------------- pack
step "Packing $ZIP"
rm -f "$ZIP"
if command -v ditto >/dev/null 2>&1; then
  # ditto rather than zip: it keeps permissions and extended attributes, and the code signature
  # lives in those attributes, which zip would break. --keepParent puts the .app at the top level.
  ditto -c -k --sequesterRsrc --keepParent "$APP_SRC" "$ZIP"
elif command -v zip >/dev/null 2>&1; then
  echo "    note: no ditto, falling back to zip (the code signature may not survive)"
  ( cd "$(dirname "$APP_SRC")" && zip -qry "$ZIP" "$APP_NAME" )
else
  echo "error: neither ditto nor zip is available, cannot pack (this should not happen on macOS)" >&2
  exit 1
fi

# ---------------------------------------------------------------- verify
step "Verifying $ZIP"
if command -v unzip >/dev/null 2>&1; then
  echo "--- top level of the archive ---"
  unzip -l "$ZIP" 2>/dev/null | sed -n '1,6p' | sed 's/^/    /' || true
fi
echo "--- architectures ---"
BINARY="$APP_SRC/Contents/MacOS/xlucihub"
if command -v lipo >/dev/null 2>&1; then
  lipo -info "$BINARY" 2>/dev/null | sed 's/^/    /' || true
elif command -v file >/dev/null 2>&1; then
  file "$BINARY" | sed 's/^/    /' || true
fi
echo "--- signature ---"
if command -v codesign >/dev/null 2>&1 && codesign --verify --deep --strict "$APP_SRC" 2>/dev/null; then
  echo "    ok"
else
  echo "    unsigned or failed verification (still runs locally; distribution needs Developer ID + notarisation)"
fi

size_bytes="$(wc -c < "$ZIP" | tr -d ' ')"
printf '==> %s (%.1f MB)\n' "$ZIP" "$(awk -v b="$size_bytes" 'BEGIN { print b / 1048576 }')"
step 'Done'
