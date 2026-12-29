#!/usr/bin/env bash
# Installs Lettera on a Mac from the public GitHub releases, the Apple Silicon
# or the Intel build to match the Mac. The name dates from when there was only
# the Apple Silicon one, and stays because links point to it:
#
#   curl -fsSL https://github.com/ManoloZocco/Lettera/releases/latest/download/install-macos-aarch64.sh | bash
#
# It has to work on a Mac nobody has tinkered with, run by someone who has
# never opened Terminal before:
#
# - Only tools every macOS ships with: bash 3.2, curl, awk, tr, hdiutil, ditto,
#   xattr. Nothing macOS answers with an "install the developer tools?" dialog
#   (python3, git, gh, ...).
# - No password for administrator accounts, the default on a personal Mac: the
#   admin group can already write to /Applications, and an app the user owns
#   can later update itself. Standard accounts get ~/Applications instead.
# - Gatekeeper and SIP stay as they are. curl doesn't quarantine what it
#   downloads; the script only clears the quarantine flag from Lettera itself,
#   in case it got there some other way.
set -euo pipefail

REPO="ManoloZocco/Lettera"
TAG="latest"
APP_NAME="Lettera"
# The DMG is named after the product, whatever the app is installed as.
PRODUCT_NAME="Lettera"
BINARY_NAME="lettera"

usage() {
  cat <<'EOF'
Install Lettera from GitHub Releases.

Usage:
  install-macos-aarch64.sh [--repo owner/name] [--tag vX.Y.Z] [--app AppName]

Options:
  --repo   GitHub repo slug. Default: ManoloZocco/Lettera
  --tag    Release tag. Use "latest" (default) or an explicit tag (for example v0.1.1).
  --app    App bundle name in Applications. Default: Lettera
  -h, --help  Show this help
EOF
}

fail() {
  echo "" >&2
  echo "Error: $*" >&2
  exit 1
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --repo) REPO="${2:-}"; shift 2 ;;
    --tag) TAG="${2:-}"; shift 2 ;;
    --app) APP_NAME="${2:-}"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "Unknown argument: $1" >&2; usage; exit 1 ;;
  esac
done

if [[ -z "$REPO" || -z "$TAG" || -z "$APP_NAME" ]]; then
  echo "Invalid arguments." >&2
  usage
  exit 1
fi

[[ "$(uname -s)" == "Darwin" ]] || fail "this installer is for macOS."

