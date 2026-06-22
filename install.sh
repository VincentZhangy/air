#!/usr/bin/env bash
# 构建 release 并安装 air 到用户目录，同时安装 .desktop 文件
# 用法：./install.sh [--system]
#   默认安装到 ~/.local（用户级）
#   --system 安装到 /usr/local（系统级，需要 sudo）

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
PROJECT_DIR="$SCRIPT_DIR"
DESKTOP_SRC="$PROJECT_DIR/crates/air-desktop/assets/air.desktop"
ICON_SRC="$PROJECT_DIR/crates/air-desktop/assets/app-icon.png"
BIN_NAME="air"

SYSTEM_INSTALL=false
if [[ "${1:-}" == "--system" ]]; then
  SYSTEM_INSTALL=true
fi

if $SYSTEM_INSTALL; then
  PREFIX="/usr/local"
  SUDO="sudo"
else
  PREFIX="${HOME}/.local"
  SUDO=""
fi

BIN_DIR="${PREFIX}/bin"
APP_DIR="${PREFIX}/share/applications"
ICON_DIR="${PREFIX}/share/icons/hicolor/256x256/apps"

echo "==> 构建 release..."
cd "$PROJECT_DIR"
cargo build --locked --release -p air-desktop --bin "$BIN_NAME"

RELEASE_BIN="target/release/${BIN_NAME}"
if [[ ! -f "$RELEASE_BIN" ]]; then
  echo "错误：未找到构建产物 $RELEASE_BIN" >&2
  exit 1
fi

echo "==> 安装二进制到 ${BIN_DIR}/"
mkdir -p "$BIN_DIR"
$SUDO install -m 755 "$RELEASE_BIN" "${BIN_DIR}/${BIN_NAME}"

echo "==> 安装 .desktop 到 ${APP_DIR}/"
mkdir -p "$APP_DIR"
# 将 Exec 路径写为绝对路径，确保桌面环境能找到
sed "s|^Exec=air$|Exec=${BIN_DIR}/${BIN_NAME}|" "$DESKTOP_SRC" \
  | $SUDO tee "${APP_DIR}/air.desktop" > /dev/null

if [[ -f "$ICON_SRC" ]]; then
  echo "==> 安装图标到 ${ICON_DIR}/"
  mkdir -p "$ICON_DIR"
  $SUDO install -m 644 "$ICON_SRC" "${ICON_DIR}/air.png"
else
  echo "==> 跳过图标（未找到 ${ICON_SRC}）"
fi

echo "==> 更新桌面数据库..."
if command -v update-desktop-database &>/dev/null; then
  $SUDO update-desktop-database "$APP_DIR" 2>/dev/null || true
fi

if command -v gtk-update-icon-cache &>/dev/null && [[ -f "$ICON_SRC" ]]; then
  $SUDO gtk-update-icon-cache "${PREFIX}/share/icons/hicolor" 2>/dev/null || true
fi

echo "✔ 安装完成: ${BIN_DIR}/${BIN_NAME}"
echo "  运行 'air' 或在应用菜单搜索 'Air' 启动"
