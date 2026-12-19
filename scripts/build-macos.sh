#!/usr/bin/env bash
# macOS 打包：ad-hoc 签名、不公证。产出 .dmg 与 .app。
# 用法：scripts/build-macos.sh [target]   target 默认当前架构；可传 universal-apple-darwin
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

TARGET="${1:-}"

# 确保 sidecar 二进制具备可执行权限（未签名时尤为关键）
chmod 0755 src-tauri/binaries/* || true

if [ -n "$TARGET" ]; then
  npm run tauri build -- --target "$TARGET"
else
  npm run tauri build
fi

APP="$(find src-tauri/target -maxdepth 4 -name 'Verba.app' -type d | head -1 || true)"
if [ -n "$APP" ]; then
  echo "→ ad-hoc 重新签名：$APP"
  # 先签 sidecar 再签整包，避免内嵌二进制未签
  find "$APP/Contents/MacOS" -type f -name 'starry*' -exec codesign --force --sign - {} \; || true
  codesign --force --deep --sign - "$APP" || true
  echo "完成：$APP"
fi

echo
echo "提示：若首次打开被系统拦截，可执行："
echo "  xattr -dr com.apple.quarantine \"$APP\""
