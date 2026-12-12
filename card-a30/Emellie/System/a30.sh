#!/bin/sh
# Emellie Slot as the Miyoo A30's whole system, started by .tmp_update/updater: the handheld
# made ready as spruceOS made it (its device_init, tina-stock/A30.sh), then Emellie Slot, again
# whenever it leaves. One that cannot stay up hands the card back to spruceOS, while it is there.
SD=/mnt/SDCARD
export OMEGA_ROOT="$SD/Emellie"
SYS="$OMEGA_ROOT/System"
LOG="$OMEGA_ROOT/a30.log"
# every thread allocates from the one heap, as on the H700 (launch_frontend.sh)
export MALLOC_ARENA_MAX=1
# spruceOS's libstdc++, newer than the stock one: its armhf cores (gambatte) need GLIBCXX_3.4.29
export LD_LIBRARY_PATH="$SYS/a30/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

log() { echo "$(date '+%H:%M:%S') $*" >> "$LOG"; }

: > "$LOG"
log "boot"

# the stock launcher, which would otherwise kill this script, and its USB file sharing
killall -9 main 2>/dev/null
killall MtpDaemon 2>/dev/null
# the face buttons in the order the keys are read
echo L,L2,R,R2,X,A,B,Y > /sys/module/gpio_keys_polled/parameters/button_config

# the CPU as spruceOS's performance mode (A30.cfg): all four cores, held at 1.344 GHz
CPU=/sys/devices/system/cpu
log "cpu was $(cat $CPU/cpu0/cpufreq/scaling_governor) $(cat $CPU/cpu0/cpufreq/scaling_cur_freq) kHz, cores $(cat $CPU/online)"
for c in 1 2 3; do echo 1 > $CPU/cpu$c/online; done
echo performance > $CPU/cpu0/cpufreq/scaling_governor
echo 1344000 > $CPU/cpu0/cpufreq/scaling_max_freq
echo 1344000 > $CPU/cpu0/cpufreq/scaling_min_freq
log "cpu now $(cat $CPU/cpu0/cpufreq/scaling_cur_freq) kHz, cores $(cat $CPU/online)"

# the codec: its DAC inputs on (sleep leaves them off) and the softvol all the way, Emellie Slot
# turning its own volume in its sound
amixer -q cset name='DACL Mixer AIF1DA0L Switch' on
amixer -q cset name='DACR Mixer AIF1DA0R Switch' on
amixer -q set 'Soft Volume Master' 255

# the stick: joypad builds MIYOO Pad1 out of the keys (event3), joystickinput reads the stick off
# its UART, calibrated by the stock firmware's /config/joypad.config, onto that pad's axes
"$SYS/a30/joypad" /dev/input/event3 &
sleep 0.3
"$SYS/a30/joystickinput" /dev/ttyS0 /config/joypad.config -axis /dev/input/event4 \
	-key /dev/input/event3 &

fails=0
while :; do
	started=$(date +%s)
	"$SYS/emellie-slot" > "$OMEGA_ROOT/emellie-slot.log" 2>&1
	status=$?
	log "emellie-slot left, status $status"
	if [ $(($(date +%s) - started)) -lt 10 ]; then
		fails=$((fails + 1))
	else
		fails=0
	fi
	if [ "$fails" -ge 3 ] && [ -f "$SD/.tmp_update/updater.spruce" ]; then
		log "three quick falls, back to spruceOS"
		killall joystickinput joypad 2>/dev/null
		exec sh "$SD/.tmp_update/updater.spruce"
	fi
	sleep 1
done
