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
# --docker builds inside a container, which is how this gets produced on a machine that is not
# running Linux at all. The image (scripts/Dockerfile.linux-build) is built on first use and
# reused; it pins the glibc floor to Ubuntu 22.04 instead of the host's, so the same archive runs
# on Ubuntu 22.04+, Debian 12+, RHEL 9+ rather than only on a current desktop. The repository
# is mounted read only and the build tree (node_modules, cargo registry, target directory) lives
# in a persistent docker volume, so a second run resumes instead of starting over; only the
# finished tarball lands back in this repository. --bundles is ignored here: the .deb / .rpm /
# AppImage bundlers want a Linux host, and the tarball is the deliverable anyway.
#
# Usage:
#     scripts/build-linux.sh                  # tar.gz only (default, the counterpart of the Windows zip)
#     scripts/build-linux.sh --bundles        # also produce .deb / .rpm / .AppImage
#     scripts/build-linux.sh --no-build       # archive an existing build only
#     scripts/build-linux.sh --docker         # build inside a container (default ubuntu:22.04)
#     scripts/build-linux.sh --docker --docker-image debian:12
#     scripts/build-linux.sh --docker --docker-platform linux/arm64
#
# Environment (container build):
#     XLUCIHUB_DOCKER              docker client            (default docker)
#     XLUCIHUB_DOCKER_IMAGE        base image               (default ubuntu:22.04)
#     XLUCIHUB_DOCKER_IMAGE_TAG    image tag                (default derived from the base)
#     XLUCIHUB_DOCKER_VOLUME       volume for the build tree (default xlucihub-linux-build)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

TAURI_CONF="$REPO_ROOT/src-tauri/tauri.conf.json"
OUT="$REPO_ROOT/src-tauri/target"

NO_BUILD=0
BUNDLES=0
DOCKER_MODE=0
DOCKER="${XLUCIHUB_DOCKER:-docker}"
DOCKER_IMAGE="${XLUCIHUB_DOCKER_IMAGE:-ubuntu:22.04}"
DOCKER_PLATFORM="${XLUCIHUB_DOCKER_PLATFORM:-}"
while [[ $# -gt 0 ]]; do
  case "$1" in
    --no-build)    NO_BUILD=1 ;;
    --bundles)     BUNDLES=1 ;;
    --docker)      DOCKER_MODE=1 ;;
    --docker-image)      DOCKER_IMAGE="${2:?--docker-image needs a value}"; shift ;;
    --docker-image=*)    DOCKER_IMAGE="${1#*=}" ;;
    --docker-platform)   DOCKER_PLATFORM="${2:?--docker-platform needs a value}"; shift ;;
    --docker-platform=*) DOCKER_PLATFORM="${1#*=}" ;;
    -h|--help)  sed -n '2,44p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "error: unknown argument: $1" >&2; exit 2 ;;
  esac
  shift
done

step() { printf '\033[36m==> %s\033[0m\n' "$1"; }

# The version is read once from tauri.conf.json and the package name follows it, so they cannot drift.
# Plain sed rather than node: this script must run on a Linux box or in the container that has no
# Node outside of the build itself, and `version` appears exactly once in that file.
VERSION="$(sed -n 's/^[[:space:]]*"version":[[:space:]]*"\([^"]*\)".*/\1/p' "$TAURI_CONF" | head -n 1)"
if [[ -z "$VERSION" ]]; then
  echo "error: cannot read the version from $TAURI_CONF" >&2
  exit 1
fi

# The package is named after the architecture it was built for. In a container that is the
# container's platform rather than the build host's: an amd64 machine can produce a linux/arm64
# package, and naming it after the host would mislabel it.
if [[ "$DOCKER_MODE" -eq 1 ]]; then
  if [[ -z "$DOCKER_PLATFORM" ]]; then
    case "$(uname -m)" in
      x86_64|amd64)  DOCKER_PLATFORM="linux/amd64" ;;
      aarch64|arm64) DOCKER_PLATFORM="linux/arm64" ;;
      *) echo "error: cannot map $(uname -m) to a container platform; pass --docker-platform" >&2; exit 1 ;;
    esac
  fi
  case "$DOCKER_PLATFORM" in
    *arm64*|*aarch64*) ARCH="arm64" ;;
    *amd64*|*x86_64*)  ARCH="x86_64" ;;
    *) echo "error: cannot map $DOCKER_PLATFORM to an architecture" >&2; exit 1 ;;
  esac
