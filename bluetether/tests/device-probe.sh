#!/usr/bin/env bash
# Only run on an authorized test Mac. Read-only network checks; no administrator access.
set -euo pipefail
export LC_ALL=C
if [ "$(uname -s)" != Darwin ] || [ "$(uname -m)" != arm64 ]; then
  echo '需要 Apple Silicon Mac；本机未执行设备测试。' >&2
  exit 2
fi
if [ "$(id -u)" = 0 ]; then echo "不要提权运行此脚本。" >&2; exit 2; fi
app=/Applications/BlueTether.app/Contents/MacOS/BlueTether
if [ ! -x "$app" ] || [ -z "${1:-}" ]; then
  echo "先安装受信任的应用，再运行：bash $0 '已配对手机名称' [1至10]" >&2
  exit 2
fi
count="${2:-1}"
case "$count" in 1|2|3|4|5|6|7|8|9|10) ;; *) echo "次数须为 1 至 10"; exit 2;; esac
wifi=$(/usr/sbin/networksetup -listallhardwareports |
  awk '/^Hardware Port: (Wi-Fi|AirPort)$/ {w=1; next} w && /^Device:/{print $2;w=0}')
if ! [[ "$wifi" =~ ^en[0-9]+$ ]]; then echo "无法确认 Wi-Fi 接口，停止。";exit 3;fi
snapshot(){
  local route dns
  /sbin/ifconfig "$wifi" | grep -q 'status: active' || return 1
  route=$(/sbin/route -n get default | awk '/gateway:|interface:/ {print $1,$2}') || return 1
  dns=$(/usr/sbin/scutil --dns) || return 1
  [ -n "$route" ] && [ -n "$dns" ] || return 1
  printf '%s\n%s\n' "$route" "$dns" | /usr/bin/shasum -a 256 | awk '{print $1}'
}
before=$(snapshot) || { echo "无法读取 Wi-Fi、路由或 DNS 基线；未运行。"; exit 3; }
ok=0
for ((i=1;i<=count;i++));do
  printf '检测 %d/%d：' "$i" "$count"
  if "$app" --device "$1" --probe; then
    ok=$((ok+1))
  else
    echo "本次应用检测未通过；请记录最后成功的阶段。"
  fi
  after=$(snapshot) || { echo "无法确认 Wi-Fi、路由或 DNS 状态。"; exit 3; }
  if [ "$before" != "$after" ]; then echo "前后网络快照有差异；停止并在本机核查。"; exit 4; fi
  echo "网络快照：Wi-Fi 接口活跃，默认路径与 DNS 快照一致。"
  if [ "$i" != "$count" ]; then sleep 2;fi
done
printf '默认探测成功 %d/%d。仅比对前后快照，不证明持续联网或外网可达。\n' "$ok" "$count"
[ "$ok" = "$count" ]
