#!/usr/bin/env bash
# Build an unsigned Chime .pkg with the Wubi 86 (+ Pinyin fallback) input scheme.
# Bundles wubi86.imedict plus NOTICE and Contents/Resources/Licenses/ (LGPL compliance).
#
# Requirements (cannot be satisfied by Command Line Tools alone):
#   * full Xcode 26.x in /Applications (SwiftUI macros: libSwiftUIMacros.dylib)
#   * Metal toolchain component (`xcrun --sdk macosx metal --version`)
#   * optionally `uv` for `make build-core-dict` (or provide dist/core.imedict yourself)
#
# Usage:
#   tools/build_wubi_pkg.sh [--install]
#
# The resulting package is unsigned / not notarized; install it with
#   sudo installer -pkg dist/releases/Chime-v<version>-macos-arm64.pkg -target /
# or right-click -> Open in Finder.

set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT_DIR}"

fail() {
    echo "ERROR: $*" >&2
    exit 1
}

# 1. Xcode (not just Command Line Tools) — SwiftUI macro plugins live there.
DEV_DIR="$(xcode-select -p 2>/dev/null || true)"
case "${DEV_DIR}" in
    *Xcode*.app/Contents/Developer) ;;
    *)
        fail "active developer dir is '${DEV_DIR}'.
Chime's SwiftUI app needs full Xcode (not Command Line Tools) for the SwiftUI macro plugins.
Install Xcode 26.x, then run:
  sudo xcode-select -s /Applications/Xcode.app/Contents/Developer
  sudo xcodebuild -license accept
  xcodebuild -runFirstLaunch"
        ;;
esac

# 2. Metal toolchain (Xcode 16.4+ ships it as a separate component).
if ! xcrun --sdk macosx metal --version >/dev/null 2>&1; then
    fail "Metal toolchain missing (xcrun metal).
Run: xcodebuild -downloadComponent MetalToolchain
Then: xcrun --sdk macosx metal --version"
fi

# 3. Build inputs.
if [ ! -f dist/core.imedict ]; then
    echo "==> Building dist/core.imedict (jieba word list + built-in grammar; no uv needed)"
    make build-core-dict-quick
fi

echo "==> Building icons + Wubi table…"
make build-icons
make build-wubi-dict

# 4. App bundle (Metal) + unsigned local pkg.
echo "==> Building the app bundle and installer package…"
make local-pkg

PKG="$(ls -t dist/releases/Chime-v*-macos-arm64.pkg 2>/dev/null | head -1 || true)"
[ -n "${PKG}" ] || fail "package was not produced (see the make output above)"

echo
echo "Package: ${PKG}"
shasum -a 256 "${PKG}"

if [ "${1:-}" = "--install" ]; then
    echo "==> Installing ${PKG} (requires sudo)…"
    sudo installer -pkg "${PKG}" -target /
    echo "Installed. Open System Settings -> Keyboard -> Input Sources and add Chime 拼音."
else
    echo
    echo "Install with:"
    echo "  sudo installer -pkg \"${PKG}\" -target /"
    echo "or double-click it in Finder (right-click -> Open if Gatekeeper prompts)."
fi
