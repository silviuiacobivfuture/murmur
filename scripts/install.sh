#!/bin/sh
# Installs murmur on Linux or macOS. The releases page shows the command:
#   curl -fsSL <address of this file> | sh
#
# Settings, as environment variables:
#   MURMUR_VERSION   a version such as 0.2.0 [default: the latest]
#   MURMUR_BIN       the folder for the program [default: ~/.local/bin]
#   MURMUR_NO_SETUP  set to 1 to only install, without starting setup
#
# It needs no root and changes nothing outside that folder. Setup, which it
# starts at the end, asks before it changes anything else.
#
# The download comes over HTTPS and must match its published checksum. If
# minisign is installed, the signature of the checksums is checked as well.
set -eu

# The release fills in these two lines. Without a key, no signature is checked.
REPOSITORY=silviuiacobivfuture/murmur
PUBLIC_KEY=RWSyy94YEqK7ZaHuxy2W7BIJSAz7RujQVS2+YPm9JLaWyKiNJDVbXKbM
BASE=${MURMUR_BASE_URL:-https://github.com/$REPOSITORY/releases}

fail() {
  printf 'error[%s]: %s\n  why: %s\n  fix: %s\n' "$1" "$2" "$3" "$4" >&2
  exit 1
}

# Colours only where a person looks at them. Words say the same without them.
bold=''
good=''
plain=''
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ]; then
  bold=$(printf '\033[1m')
  good=$(printf '\033[32m')
  plain=$(printf '\033[0m')
fi

done_with() {
  echo "$good✓$plain $1"
}

has() {
  command -v "$1" >/dev/null 2>&1
}

check_address() {
  case $BASE in
    https://* | file://*) ;;
    *) fail install.address "$BASE is not a safe address" \
      "murmur is only downloaded over HTTPS" "use an address that starts with https://" ;;
  esac
}

find_target() {
  system=$(uname -s)
  machine=$(uname -m)
  case $machine in
    x86_64 | amd64) machine=x86_64 ;;
    aarch64 | arm64) machine=aarch64 ;;
    *) fail install.processor "murmur has no build for this processor" \
      "it is $machine; builds exist for x86_64 and arm64" "build murmur from source" ;;
  esac
  case $system in
    Linux)
      # Alpine and others use a C library that the program cannot run on.
      if ! getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
        fail install.libc "this Linux system does not use glibc" \
          "the ready-made program needs glibc 2.35 or newer" "build murmur from source"
      fi
      glibc=$(getconf GNU_LIBC_VERSION | sed 's/^glibc //')
      major=${glibc%%.*}
      minor=${glibc#*.}
      minor=${minor%%.*}
      if [ "$major" -lt 2 ] || { [ "$major" -eq 2 ] && [ "$minor" -lt 35 ]; }; then
        fail install.libc_old "this system is too old for the ready-made program" \
          "it has glibc $glibc, and 2.35 or newer is needed" \
          "update the system, or build murmur from source"
      fi
      target=$machine-unknown-linux-gnu
      ;;
    Darwin)
      # A terminal running under Rosetta reports the wrong processor.
      if [ "$machine" = x86_64 ] && [ "$(sysctl -n sysctl.proc_translated 2>/dev/null || true)" = 1 ]; then
        machine=aarch64
      fi
      target=$machine-apple-darwin
      ;;
    *) fail install.system "this installer is for Linux and macOS" \
      "this system is $system" "on Windows, run install.ps1 in PowerShell" ;;
  esac
}

check_tools() {
  has tar || fail install.tool "tar is missing" "it unpacks the download" "install tar"
  if has curl; then
    download='curl -fsSL --proto =https,file --retry 3 --connect-timeout 15 -o'
  elif has wget; then
    download='wget -q --tries=3 --timeout=15 -O'
  else
    fail install.tool "curl and wget are both missing" "one of them fetches murmur" "install curl"
  fi
  if has sha256sum; then
    sum='sha256sum'
  elif has shasum; then
    sum='shasum -a 256'
  else
    fail install.tool "sha256sum and shasum are both missing" \
      "a download that cannot be checked is not installed" "install coreutils"
  fi
}

get() {
  # Splitting $download into words is intended.
  # shellcheck disable=SC2086
  $download "$folder/$1" "$from/$1" || fail install.download "$1 could not be downloaded" \
    "it was requested from $from" "check the connection and the version, then try again"
}

# Without minisign or a key this proves nothing more than HTTPS does, and the
# last message says so.
check_signature() {
  signature=
  if [ -z "$PUBLIC_KEY" ] || ! has minisign; then
    return
  fi
  get SHA256SUMS.minisig
  signed=$(minisign -VQ -P "$PUBLIC_KEY" -m "$folder/SHA256SUMS" \
    -x "$folder/SHA256SUMS.minisig" 2>/dev/null) || fail install.signature \
    "the release is not signed by murmur's key, so nothing was installed" \
    "minisign refused the signature" "try again later, and report it if it repeats"
  case $signed in
    "murmur v${MURMUR_VERSION#v}") ;;
    "murmur v"*) [ -z "$MURMUR_VERSION" ] || fail install.version \
      "murmur ${MURMUR_VERSION#v} was requested, but the download is ${signed#murmur v}" \
      "the signature belongs to another release" "try again later, and report it if it repeats" ;;
    *) fail install.signature "the signature does not belong to a murmur release" \
      "it was made for something else" "try again later, and report it if it repeats" ;;
  esac
  signature=yes
}

