#!/usr/bin/env sh
set -eu

REPO="KFCheems/Qcin"

if [ -n "${QCIN_INSTALL_DIR:-}" ]; then
  INSTALL_DIR="$QCIN_INSTALL_DIR"
elif command -v qcin >/dev/null 2>&1; then
  EXISTING_BIN="$(command -v qcin)"
  EXISTING_DIR="$(dirname "$EXISTING_BIN")"
  if [ -w "$EXISTING_DIR" ]; then
    INSTALL_DIR="$EXISTING_DIR"
  else
    INSTALL_DIR="$HOME/.local/bin"
  fi
else
  INSTALL_DIR="$HOME/.local/bin"
fi

OS="$(uname -s)"
ARCH="$(uname -m)"

case "$OS" in
  Linux)
    case "$ARCH" in
      x86_64|amd64) ASSET="qcin-linux-x86_64.tar.gz" ;;
      *) echo "Unsupported Linux architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  Darwin)
    case "$ARCH" in
      arm64|aarch64) ASSET="qcin-macos-arm64.tar.gz" ;;
      *) echo "Unsupported macOS architecture: $ARCH" >&2; exit 1 ;;
    esac
    ;;
  *)
    echo "Unsupported OS: $OS" >&2
    exit 1
    ;;
esac

LATEST_TAG=""
if command -v curl >/dev/null 2>&1; then
  LATEST_TAG="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" 2>/dev/null | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' | head -n 1 || true)"
fi

if [ "${QCIN_FORCE:-0}" != "1" ] && [ -n "$LATEST_TAG" ] && [ -x "${INSTALL_DIR}/qcin" ]; then
  CUR_VER="$("${INSTALL_DIR}/qcin" --version 2>/dev/null | awk '{print $2}' || true)"
  LATEST_VER="${LATEST_TAG#v}"
  if [ -n "$CUR_VER" ] && [ "$CUR_VER" = "$LATEST_VER" ]; then
    echo "Qcin is already up to date (${LATEST_TAG}) at ${INSTALL_DIR}/qcin"
    exit 0
  fi
fi

BASE_URL="https://github.com/${REPO}/releases/latest/download"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Installing Qcin ${LATEST_TAG:-latest} (${ASSET})..."
curl -fL --progress-bar "${BASE_URL}/${ASSET}" -o "${TMP_DIR}/${ASSET}"

if curl -fsSL "${BASE_URL}/SHA256SUMS.txt" -o "${TMP_DIR}/SHA256SUMS.txt" 2>/dev/null; then
  EXPECTED="$(grep " ${ASSET}\$" "${TMP_DIR}/SHA256SUMS.txt" | awk '{print $1}' || true)"
  if [ -n "$EXPECTED" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
      ACTUAL="$(sha256sum "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
      ACTUAL="$(shasum -a 256 "${TMP_DIR}/${ASSET}" | awk '{print $1}')"
    else
      ACTUAL=""
    fi
    if [ -n "$ACTUAL" ] && [ "$ACTUAL" != "$EXPECTED" ]; then
      echo "Checksum mismatch for ${ASSET}!" >&2
      exit 1
    fi
  fi
fi

tar -xzf "${TMP_DIR}/${ASSET}" -C "${TMP_DIR}"
mkdir -p "${INSTALL_DIR}"
cp "${TMP_DIR}/qcin" "${INSTALL_DIR}/qcin.new"
chmod 755 "${INSTALL_DIR}/qcin.new"
mv -f "${INSTALL_DIR}/qcin.new" "${INSTALL_DIR}/qcin"

echo "Installed Qcin to ${INSTALL_DIR}/qcin"
"${INSTALL_DIR}/qcin" --version || true

case ":${PATH}:" in
  *":${INSTALL_DIR}:"*) ;;
  *)
    for RC in "$HOME/.zshrc" "$HOME/.bashrc" "$HOME/.profile"; do
      if [ -f "$RC" ] && ! grep -qsF "${INSTALL_DIR}" "$RC"; then
        printf '\nexport PATH="%s:$PATH"\n' "${INSTALL_DIR}" >> "$RC"
        echo "Added ${INSTALL_DIR} to ${RC}"
      fi
    done
    echo "Restart your shell or run: export PATH=\"${INSTALL_DIR}:\$PATH\""
    ;;
esac

echo "Tip: run 'qcin up' anytime to auto-update."
