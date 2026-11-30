#!/usr/bin/env bash
# 用官方 adb 推送并安装（tv.py 的 filesync 在这台盒子上会超时）
set -euo pipefail
# Git Bash 会把 /data/... 当成本地路径改写，必须关掉
export MSYS_NO_PATHCONV=1
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -W)"
# adb 路径：可用 $ADB 直接指定，否则按 ANDROID_SDK_ROOT / ANDROID_HOME 推导
ADB="${ADB:-${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/AppData/Local/Android/Sdk}}/platform-tools/adb.exe}"
# 电视局域网地址，必须自己指定，例如：TV_HOST=192.168.1.50 ./install.sh
SERIAL="${TV_HOST:?未设置 TV_HOST，请指定电视的局域网 IP，例如 TV_HOST=192.168.1.50 ./install.sh}:5555"
APK="$HERE/app/build/outputs/apk/release/app-release.apk"

"$ADB" start-server >/dev/null 2>&1 || true
"$ADB" connect "$SERIAL" >/dev/null
sleep 1

# adb daemon 在这台机器上偶尔会自己退出，重连重试几次
for i in 1 2 3 4; do
  if "$ADB" -s "$SERIAL" push "$APK" /data/local/tmp/nasmusic-tv.apk; then
    break
  fi
  echo "push 失败，第 $i 次重试" >&2
  "$ADB" connect "$SERIAL" >/dev/null
  sleep 2
done
"$ADB" -s "$SERIAL" shell pm install -r -d /data/local/tmp/nasmusic-tv.apk
"$ADB" -s "$SERIAL" shell am start -n com.nasmusic.tv/.MainActivity