check_download() {
  expected=$(awk -v name="$archive" '$2 == name { print $1 }' "$folder/SHA256SUMS")
  actual=$($sum "$folder/$archive" | awk '{ print $1 }')
  if [ -z "$expected" ] || [ "$expected" != "$actual" ]; then
    fail install.checksum "the download is damaged, so nothing was installed" \
      "its checksum is not the published one" "run the installer again"
  fi
}

# Offers to put the folder on the PATH, so that `murmur` works in new terminals.
add_to_path() {
  line="export PATH=\"$bin:\$PATH\""
  case ${SHELL:-} in
    */zsh) startup=${ZDOTDIR:-$HOME}/.zshrc ;;
    */bash) if [ "$(uname -s)" = Darwin ]; then startup=$HOME/.bash_profile; else startup=$HOME/.bashrc; fi ;;
    *) startup= ;;
  esac
  echo "Your terminal does not know the folder $bin yet, so it would not find \`murmur\`."
  if [ -n "$startup" ] && [ "${MURMUR_NO_SETUP:-}" != 1 ] && (: </dev/tty) 2>/dev/null; then
    printf 'Add it to %s? [Y/n] ' "$startup"
    read -r answer </dev/tty || answer=n
    case $answer in
      '' | y | Y | yes)
        if printf '\n# Added by the murmur installer\n%s\n' "$line" >>"$startup"; then
          done_with "Added. \`murmur\` works in every terminal you open from now on."
          return
        fi
        ;;
    esac
  fi
  echo "  Add this line to your shell's startup file, then open a new terminal:"
  echo "    $line"
}

main() {
  MURMUR_VERSION=${MURMUR_VERSION:-}
  check_address
  find_target
  check_tools
  bin=${MURMUR_BIN:-$HOME/.local/bin}
  if [ -n "$MURMUR_VERSION" ]; then
    from=$BASE/download/v${MURMUR_VERSION#v}
  else
    from=$BASE/latest/download
  fi
  archive=murmur-$target.tar.gz

  mkdir -p "$bin" || fail install.folder "$bin could not be created" \
    "its parent folder may belong to another user" "set MURMUR_BIN to a folder of yours"
  # Beside the target, so that the last step is a rename and cannot half finish.
  folder=$(mktemp -d "$bin/.murmur-install.XXXXXX") || fail install.folder \
    "$bin is not writable" "it may belong to another user" "set MURMUR_BIN to a folder of yours"
  trap 'rm -rf "$folder"' EXIT
  trap 'exit 130' INT TERM

  echo "${bold}Installing murmur$plain"
  echo "Downloading it for $target ..."
  get SHA256SUMS
  check_signature
  get "$archive"
  check_download
  program=$folder/murmur-$target/murmur
  if ! tar -xzf "$folder/$archive" -C "$folder" "murmur-$target/murmur" ||
    [ ! -f "$program" ] || [ -L "$program" ]; then
    fail install.archive "the download could not be unpacked" \
      "it has no usable program, or the disk is full" "check the free space, then try again"
  fi
  version=$("$program" --version 2>/dev/null) || fail install.run \
    "the program does not run on this system" "it was downloaded and checked, but did not start" \
    "report this, with the output of: uname -a"
  # Moving onto a folder would put the program inside it.
  if [ -d "$bin/murmur" ] || ! mv -f "$program" "$bin/murmur"; then
    fail install.folder "$bin/murmur could not be replaced" \
      "it is a folder, or belongs to another user" "remove it, or set MURMUR_BIN to another folder"
  fi
  rm -rf "$folder"
  if [ -n "$signature" ]; then
    done_with "Its signature and checksum are correct."
  else
    done_with "Its checksum is correct. The signature was not checked."
  fi

  done_with "Installed $version as $bin/murmur"

  case :$PATH: in
    *":$bin:"*) ;;
    *)
      echo
      add_to_path
      ;;
  esac

  # The script itself comes through standard input, so ask on the terminal.
  # Setup also says how to install Tailscale if it is missing.
  if [ "${MURMUR_NO_SETUP:-}" != 1 ] && (: </dev/tty) 2>/dev/null; then
    echo
    "$bin/murmur" setup </dev/tty || {
      echo
      echo "murmur is installed, but not set up yet. To go on, type: murmur setup"
    }
  else
    echo
    echo "Next, in a terminal: ${bold}murmur setup$plain"
  fi
}

# Everything is in functions, so a download that stops halfway runs nothing.
main
