#!/bin/sh
# Makes the core packs Emellie Slot installs from Settings > About > UPDATE (core_update.rs): the
# cores already built in VENDOR, numbered by cores/pack.ini. See CORES.md.
#
#   pack.sh ini VENDOR LIB...                  System/cores.ini, to stdout
#   pack.sh build HANDHELD VENDOR OUT LIB...   OUT/emellie-cores-N-HANDHELD.zip and the
#                                              OUT/cores-HANDHELD.ini that names it
#   pack.sh sources VENDOR OUT                 OUT/emellie-cores-N-sources.zip
#
# HANDHELD is h700 or a30, and each LIB a core's libretro name (mednafen_supafaust). DSperate goes
# in as well where VENDOR has it.
set -eu

here="$(cd "$(dirname "$0")" && pwd)"
repo="${EMELLIE_UPDATE_REPO:-crhonox/emellie-slot}"

usage() {
	sed -n '5,8s/^# *//p' "$0" >&2
	exit 2
}

# KEY in cores/pack.ini
pinned() {
	value="$(sed -n "s/^$1 *= *//p" "$here/pack.ini")"
	[ -n "$value" ] || { echo "cores/pack.ini has no $1" >&2; exit 1; }
	echo "$value"
}

# The commit a build stamp names
commit() {
	[ -f "$1" ] || { echo "no build stamp at $1" >&2; exit 1; }
	sed -n 's/^commit=//p' "$1"
}

# The folder of cores/ the core LIB is built from
folder() {
	case "$1" in
	mednafen_supafaust) echo supafaust ;;
	*) echo "$1" ;;
	esac
}

ini() {
	vendor="$1"
	shift
	pack="$(pinned pack)"
	min_app="$(pinned min_app)"
	echo "# The cores in System/, written by cores/pack.sh: the pack they are, the oldest"
	echo "# Emellie Slot they run on and the commit each is built from."
	echo "pack = $pack"
	echo "min_app = $min_app"
	for lib in "$@"; do
		at="$(commit "$vendor/${lib}_libretro.so.meta")"
		echo "$lib = $at"
	done
	if [ -f "$vendor/dsperate" ]; then
		at="$(commit "$vendor/dsperate.meta")"
		echo "dsperate = $at"
	fi
}

# The patches of the core folder NAME, into the folder TO
patches() {
	for p in "$here/$1"/*.patch; do
		[ -f "$p" ] || continue
		cp "$p" "$2/$1-$(basename "$p")"
	done
}

# A folder of this run's own, gone when it ends
work="$(mktemp -d)"
trap 'rm -rf "${work:?}"' EXIT

build() {
	handheld="$1" vendor="$2" out="$3"
	shift 3
	pack="$(pinned pack)"
	min_app="$(pinned min_app)"
	name="emellie-cores-$pack-$handheld"
	system="$work/$name/System"
	licences="$system/licenses/cores"
	mkdir -p "$out" "$licences"

	for lib in "$@"; do
		cp "$vendor/${lib}_libretro.so" "$system/"
		cp "$vendor/${lib}_libretro.so.meta" "$licences/$lib.meta"
		patches "$(folder "$lib")" "$licences"
	done
	if [ -f "$vendor/dsperate" ]; then
		mkdir -p "$system/dsperate"
		cp "$vendor/dsperate" "$system/dsperate/dsperate"
		cp "$vendor/dsperate.meta" "$licences/dsperate.meta"
		patches dsperate "$licences"
	fi
	cp "$here/../licenses/"* "$licences/"
	cat >"$licences/SOURCE.txt" <<-TXT
		The source of these cores is emellie-cores-$pack-sources.zip, beside the pack itself at
		https://github.com/$repo/releases/tag/cores
		and mGBA's at the address in mgba.meta. Each .meta names the commit and the flags its core
		was built with, and each .patch here was applied to it.
	TXT
	ini "$vendor" "$@" >"$system/cores.ini"

	(cd "$work" && zip -q -r -X "$name.zip" "$name")
	{
		echo "# The newest core pack for this handheld (CORES.md)"
		echo "pack = $pack"
		echo "min_app = $min_app"
		echo "zip = $name.zip"
		echo "size = $(wc -c <"$work/$name.zip" | tr -d ' ')"
		echo "sha256 = $(sha256sum "$work/$name.zip" | cut -d' ' -f1)"
	} >"$out/cores-$handheld.ini"
	mv -f "$work/$name.zip" "$out/$name.zip"
	echo "core pack $pack for the $handheld at $out/$name.zip"
}

sources() {
	vendor="$1" out="$2"
	name="emellie-cores-$(pinned pack)-sources.zip"
	mkdir -p "$out"
	# archives already: stored, not squeezed again
	(cd "$vendor" && zip -q -0 -X "$work/$name" ./*-src.tar.gz)
	mv -f "$work/$name" "$out/$name"
	echo "the cores' source at $out/$name"
}

command="${1:-}"
[ $# -eq 0 ] || shift
case "$command" in
ini) [ $# -ge 2 ] || usage; ini "$@" ;;
build) [ $# -ge 4 ] || usage; build "$@" ;;
sources) [ $# -eq 2 ] || usage; sources "$@" ;;
*) usage ;;
esac