# Asked of the hardware rather than of uname -m, which answers x86_64 when
# Terminal itself runs under Rosetta, even on an M-series Mac. The suffix is
# the one tauri-action gives each DMG.
if [[ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" == "1" ]]; then
  DMG_ARCH="aarch64"
else
  DMG_ARCH="x64"
fi

for cmd in curl awk tr hdiutil ditto xattr; do
  command -v "$cmd" >/dev/null 2>&1 || fail "missing required command: $cmd"
done

# ── Where to install ─────────────────────────────────────

if [[ " $(id -Gn) " == *" admin "* ]]; then
  INSTALL_DIR="/Applications"
else
  # A standard account can't write to /Applications and can't use sudo.
  INSTALL_DIR="$HOME/Applications"
  mkdir -p "$INSTALL_DIR"
fi
TARGET_APP="${INSTALL_DIR}/${APP_NAME}.app"

PASSWORD_NOTE_SHOWN=0
as_admin() {
  if [[ "$PASSWORD_NOTE_SHOWN" == 0 ]]; then
    echo "Your Mac password is needed for this step."
    echo "Nothing appears on screen while you type it: type it and press Return."
    PASSWORD_NOTE_SHOWN=1
  fi
  sudo "$@"
}

# ── Find the release ─────────────────────────────────────

TMP_DIR="$(mktemp -d)"
MOUNT_POINT="${TMP_DIR}/mnt"
MOUNTED=0
cleanup() {
  if [[ "$MOUNTED" == 1 ]]; then
    hdiutil detach "$MOUNT_POINT" -quiet >/dev/null 2>&1 || true
  fi
  rm -rf "$TMP_DIR" >/dev/null 2>&1 || true
}
trap cleanup EXIT

github_api() {
  if [[ -n "${GITHUB_TOKEN:-}" ]]; then
    curl -fsSL -H "Authorization: token ${GITHUB_TOKEN}" "$1"
  else
    curl -fsSL "$1"
  fi
}

# Reads GitHub's releases JSON (a list, or a single release) on stdin and prints
# "tag<TAB>dmg_url<TAB>asset_api_url" for the first non-draft release with a
# DMG for this Mac (DMG_ARCH): a release whose Intel build failed is skipped on
# an Intel Mac. "latest" skips the prereleases too: who tries a beta or dev
# build asks for its tag. Splitting on commas puts one field per line whether the JSON
# arrives pretty-printed or not. awk reads to the end instead of exiting
# at the match: an early exit would kill tr with SIGPIPE, and under pipefail
# and set -e that would end the whole script.
find_dmg() {
  tr ',' '\n' | awk -v arch="$DMG_ARCH" -v wanted="$TAG" '
    function value(line) {
      sub(/^[^:]*:[ \t]*"/, "", line)
      sub(/".*$/, "", line)
      return line
    }
    /"tag_name"[ \t]*:/ { tag = value($0); draft = 0; asset = "" }
    /"draft"[ \t]*:[ \t]*true/ { draft = 1 }
    /"prerelease"[ \t]*:[ \t]*true/ { if (wanted == "latest") draft = 1 }
    /"url"[ \t]*:[ \t]*"[^"]*\/releases\/assets\/[0-9]+"/ { asset = value($0) }
    /"browser_download_url"[ \t]*:/ {
      url = value($0)
      if (!found && !draft && url ~ ("_" arch "\\.dmg$")) { print tag "\t" url "\t" asset; found = 1 }
    }
  '
}

echo "Looking for the ${TAG} release of ${APP_NAME}..."

if [[ "$TAG" == "latest" ]]; then
  API_URL="https://api.github.com/repos/${REPO}/releases"
else
  API_URL="https://api.github.com/repos/${REPO}/releases/tags/${TAG}"
fi

FOUND=""
if RELEASE_JSON="$(github_api "$API_URL" 2>/dev/null)"; then
  FOUND="$(printf '%s\n' "$RELEASE_JSON" | find_dmg || true)"
fi

if [[ -z "$FOUND" ]]; then
  # The API allows 60 anonymous requests an hour per network, which a shared
  # office or school connection can use up. Fall back on the plain release
  # pages, which aren't counted, and on the DMG name tauri-action gives it.
  if [[ "$TAG" == "latest" ]]; then
    LATEST_URL="$(curl -fsSL -o /dev/null -w '%{url_effective}' "https://github.com/${REPO}/releases/latest" 2>/dev/null || true)"
    RESOLVED="${LATEST_URL##*/}"
  else
    RESOLVED="$TAG"
  fi
  if [[ -n "$RESOLVED" && "$RESOLVED" != "latest" && "$RESOLVED" != "releases" ]]; then
    FOUND="$(printf '%s\t%s\t' "$RESOLVED" \
      "https://github.com/${REPO}/releases/download/${RESOLVED}/${PRODUCT_NAME}_${RESOLVED#v}_${DMG_ARCH}.dmg")"
  fi
fi

[[ -n "$FOUND" ]] || fail "could not find a release of ${APP_NAME} to download. Check the internet connection and try again."

IFS=$'\t' read -r RESOLVED_TAG DMG_URL ASSET_API_URL <<<"$FOUND"
DMG_NAME="${DMG_URL##*/}"
DMG_PATH="${TMP_DIR}/${DMG_NAME}"
echo "Release: ${RESOLVED_TAG}"

# ── Download and install ─────────────────────────────────

echo "Downloading ${DMG_NAME}..."
if [[ -n "${GITHUB_TOKEN:-}" && -n "$ASSET_API_URL" ]]; then
  curl -fL --retry 3 --retry-delay 2 --progress-bar \
    -H "Authorization: token ${GITHUB_TOKEN}" -H "Accept: application/octet-stream" \
    -o "$DMG_PATH" "$ASSET_API_URL" \
    || fail "the download failed. Check the internet connection and try again."
else
  curl -fL --retry 3 --retry-delay 2 --progress-bar -o "$DMG_PATH" "$DMG_URL" \
    || fail "the download failed. Check the internet connection and try again."
fi

hdiutil attach "$DMG_PATH" -nobrowse -readonly -noautoopen -mountpoint "$MOUNT_POINT" >/dev/null \
  || fail "the downloaded file could not be opened. Try again."
MOUNTED=1

SOURCE_APP=""
for app in "$MOUNT_POINT"/*.app; do
  if [[ -e "$app" ]]; then
    SOURCE_APP="$app"
    break
  fi
done
[[ -n "$SOURCE_APP" ]] || fail "no app found in the downloaded file."

WAS_RUNNING=0
if pgrep -x "$BINARY_NAME" >/dev/null 2>&1; then
  WAS_RUNNING=1
fi

echo "Installing into ${INSTALL_DIR}..."
if [[ -e "$TARGET_APP" ]] && ! rm -rf "$TARGET_APP" 2>/dev/null; then
  # A copy owned by the administrator, as earlier versions of this script
  # (which always used sudo) left behind.
  as_admin rm -rf "$TARGET_APP"
fi

if [[ -w "$INSTALL_DIR" ]]; then
  ditto "$SOURCE_APP" "$TARGET_APP" || fail "the app could not be copied into ${INSTALL_DIR}."
  xattr -dr com.apple.quarantine "$TARGET_APP" 2>/dev/null || true
else
  # An administrator account on a Mac whose /Applications is locked down.
  as_admin ditto "$SOURCE_APP" "$TARGET_APP" || fail "the app could not be copied into ${INSTALL_DIR}."
  as_admin xattr -dr com.apple.quarantine "$TARGET_APP" 2>/dev/null || true
fi

[[ -d "$TARGET_APP/Contents/MacOS" ]] || fail "the app was not copied correctly. Try again."

echo ""
echo "${APP_NAME} ${RESOLVED_TAG} is installed in ${INSTALL_DIR}."
if [[ "$WAS_RUNNING" == 1 ]]; then
  echo "${APP_NAME} was open while it was being updated: quit it and open it again."
else
  echo "Opening ${APP_NAME}..."
  open "$TARGET_APP" >/dev/null 2>&1 || echo "You can open it from the Applications folder."
fi