else
  ARCH_RAW="$(uname -m)"
  case "$ARCH_RAW" in
    x86_64|amd64)   ARCH="x86_64" ;;
    aarch64|arm64)  ARCH="arm64" ;;
    *)              ARCH="$ARCH_RAW" ;;
  esac
fi

PACKAGE_NAME="xlucihub-$VERSION-linux-$ARCH"
PACKAGE_DIR="$OUT/$PACKAGE_NAME"
TARBALL="$OUT/$PACKAGE_NAME.tar.gz"
BIN="$OUT/release/xlucihub"

# ---------------------------------------------------------------- container helpers
#
# Docker Desktop on Windows wants Windows paths in -v, while the shell it is called from speaks
# POSIX paths. cygpath -m turns /d/repo into D:/repo, the mixed form docker accepts; everywhere
# else a path is just a path.
docker_host_path() {
  local path="$1"
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$path"
  elif [[ "$path" =~ ^/mnt/([a-zA-Z])/(.*)$ ]]; then
    printf '%s:/%s\n' "${BASH_REMATCH[1]^^}" "${BASH_REMATCH[2]}"
  else
    printf '%s\n' "$path"
  fi
}

# The tag names the base image, so switching --docker-image builds and uses its own image
# instead of silently reusing one made from a different distribution.
docker_image_tag() {
  local base="${DOCKER_IMAGE##*/}" name tag
  name="${base%%:*}"; tag="${base#*:}"
  [[ "$tag" == "$name" ]] && tag="latest"
  printf 'xlucihub-linux-build:%s-%s\n' "$name" "$tag"
}

run_container_build() {
  # Git Bash rewrites any argument that looks like a POSIX path into a Windows one before the
  # native docker.exe sees it, which turns `/repo/scripts/build-linux.sh` into a path on this
  # machine. Every path this function passes is already in the form docker expects (cygpath -m
  # for mounts, container paths for the rest), so the rewriting is turned off here.
  case "${OSTYPE:-}" in
    msys*|cygwin*) export MSYS_NO_PATHCONV=1 ;;
  esac

  # A client that cannot reach a daemon - the usual state under WSL, where Docker Desktop's
  # socket may not be wired into the distribution - falls back to the Windows client, which
  # talks to the same engine and mounts the repository through its drive letters.
  if [[ -z "${XLUCIHUB_DOCKER:-}" ]] && ! "$DOCKER" info >/dev/null 2>&1 \
     && command -v docker.exe >/dev/null 2>&1 \
     && docker.exe info >/dev/null 2>&1; then
    echo "note: '$DOCKER' cannot reach a daemon; using docker.exe" >&2
    DOCKER=docker.exe
  fi
  if ! command -v "$DOCKER" >/dev/null 2>&1; then
    echo "error: '$DOCKER' not found; set XLUCIHUB_DOCKER to the docker client" >&2
    exit 1
  fi

  local image volume container script_dir
  image="${XLUCIHUB_DOCKER_IMAGE_TAG:-$(docker_image_tag)}"
  volume="${XLUCIHUB_DOCKER_VOLUME:-xlucihub-linux-build}"
  script_dir="$REPO_ROOT/scripts"

  if ! "$DOCKER" image inspect "$image" >/dev/null 2>&1; then
    step "Building container image $image (FROM $DOCKER_IMAGE)"
    "$DOCKER" build \
      --platform "$DOCKER_PLATFORM" \
      -t "$image" \
      --build-arg BASE_IMAGE="$DOCKER_IMAGE" \
      -f "$(docker_host_path "$script_dir/Dockerfile.linux-build")" \
      "$(docker_host_path "$script_dir")"
  else
    step "Container image $image already exists (skipping build)"
  fi

  container="xlucihub-linux-build-$$"
  # shellcheck disable=SC2064  # $DOCKER and $container are wanted at trap time
  trap "'$DOCKER' rm -f '$container' >/dev/null 2>&1 || true" EXIT
  "$DOCKER" rm -f "$container" >/dev/null 2>&1 || true

  step "Building in container $container ($DOCKER_PLATFORM, image $image)"
  # The repository is read only: the frontend build writes dist/ and node_modules, and cargo
  # writes a target directory, so the container copies the tree into the volume and builds
  # there. Nothing it generates can touch this working copy.
  "$DOCKER" run --name "$container" \
    --platform "$DOCKER_PLATFORM" \
    -v "$(docker_host_path "$REPO_ROOT"):/repo:ro" \
    -v "$volume:/work" \
    -e XLUCIHUB_BUILD_IN_CONTAINER=1 \
    -e XLUCIHUB_WORK=/work \
    "$image" \
    bash /repo/scripts/build-linux.sh

  step "Copying the executable out of the container"
  mkdir -p "$(dirname "$BIN")"
  local tmp="$BIN.tmp"
  rm -f "$tmp"
  "$DOCKER" cp "$container:/work/out/xlucihub" "$(docker_host_path "$tmp")"
  # A redirect rather than mv: on Windows the copied file can come back with the executable bit
  # cleared, and $BIN has to be written as a plain file named xlucihub with mode 755.
  cat "$tmp" > "$BIN"
  rm -f "$tmp"
  chmod 755 "$BIN" 2>/dev/null || true
  "$DOCKER" rm -f "$container" >/dev/null 2>&1 || true
  trap - EXIT
}

