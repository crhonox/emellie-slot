#!/bin/sh
# Installs Emellie Slot for the user who runs it, on an x86_64 Linux PC. No root needed.
#
#   sh install.sh [--card DIR]   install or update; DIR holds the games and saves, ~/Emellie Slot
#                                unless one was given before
#   sh install.sh --new-cores    the same, with the cores fetched again
#   sh install.sh --uninstall    remove the program; the card's folder is never touched
#   sh install.sh --cores DIR    only fetch the cores DIR lacks (the taskfile's desktop:cores)
#
# Beside the emellie-slot program, as in the release's package, it installs that one; alone, it
# fetches the latest release. The cores are always the libretro buildbot's nightlies.
set -eu

REPO=crhonox/emellie-slot
PACKAGE=emellie-slot-linux-x86_64.tar.gz
BUILDBOT=https://buildbot.libretro.com/nightly/linux/x86_64/latest
LIBS="mgba gpsp snes9x mednafen_supafaust pcsx_rearmed mednafen_psx gambatte picodrive
genesis_plus_gx fceumm nestopia"

die() {
  echo "install.sh: $*" >&2
  exit 1
}

need() {
  command -v "$1" >/dev/null 2>&1 || die "it needs $1: install it with your distribution's packages"
}

usage() {
  echo "usage: install.sh [--card DIR] [--new-cores] | --uninstall | --cores DIR" >&2
  exit 2
}

# One path as a single word of sh
quoted() {
  printf "'"
  printf %s "$1" | sed "s/'/'\\\\''/g"
  printf "'"
}

# The cores $1 lacks, or all of them when $2 is 1
fetch_cores() {
  need curl
  need unzip
  mkdir -p "$1"
  for lib in $LIBS; do
    so="${lib}_libretro.so"
    if [ -f "$1/$so" ] && [ "$2" != 1 ]; then continue; fi
    curl -fsSL --retry 2 -o "$tmp/$lib.zip" "$BUILDBOT/$so.zip" || die "could not fetch $so"
    unzip -o -q "$tmp/$lib.zip" "$so" -d "$tmp" || die "$so.zip is damaged"
    # x86-64 ELF: the magic, 64-bit, and machine 62
    magic="$(od -An -tx1 -N20 "$tmp/$so" | tr -d ' \n')"
    case "$magic" in
    7f454c4602*3e00) ;;
    *) die "$so is not an x86_64 library" ;;
    esac
    # a new file, as one in use cannot be written over
    install -m 644 "$tmp/$so" "$1/$so"
    echo "fetched $so"
  done
}

# All of it in a function, so a download cut short runs nothing
main() {
  card= new_cores=0 uninstall=0 cores_only=
  while [ $# -gt 0 ]; do
    case "$1" in
    --card)
      [ -n "${2:-}" ] || usage
      card="$2"
      shift
      ;;
    --cores)
      [ -n "${2:-}" ] || usage
      cores_only="$2"
      shift
      ;;
    --new-cores) new_cores=1 ;;
    --uninstall) uninstall=1 ;;
    *) usage ;;
    esac
    shift
  done

  [ "$(uname -s)-$(uname -m)" = Linux-x86_64 ] || die "it is for an x86_64 Linux PC"

  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  trap 'exit 1' HUP INT TERM

  if [ -n "$cores_only" ]; then
    fetch_cores "$cores_only" "$new_cores"
    exit 0
  fi

  [ "$(id -u)" != 0 ] || die "run it as yourself, not as root"
  data="${XDG_DATA_HOME:-$HOME/.local/share}"
  app="$data/emellie-slot"
  launcher="$HOME/.local/bin/emellie-slot"
  entry="$data/applications/emellie-slot.desktop"
  card_file="$app/card"

  if [ "$uninstall" = 1 ]; then
    [ -f "$card_file" ] || die "it is not installed"
    card="$(cat "$card_file")"
    rm -rf "$app/emellie-slot" "$app/vendor" "$app/licenses" "$card_file" "$launcher" "$entry"
    rmdir "$app" 2>/dev/null || true
    echo "Emellie Slot is removed. Your games and saves are still in $card"
    exit 0
  fi

  # a shortcut made by hand is somebody's own set-up, with its own card
  if [ -f "$entry" ] && [ ! -f "$card_file" ]; then
    die "$entry is not from this installer: move it away first"
  fi

  if [ -z "$card" ]; then
    if [ -f "$card_file" ]; then card="$(cat "$card_file")"; else card="$HOME/Emellie Slot"; fi
  fi
  case "$card" in
  /*) ;;
  *) card="$PWD/$card" ;;
  esac

  here=
  case "$0" in
  *install.sh) here="$(cd "$(dirname "$0")" && pwd)" ;;
  esac
  if [ -z "$here" ] || [ ! -f "$here/emellie-slot" ]; then
    need curl
    need tar
    need sha256sum
    url="https://github.com/$REPO/releases/latest/download/$PACKAGE"
    echo "Fetching the latest Emellie Slot..."
    curl -fL --retry 2 -o "$tmp/$PACKAGE" "$url" || die "could not fetch $url"
    curl -fsSL --retry 2 -o "$tmp/$PACKAGE.sha256" "$url.sha256" || die "could not fetch $url.sha256"
    (cd "$tmp" && sha256sum -c "$PACKAGE.sha256" >/dev/null) || die "$PACKAGE is damaged"
    tar -xzf "$tmp/$PACKAGE" -C "$tmp"
    here="$tmp/emellie-slot-linux-x86_64"
  fi

  # before anything is written: a missing library would only show as a window that never opens
  missing="$(ldd "$here/emellie-slot" 2>&1 | grep 'not found' || true)"
  [ -z "$missing" ] || die "this PC lacks what Emellie Slot runs on:
$missing"

  fetch_cores "$app/vendor" "$new_cores"
  install -D -m 755 "$here/emellie-slot" "$app/emellie-slot"
  if [ -d "$here/licenses" ]; then
    mkdir -p "$app/licenses"
    cp -R "$here/licenses/." "$app/licenses/"
  fi

  mkdir -p "$card" "$(dirname "$launcher")" "$(dirname "$entry")"
  "$app/emellie-slot" --init-root "$card"
  printf '%s\n' "$card" >"$card_file"

  cat >"$tmp/launcher" <<END
#!/bin/sh
# Made by Emellie Slot's install.sh, which writes it again at every update
export OMEGA_ROOT=$(quoted "$card")
exec $(quoted "$app/emellie-slot") "\$@"
END
  install -m 755 "$tmp/launcher" "$launcher"

  cat >"$tmp/entry" <<END
[Desktop Entry]
Type=Application
Name=Emellie Slot
Comment=Retro games on a shelf of carts and discs
Exec="$launcher"
Icon=applications-games
Terminal=false
Categories=Game;Emulator;
END
  install -m 644 "$tmp/entry" "$entry"

  echo
  echo "Emellie Slot is installed: open it from the applications menu, or run $launcher"
  echo "Games go in $card/Games, a folder for each system; a PlayStation BIOS in $card/BIOS"
}

main "$@"
