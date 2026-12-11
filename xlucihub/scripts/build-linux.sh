#!/usr/bin/env bash
#
# Builds the Linux release package for XLuciHub. One archive is the whole deliverable, as on Windows:
#
#     src-tauri/target/xlucihub-<version>-linux-<arch>.tar.gz
#     └── xlucihub-<version>-linux-<arch>/xlucihub
#
# Unpacking gives a single top-level folder, no files scattered into the current directory and no
# install step: run the executable inside. As with the Windows exe, the frontend (HTML/CSS/
# JS/icons) is embedded in the binary, so there is no dist folder and no library to ship
# alongside it - unlike xgview, which has to place its FFmpeg .so files next to the binary.
#
# The only difference from Windows is the runtime dependency: Windows uses its WebView2 Runtime,
# Linux uses WebKitGTK 4.1 and GTK3 - the WebView backend on this platform, a system
# component that is not bundled. Both are things the target machine has or installs once.
#
# Pass --bundles to also produce .deb / .rpm / .AppImage: those declare the dependency above and
# suit a distribution's package manager. An AppImage carries some libraries but still takes
# WebKitGTK from the system, so it needs the same thing and is not built by default.
#
# Must run on Linux (or in a Linux container / CI) - Windows and macOS cannot produce this.
#
# Usage:
#     scripts/build-linux.sh                  # tar.gz only (default, the counterpart of the Windows zip)
#     scripts/build-linux.sh --bundles        # also produce .deb / .rpm / .AppImage
#     scripts/build-linux.sh --no-build       # archive an existing build only
#     scripts/build-linux.sh --no-build --bundles
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

TAURI_CONF="$REPO_ROOT/src-tauri/tauri.conf.json"
OUT="$REPO_ROOT/src-tauri/target"

NO_BUILD=0
BUNDLES=0
for arg in "$@"; do
  case "$arg" in
    --no-build) NO_BUILD=1 ;;
    --bundles)  BUNDLES=1 ;;
    -h|--help)  sed -n '2,32p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "error: unknown argument: $arg" >&2; exit 2 ;;
  esac
done

step() { printf '\033[36m==> %s\033[0m\n' "$1"; }

# The version is read once from tauri.conf.json and the package name follows it, so they cannot drift.
VERSION="$(node -e "console.log(require(process.argv[1]).version)" "$TAURI_CONF")"
if [[ -z "$VERSION" ]]; then
  echo "error: cannot read the version from $TAURI_CONF" >&2
  exit 1
fi

ARCH_RAW="$(uname -m)"
case "$ARCH_RAW" in
  x86_64|amd64)   ARCH="x86_64" ;;
  aarch64|arm64)  ARCH="arm64" ;;
  *)              ARCH="$ARCH_RAW" ;;
esac

PACKAGE_NAME="xlucihub-$VERSION-linux-$ARCH"
PACKAGE_DIR="$OUT/$PACKAGE_NAME"
TARBALL="$OUT/$PACKAGE_NAME.tar.gz"
BIN="$OUT/release/xlucihub"

# ---------------------------------------------------------------- build
if [[ "$NO_BUILD" -eq 0 ]]; then
  if [[ "$BUNDLES" -eq 1 ]]; then
    step "Building (tauri build, with .deb / .rpm / .AppImage)"
    npm run tauri build
  else
    # --no-bundle compiles the executable only. The bundling step is skipped, while the frontend is
    # still built by beforeBuildCommand and embedded in the binary, as the Windows script does.
    step "Building (tauri build --no-bundle)"
    npm run tauri build -- --no-bundle
  fi
fi

if [[ ! -f "$BIN" ]]; then
  echo "error: $BIN not found; run again without --no-build to build it" >&2
  exit 1
fi

# ---------------------------------------------------------------- stage
step "Staging $PACKAGE_DIR"
rm -rf "$PACKAGE_DIR"
mkdir -p "$PACKAGE_DIR"
# A cat redirect rather than cp: Git Bash (MSYS) on Windows appends .exe when the source has no
# extension but resolves to a .exe and the destination has the same name; Linux and macOS do
# not. A redirect is unaffected, so the packaged file is named xlucihub in either shell.
cat "$BIN" > "$PACKAGE_DIR/xlucihub"
chmod 755 "$PACKAGE_DIR/xlucihub"
echo "    xlucihub"

# ---------------------------------------------------------------- pack
step "Packing $TARBALL"
rm -f "$TARBALL"
# The folder itself is the archive's top level, so unpacking gives one folder to run from.
tar -C "$OUT" -czf "$TARBALL" "$PACKAGE_NAME"

# ---------------------------------------------------------------- bundles
if [[ "$BUNDLES" -eq 1 ]]; then
  BUNDLE_DIR="$OUT/release/bundle"
  copy_bundle() {
    local sub="$1" glob="$2" dest="$OUT/xlucihub-$VERSION-linux-$ARCH.$3" src
    src="$(find "$BUNDLE_DIR/$sub" -maxdepth 1 -type f -name "$glob" 2>/dev/null | head -n 1 || true)"
    if [[ -z "$src" ]]; then
      echo "    (skip $sub: no $glob)"
      return 0
    fi
    cp -f "$src" "$dest"
    echo "    $(basename "$dest")"
  }
  step "Collecting the extra distribution packages"
  copy_bundle appimage '*.AppImage' 'AppImage'
  copy_bundle deb      '*.deb'      'deb'
  copy_bundle rpm      '*.rpm'      'rpm'
fi

# ---------------------------------------------------------------- verify
step "Verifying $TARBALL"
echo "--- files in the archive ---"
tar -tzf "$TARBALL" | sed 's/^/    /'
if command -v file >/dev/null 2>&1; then
  echo "--- executable type ---"
  file "$PACKAGE_DIR/xlucihub" | sed 's/^/    /'
fi

# The build machine normally lacks WebKitGTK, so ldd lists it as not found - expected, and the
# target installs it. Printing it keeps "what does this package need" visible in the log.
if command -v ldd >/dev/null 2>&1; then
  missing="$(ldd "$PACKAGE_DIR/xlucihub" 2>/dev/null | grep 'not found' || true)"
  if [[ -n "$missing" ]]; then
    echo "--- system libraries the target needs (absent here, which is normal) ---"
    printf '%s\n' "$missing" | awk '{print "    " $1}'
  fi
fi

size_bytes="$(stat -c '%s' "$TARBALL")"
printf '==> %s (%.1f MB)\n' "$TARBALL" "$(awk -v b="$size_bytes" 'BEGIN { print b / 1048576 }')"
step 'Done'
