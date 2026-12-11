#!/bin/sh
# Emellie Slot on the Miyoo A30, started from spruceOS's Apps. Its tree (System/, Games/,
# Config/) lives in /mnt/SDCARD/Emellie; the cores are spruceOS's own RetroArch ones.
. /mnt/SDCARD/spruce/scripts/helperFunctions.sh

export OMEGA_ROOT=/mnt/SDCARD/Emellie
export MALLOC_ARENA_MAX=1
# ponytail: input trace on while the A30's stick is worked out, Emellie/input-trace.log
export OMEGA_TRACE_INPUT=1
SYS="$OMEGA_ROOT/System"
CORES=/mnt/SDCARD/RetroArch/.retroarch/cores
BUTTONS=/mnt/SDCARD/spruce/scripts/buttons_watchdog.sh

[ -d "$SYS" ] || "$(dirname "$0")/emellie-slot" --init-root "$OMEGA_ROOT"
for core in mgba gpsp armgba snes9x gambatte mednafen_supafaust pcsx_rearmed picodrive genesis_plus_gx fceumm nestopia; do
	# FAT32: no symlinks, the core is copied
	[ -e "$SYS/${core}_libretro.so" ] || cp "$CORES/${core}_libretro.so" "$SYS/" 2>/dev/null
done

# Emellie Slot turns its own volume, in its sound: the codec's softvol is opened all the way,
# and spruceOS's volume keys (its buttons watchdog) let go of it meanwhile
softvol="$(amixer get 'Soft Volume Master' | sed -n 's/.*Front Left: *\([0-9]*\).*/\1/p')"
stop_running_watchdog "$BUTTONS"
amixer -q set 'Soft Volume Master' 255
# ponytail: while the A30's sound is worked out, Emellie/launch.log
LOG="$OMEGA_ROOT/launch.log"
{
	date
	echo "softvol was '$softvol'"
	type stop_running_watchdog
	pgrep -f buttons_watchdog.sh && echo "buttons watchdog still running" || echo "buttons watchdog stopped"
	amixer contents | grep -A2 -iE "soft volume|dac.*switch|headphone|speaker|lineout|spk"
} > "$LOG" 2>&1
( sleep 15; { echo "== 15 s in"; amixer get 'Soft Volume Master' | tail -2
	amixer contents | grep -A2 -iE "dac.*switch|spk|speaker"; } >> "$LOG" 2>&1 ) &
# the stick as a stick, on MIYOO Pad1, rather than as the d-pad's keys
killall -q -USR1 joystickinput

"$(dirname "$0")/emellie-slot" > "$OMEGA_ROOT/emellie-slot.log" 2>&1

{ echo "== at exit"; amixer get 'Soft Volume Master' | tail -2; } >> "$LOG" 2>&1
[ -n "$softvol" ] && amixer -q set 'Soft Volume Master' "$softvol"
"$BUTTONS" > /dev/null 2>&1 &
