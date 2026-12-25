#!/usr/bin/env bash
# Example wrapper showing yaziui as a pure selector for Bitwarden fields.
# Usage: bash examples/bw-copy.sh   (requires bw logged in and yaziui built/installed)
set -euo pipefail

DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
YAZIUI_BIN="${YAZIUI_BIN:-yaziui}"

status="$(bw status 2>/dev/null | jq -r '.status // "unknown"')"
if [ "$status" = "locked" ]; then
    sess="$(bw unlock --raw)" || exit 1
    export BW_SESSION="$sess"
elif [ "$status" != "unlocked" ]; then
    echo "Bitwarden 未登录，请先执行 bw login" >&2
    exit 1
fi

item_id="$(python3 "$DIR/bitwarden.py" | "$YAZIUI_BIN" -o id)" || exit $?
if [ -z "$item_id" ]; then
    exit 0
fi

item_json="$(bw get item "$item_id")" || { echo "获取条目失败" >&2; exit 1; }
field_key="$(jq '
    [
      (if (.login.password // "") != "" then {id: "password", name: "密码"} else empty end),
      (if (.login.username // "") != "" then {id: "username", name: "用户名"} else empty end),
      (if (.totp // "") != "" then {id: "totp", name: "TOTP 动态码"} else empty end),
      (if (.login.uris // []) | length > 0 then {id: "uri", name: "网址"} else empty end),
      (if (.notes // "") != "" then {id: "notes", name: "备注"} else empty end)
    ]
' <<<"$item_json" | "$YAZIUI_BIN" -o id)" || exit $?
[ -z "$field_key" ] && exit 0

case "$field_key" in
    password) val="$(bw get password "$item_id")" ;;
    username) val="$(bw get username "$item_id")" ;;
    totp) val="$(bw get totp "$item_id")" ;;
    uri) val="$(jq -r '.login.uris[0].uri // ""' <<<"$item_json")" ;;
    notes) val="$(jq -r '.notes // ""' <<<"$item_json")" ;;
    *) exit 0 ;;
esac

if command -v pbcopy >/dev/null 2>&1; then
    printf '%s' "$val" | pbcopy
elif [ -n "${WAYLAND_DISPLAY:-}" ] && command -v wl-copy >/dev/null 2>&1; then
    printf '%s' "$val" | wl-copy
elif [ -n "${DISPLAY:-}" ] && command -v xclip >/dev/null 2>&1; then
    printf '%s' "$val" | xclip -selection clipboard
elif [ -n "${DISPLAY:-}" ] && command -v xsel >/dev/null 2>&1; then
    printf '%s' "$val" | xsel -ib
else
    echo "错误：未找到剪贴板命令（pbcopy / wl-copy / xclip / xsel）" >&2
    exit 1
fi
echo "已复制所选字段到剪贴板"
