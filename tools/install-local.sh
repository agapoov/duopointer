#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
COMPOSITOR_DIR="${REPO_ROOT}/compositor"
BIN_NAME="duopointer-compositor"
INSTALL_DIR="${HOME}/.local/bin"
TARGET_PATH="${INSTALL_DIR}/duopointer"

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is not installed or not in PATH." >&2
    exit 1
fi

if [[ ! -f "${COMPOSITOR_DIR}/Cargo.toml" ]]; then
    echo "error: compositor/Cargo.toml not found at ${COMPOSITOR_DIR}." >&2
    exit 1
fi

echo "[install-local] Building ${BIN_NAME} in --release mode..."
cargo build --release --manifest-path "${COMPOSITOR_DIR}/Cargo.toml" --bin "${BIN_NAME}"

BUILT_BIN="${COMPOSITOR_DIR}/target/release/${BIN_NAME}"
if [[ ! -x "${BUILT_BIN}" ]]; then
    echo "error: expected release binary not found at ${BUILT_BIN}." >&2
    exit 1
fi

mkdir -p "${INSTALL_DIR}"
install -m 755 "${BUILT_BIN}" "${TARGET_PATH}"

echo "[install-local] Installed: ${TARGET_PATH}"

case ":${PATH}:" in
    *":${INSTALL_DIR}:"*) ;;
    *)
        echo "[install-local] Note: ${INSTALL_DIR} is not currently in your PATH."
        echo "[install-local] Add it manually in your shell profile if desired: export PATH=\"\$HOME/.local/bin:\$PATH\""
        ;;
esac