# ---------------------------------------------------------------- container build
#
# Only the compile half runs inside the container; staging, packing and the verification below
# run on the host, so both modes end in the same code path and the same archive.
if [[ -n "${XLUCIHUB_BUILD_IN_CONTAINER:-}" ]]; then
  WORK="${XLUCIHUB_WORK:-/work}"
  SRC="$WORK/src"
  step "Container build: $REPO_ROOT -> $SRC"
  mkdir -p "$SRC" "$WORK/out"
  # rsync, not a copy of the whole tree: a rerun only transfers what changed, and
  # node_modules / target stay where they are so the caches below still apply.
  rsync -a --delete \
    --exclude '/node_modules' \
    --exclude '/dist' \
    --exclude '/src-tauri/target' \
    --exclude '/.git' \
    --exclude '/.workbuddy' \
    --exclude '/src-tauri/gen/android/app/build' \
    /repo/ "$SRC/"

  cd "$SRC"
  if [[ ! -d node_modules || package-lock.json -nt node_modules/.package-lock.json ]]; then
    step "Installing frontend dependencies (npm ci)"
    npm ci --cache "$WORK/npm-cache"
  fi

  step "Building (tauri build --no-bundle, in container)"
  CARGO_HOME="$WORK/cargo" \
  CARGO_TARGET_DIR="$WORK/target" \
  npm run tauri build -- --no-bundle

  cp "$WORK/target/release/xlucihub" "$WORK/out/xlucihub"
  chmod 755 "$WORK/out/xlucihub"
  exit 0
fi

# ---------------------------------------------------------------- build
if [[ "$DOCKER_MODE" -eq 1 && "$BUNDLES" -eq 1 ]]; then
  echo "note: --bundles is ignored with --docker; the tarball is the only artifact" >&2
fi
if [[ "$NO_BUILD" -eq 0 ]]; then
  if [[ "$DOCKER_MODE" -eq 1 ]]; then
    run_container_build
  elif [[ "$BUNDLES" -eq 1 ]]; then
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
# Under Git Bash this is a no-op on NTFS; the pack step writes the bit into the archive instead.
chmod 755 "$PACKAGE_DIR/xlucihub" 2>/dev/null || true
echo "    xlucihub"

# ---------------------------------------------------------------- pack
step "Packing $TARBALL"
rm -f "$TARBALL"
# The folder itself is the archive's top level, so unpacking gives one folder to run from.
#
# The executable bit is written into the archive rather than relied upon from the file: Git
# Bash's chmod is a no-op on NTFS, so a package built through --docker on Windows would come
# out 644 and need a manual chmod after unpacking. On Linux the mode is already 755 and --mode
# leaves it there; macOS carries bsdtar, which has no --mode, and does not need it.
if tar --version 2>/dev/null | grep -qi 'gnu tar'; then
  tar -C "$OUT" --mode='u+rwx,go+rx' -czf "$TARBALL" "$PACKAGE_NAME"
else
  tar -C "$OUT" -czf "$TARBALL" "$PACKAGE_NAME"
fi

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
