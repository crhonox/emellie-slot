#!/bin/sh
set -eu

HERE="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="$HERE/System/link.sh"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT HUP INT TERM
FAILS=0

fail() {
	echo "FAIL: $*"
	FAILS=$((FAILS + 1))
}

make_fake() {
	name="$1"
	out="$2"
	shift 2
	{
		echo '#!/bin/sh'
		echo "printf '%s\\n' \"\$*\" >> \"$out\""
		for line in "$@"; do echo "$line"; done
		echo 'exit 0'
	} > "$TMP/bin/$name"
	chmod 755 "$TMP/bin/$name"
}

reset() {
	rm -rf "$TMP/net" "$TMP/run" "$TMP/ctrl" "$TMP"/*.log "$TMP/bin"
	mkdir -p "$TMP/net/wlan0" "$TMP/net/wlan1" "$TMP/run" "$TMP/ctrl" "$TMP/modules" "$TMP/bin"
	: > "$TMP/modules/8821cs.ko"
	if [ "$1" = yes ]; then
		echo "8821cs 2863104 0 - Live 0x0" > "$TMP/proc-modules"
	else
		: > "$TMP/proc-modules"
	fi
	make_fake wpa_cli "$TMP/cli.log" 'echo "wpa_state=${FAKE_STATE:-COMPLETED}"'
	make_fake wpa_supplicant "$TMP/sup.log"
	make_fake ip "$TMP/ip.log"
	make_fake insmod "$TMP/mod.log" \
		"echo '8821cs 2863104 0 - Live 0x0' > \"$TMP/proc-modules\""
	make_fake rmmod "$TMP/mod.log" ": > \"$TMP/proc-modules\""
	make_fake legacy "$TMP/legacy.log"
	make_fake wifi.sh "$TMP/wifi.log" "[ -e \"$TMP/run/omega-link.session\" ] && echo 'in a link' >> \"$TMP/wifi.log\""
}

run() {
	shift
	PATH="$TMP/bin:$PATH" \
		AGS_MODULES="$TMP/modules" AGS_NET_SYS="$TMP/net" AGS_RUN="$TMP/run" \
		AGS_CTRL_DIR="$TMP/ctrl" AGS_PROC_MODULES="$TMP/proc-modules" \
		AGS_WPA_SUPPLICANT="$TMP/bin/wpa_supplicant" AGS_WPA_CLI="$TMP/bin/wpa_cli" \
		AGS_IP="$TMP/bin/ip" AGS_INSMOD="$TMP/bin/insmod" AGS_RMMOD="$TMP/bin/rmmod" \
		AGS_RADIO_RF="$TMP/rf" AGS_RADIO_SLOW="$TMP/slow" \
		AGS_RADIO_HOLD_S="${HOLD_S:-0}" AGS_RADIO_LONG_HOLD_S=0 \
		AGS_HOME_WIFI="$TMP/bin/wifi.sh" \
		AGS_LINK_WAIT_S="${WAIT_S:-1}" AGS_LINK_PIN_WAIT_S="${WAIT_S:-1}" \
		sh "$SCRIPT" "$@"
}

reset yes
run absent link host && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "host exited $rc"
grep -q 'ap_scan=2' "$TMP/run/omega-link-ap.conf" || fail "host AP scans before starting"
grep -q 'frequency=5745' "$TMP/run/omega-link-ap.conf" || fail "host AP not on 5745"
grep -q 'mode=2' "$TMP/run/omega-link-ap.conf" || fail "host config is not an AP"
grep -q 'addr add 10.42.0.1/24 dev wlan1' "$TMP/ip.log" || fail "host not addressed"
[ -f "$TMP/run/omega-link.session" ] || fail "host left no session mark"

reset yes
rmdir "$TMP/net/wlan1"
run absent link host && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "host without wlan1 exited $rc"
grep -q 'addr add 10.42.0.1/24 dev wlan0' "$TMP/ip.log" || fail "host without wlan1 did not fall back to wlan0"
grep -q -- '-i wlan0 -c .*omega-link-ap.conf' "$TMP/sup.log" || fail "the AP did not start on wlan0"
[ "$(cat "$TMP/run/omega-link.ap")" = wlan0 ] || fail "the AP interface was not remembered"
run absent link down >/dev/null
grep -q 'link set wlan0 down' "$TMP/ip.log" && fail "down took wlan0 down, which home Wi-Fi uses"
[ -e "$TMP/run/omega-link.ap" ] && fail "down left the AP mark"
grep -q 'addr flush dev wlan0' "$TMP/ip.log" || fail "down did not clear the AP off wlan0"

reset yes
rmdir "$TMP/net/wlan1"
run absent link warm && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "warm without wlan1 exited $rc, though the host can use wlan0"

reset yes
rmdir "$TMP/net/wlan1" "$TMP/net/wlan0"
run absent link host && rc=0 || rc=$?
[ "$rc" = 1 ] || fail "host with no radio at all exited $rc, want 1"

reset yes
export FAKE_STATE=SCANNING
run absent link host && rc=0 || rc=$?
unset FAKE_STATE
[ "$rc" = 1 ] || fail "dead AP exited $rc, want 1"
grep -q 'addr add' "$TMP/ip.log" 2>/dev/null && fail "dead AP was addressed"

reset yes
run absent link join && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "join exited $rc"
grep -q 'scan_freq=5745' "$TMP/run/omega-link-sta.conf" || fail "join not pinned"
grep -q 'addr add 10.42.0.2/24 dev wlan0' "$TMP/ip.log" || fail "join not addressed"

reset yes
export FAKE_STATE=SCANNING
run absent link join && rc=0 || rc=$?
unset FAKE_STATE
[ "$rc" = 3 ] || fail "join with no host exited $rc, want 3"
[ "$(grep -c -- '-i wlan0' "$TMP/sup.log")" = 2 ] || fail "join did not make two attempts"

reset yes
run absent link join >/dev/null
run absent link down && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "down exited $rc"
for f in omega-link-ap.conf omega-link-sta.conf omega-link.session; do
	[ -e "$TMP/run/$f" ] && fail "down left $f"
done

reset yes
run absent link host >/dev/null
[ "$(head -n 1 "$TMP/wifi.log")" = pause ] || fail "host did not pause home Wi-Fi first"
: > "$TMP/wifi.log"
run absent link join >/dev/null
grep -qx pause "$TMP/wifi.log" || fail "join did not pause home Wi-Fi"
: > "$TMP/wifi.log"
run absent link down >/dev/null
[ "$(tail -n 1 "$TMP/wifi.log")" = resume ] || fail "down did not hand home Wi-Fi back last"

reset yes
run absent link cool && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "cool exited $rc"
[ -e "$TMP/mod.log" ] && fail "cool touched the driver"

reset no
run absent link warm >/dev/null || true
[ -e "$TMP/mod.log" ] && fail "insmod on BaseOS"

reset yes
make_fake wpa_cli "$TMP/cli.log" 'sleep 0.3' 'echo "wpa_state=SCANNING"'
t0=$(date +%s)
run absent link join >/dev/null && rc=0 || rc=$?
t1=$(date +%s)
[ "$rc" = 3 ] || fail "slow join exited $rc, want 3"
[ $((t1 - t0)) -le 4 ] || fail "a 2 s join took $((t1 - t0)) s with a slow wpa_cli"

KO="$TMP/modules/8821cs.ko"
for role in host join; do
	reset yes
	run absent link "$role" >/dev/null
	printf '8821cs\n%s\n' "$KO rtw_power_mgnt=0 rtw_ips_mode=0" | cmp -s - "$TMP/mod.log" \
		|| fail "$role did not reload the driver with power saving off"
	run absent link "$role" >/dev/null
	[ "$(grep -c rtw_power_mgnt "$TMP/mod.log")" = 1 ] || fail "$role again reloaded the driver again"
	: > "$TMP/mod.log"
	run absent link down >/dev/null
	printf '8821cs\n%s\n' "$KO" | cmp -s - "$TMP/mod.log" \
		|| fail "down after $role did not put power saving back"
	[ -e "$TMP/run/omega-link.awake" ] && fail "down after $role left the power saving mark"
	[ -e "$TMP/run/omega-link.lock" ] && fail "down after $role left the lock"
	[ "$(tail -n 1 "$TMP/wifi.log")" = resume ] || fail "home Wi-Fi resumed before the driver was back"
done

reset yes
for verb in warm cool down; do
	run absent link "$verb" >/dev/null
done
[ -e "$TMP/mod.log" ] && fail "the driver was touched outside a link"

reset yes
rm "$KO"
run absent link join >/dev/null && rc=0 || rc=$?
[ "$rc" = 0 ] || fail "join without the 8821cs driver exited $rc"
[ -e "$TMP/mod.log" ] && fail "another radio's driver was touched"

# cancelled between unloading the driver and loading it: the lock's holder is gone
reset no
: > "$TMP/run/omega-link.awake"
mkdir "$TMP/run/omega-link.lock"
sh -c 'echo $$' > "$TMP/run/omega-link.lock/pid"
run absent link down >/dev/null
[ "$(cat "$TMP/mod.log")" = "$KO" ] || fail "down did not load the driver a cancelled link left out"
[ -e "$TMP/run/omega-link.awake" ] && fail "down after a cancelled link left the mark"

reset yes
run absent link host >/dev/null
: > "$TMP/mod.log"
HOLD_S=1 run absent link down >/dev/null &
one=$!
HOLD_S=1 run absent link down >/dev/null &
wait "$one" "$!"
printf '8821cs\n%s\n' "$KO" | cmp -s - "$TMP/mod.log" || fail "two downs at once both reloaded the driver"

reset yes
run absent link sideways 2>/dev/null && rc=0 || rc=$?
[ "$rc" = 2 ] || fail "bad verb exited $rc, want 2"

if [ "$FAILS" -eq 0 ]; then
	echo "omega-link: all passed"
else
	echo "omega-link: $FAILS failed"
	exit 1
fi
