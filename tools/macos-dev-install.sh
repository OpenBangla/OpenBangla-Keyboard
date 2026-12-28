#!/bin/bash
# Build the macOS input method, install it into /Library/Input Methods and
# restart it. Intended for development.
#
# Usage: tools/macos-dev-install.sh [--release] [--no-build]
#   --release   build the Release configuration (default: Debug, verbose logs)
#   --no-build  skip building and install the last build

set -euo pipefail

CONFIG="Debug"
BUILD=1

for arg in "$@"; do
    case "$arg" in
        --release)  CONFIG="Release" ;;
        --no-build) BUILD=0 ;;
        -h|--help)
            sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
            exit 0 ;;
        *)
            echo "Unknown option: $arg" >&2
            exit 1 ;;
    esac
done

if [ "$(uname)" != "Darwin" ]; then
    echo "This script only works on macOS." >&2
    exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PROJECT="$REPO_ROOT/src/engine/macOS/OpenBangla.xcodeproj"
DERIVED_DATA="$REPO_ROOT/build/macos-dev"
BUILT_APP="$DERIVED_DATA/Build/Products/$CONFIG/OpenBangla.app"
INSTALL_DIR="/Library/Input Methods"
INSTALLED_APP="$INSTALL_DIR/OpenBangla.app"

if [ "$BUILD" -eq 1 ]; then
    echo "==> Building OpenBangla ($CONFIG)"
    xcodebuild -project "$PROJECT" \
               -scheme OpenBangla \
               -configuration "$CONFIG" \
               -derivedDataPath "$DERIVED_DATA" \
               build
fi

if [ ! -d "$BUILT_APP" ]; then
    echo "Built app not found at: $BUILT_APP" >&2
    echo "Run without --no-build first." >&2
    exit 1
fi

FIRST_INSTALL=0
[ -d "$INSTALLED_APP" ] || FIRST_INSTALL=1

echo "==> Installing to $INSTALLED_APP (requires sudo)"
sudo mkdir -p "$INSTALL_DIR"
sudo rm -rf "$INSTALLED_APP"
sudo ditto "$BUILT_APP" "$INSTALLED_APP"

echo "==> Restarting the input method"
killall OpenBangla 2>/dev/null || true
open "$INSTALLED_APP"

echo
echo "Done. If an app still uses the old instance, switch to another input"
echo "source and back, or refocus the app."
echo
echo "Logs:  log stream --predicate 'process == \"OpenBangla\"' --level debug"
if [ "$FIRST_INSTALL" -eq 1 ]; then
    echo
    echo "First install: add OpenBangla under"
    echo "System Settings > Keyboard > Input Sources (you may need to log out and back in)."
fi
