#!/usr/bin/env bash
# Runs install.sh against a made-up release in a temporary home. It touches
# nothing outside that folder and needs no network. Usage: test-install.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

script=$PWD/scripts/install.sh
work=$(mktemp -d)
trap 'chmod -R u+w "$work"; rm -rf "$work"' EXIT
home=$work/home
site=$work/site
tools=$work/tools
failures=0

if command -v sha256sum >/dev/null; then sum=(sha256sum); else sum=(shasum -a 256); fi

report() {
  echo "FAILED: $1" >&2
  sed 's/^/  | /' "$work/output" >&2
  failures=$((failures + 1))
}

# The same choice as in install.sh, so that a wrong one there fails the test.
case $(uname -s) in
  Darwin) system=apple-darwin ;;
  *) system=unknown-linux-gnu ;;
esac
case $(uname -m) in
  arm64 | aarch64) target=aarch64-$system ;;
  *) target=x86_64-$system ;;
esac
archive=murmur-$target.tar.gz

# publish <version> [program text]: makes a release and marks it as the latest.
publish() {
  local folder=$site/download/v$1 staging=$work/staging
  rm -rf "$staging" "$site/latest"
  mkdir -p "$folder" "$staging/murmur-$target" "$site/latest"
  printf '%s\n' "${2:-#!/bin/sh
echo murmur $1}" > "$staging/murmur-$target/murmur"
  chmod +x "$staging/murmur-$target/murmur"
  tar -C "$staging" -czf "$folder/$archive" "murmur-$target"
  (cd "$folder" && "${sum[@]}" "$archive" > SHA256SUMS)
  cp -R "$folder" "$site/latest/download"
}

fresh() {
  chmod -R u+w "$home" 2>/dev/null || true
  rm -rf "$home" "$site"
  mkdir -p "$home"
  publish 0.3.0
}

# install [NAME=value ...]: runs $script through standard input, as people do.
# Without a terminal, setup is never started.
install() {
  env -i HOME="$home" PATH="$tools:/usr/local/bin:/usr/bin:/bin" MURMUR_NO_SETUP=1 \
    MURMUR_BASE_URL="file://$site" "$@" sh < "$script" > "$work/output" 2>&1
}

installed() {
  [[ $("$home/.local/bin/murmur" --version 2>/dev/null) == "murmur $1" ]]
}

says() {
  grep -qF -- "$1" "$work/output"
}

# Only the program may be left in its folder.
tidy() {
  [[ -z $(find "$home/.local/bin" -mindepth 1 ! -name murmur 2>/dev/null) ]]
}

# refuses <name> <code> [NAME=value ...]: must fail and keep the old version.
refuses() {
  local name=$1 code=$2
  shift 2
  if install "$@"; then report "$name: it succeeded"; return; fi
  says "error[$code]" || report "$name: expected $code"
  { says "  why: " && says "  fix: "; } || report "$name: incomplete error"
  if [[ -e $home/.local/bin/murmur ]]; then
    installed 0.2.0 || report "$name: the installed version changed"
  fi
  tidy || report "$name: files were left behind"
}

# A home that already has version 0.2.0, and a release 0.3.0.
with_old() {
  fresh
  mkdir -p "$home/.local/bin"
  printf '#!/bin/sh\necho murmur 0.2.0\n' > "$home/.local/bin/murmur"
  chmod +x "$home/.local/bin/murmur"
}

test_success() {
  fresh
  install || report "first install"
  installed 0.3.0 || report "first install: wrong version"
  says "does not know the folder" || report "PATH hint is missing"
  says "The signature was not checked." || report "the signature claim is wrong"
  tidy || report "first install: files were left behind"
  [[ -z $(find "$home" -mindepth 1 ! -path "$home/.local*") ]] || report "wrote elsewhere"

  with_old
  install PATH="$home/.local/bin:/usr/bin:/bin" || report "update"
  installed 0.3.0 || report "update: wrong version"
  ! says "does not know the folder" || report "needless PATH hint"

  fresh
  publish 0.1.0
  publish 0.3.0
  install MURMUR_VERSION=v0.1.0 || report "chosen version"
  installed 0.1.0 || report "chosen version: wrong version"
  install MURMUR_BIN="$home/my programs" || report "folder with a space"
  [[ -x "$home/my programs/murmur" ]] || report "MURMUR_BIN was ignored"
}

# Setup starts on a terminal, whether or not Tailscale is there.
test_setup() {
  fresh
  # shellcheck disable=SC2016
  publish 0.3.0 '#!/bin/sh
[ "$1" = setup ] && { [ -t 0 ] && echo "setup was started"; exit; }
echo murmur 0.3.0'
  install MURMUR_NO_SETUP=0 MURMUR_BIN="$home/bin" || report "setup: install"
  ! says "Tailscale" || report "setup: the installer talks about Tailscale"
  # Only this version of the command can run a program on a new terminal.
  if ! script --version 2>/dev/null | grep -q util-linux; then
    echo "note: starting setup on a terminal is not tested here"
    return
  fi
  local run="env -i HOME='$home' PATH='$tools:/usr/bin:/bin' MURMUR_BASE_URL='file://$site'"
  script -qec "$run sh < '$script'" "$work/output" >/dev/null </dev/null || report "setup"
  says "setup was started" || report "setup was not started on a terminal"
  script -qec "$run MURMUR_NO_SETUP=1 sh < '$script'" "$work/output" >/dev/null </dev/null
  says "Next, in a terminal: murmur setup" || report "MURMUR_NO_SETUP was ignored"
}

test_bad_downloads() {
  with_old
  echo x >> "$site/latest/download/$archive"
  refuses "changed archive" install.checksum
  with_old
  : > "$site/latest/download/SHA256SUMS"
  refuses "empty checksums" install.checksum
  with_old
  rm "$site/latest/download/$archive"
  refuses "missing archive" install.download
  with_old
  rm "$site/latest/download/SHA256SUMS"
  refuses "missing checksums" install.download
  refuses "missing version" install.download MURMUR_VERSION=9.9.9
  with_old
  publish 0.3.0 '#!/bin/sh
exit 1'
  refuses "program that does not run" install.run

  with_old
  local latest=$site/latest/download
  rm -rf "$work/staging/murmur-$target/murmur"
  ln -s /bin/sh "$work/staging/murmur-$target/murmur"
  tar -C "$work/staging" -czf "$latest/$archive" "murmur-$target"
  (cd "$latest" && "${sum[@]}" "$archive" > SHA256SUMS)
  refuses "link instead of a program" install.archive
}

test_places() {
  with_old
  refuses "plain http" install.address MURMUR_BASE_URL=http://example.com
  if [[ $(id -u) != 0 ]]; then
    chmod a-w "$home/.local/bin"
    refuses "unwritable folder" install.folder
    chmod u+w "$home/.local/bin"
    fresh
    chmod a-w "$home"
    refuses "unwritable home" install.folder
    chmod u+w "$home"
  fi
  fresh
  mkdir -p "$home/.local/bin/murmur"
  if install; then report "folder in the way: it succeeded"; fi
  says "error[install.folder]" || report "folder in the way: wrong error"
}

# A download of the script itself can stop anywhere.
test_truncated() {
  local whole=$script size cut
  size=$(wc -c < "$whole")
  script=$work/cut.sh
  fresh
  # Every 97th byte, and each of the last ones up to the call at the end.
  for cut in $(seq 1 97 "$size") $(seq $((size - 40)) $((size - 2))); do
    head -c "$cut" "$whole" > "$script"
    install || true
    if [[ -n $(ls -A "$home") ]]; then
      report "script cut after $cut of $size bytes changed something"
      break
    fi
  done
  script=$whole
}

# With the real minisign if it is there, and otherwise with a stand-in that
# only shows how install.sh reacts to its answers.
test_signature() {
  local whole=$script key latest=$site/latest/download
  mkdir -p "$tools"
  if command -v minisign >/dev/null; then
    # The installer runs with a short PATH, which may lack it.
    ln -s "$(command -v minisign)" "$tools/minisign"
    # Releases use an Ed25519 key, which newer versions only make with -E.
    minisign -G -E -W -f -p "$work/key.pub" -s "$work/key" >/dev/null 2>&1 ||
      minisign -G -W -f -p "$work/key.pub" -s "$work/key" >/dev/null
    key=$(tail -n 1 "$work/key.pub")
    sign() { minisign -S -s "$work/key" -m "$latest/SHA256SUMS" -t "$1" >/dev/null; }
  else
    echo "note: minisign is not installed, so a stand-in is used"
    key=RWtest
    cat > "$tools/minisign" <<'END'
#!/bin/sh
# Called as: -VQ -P <key> -m <file> -x <signature>
[ "$1 $2 $3 $4 $6" = "-VQ -P RWtest -m -x" ] || exit 2
[ "$(sed 1d "$7")" = "$(cat "$5")" ] || exit 1
sed -n 1p "$7"
END
    chmod +x "$tools/minisign"
    sign() { { echo "$1"; cat "$latest/SHA256SUMS"; } > "$latest/SHA256SUMS.minisig"; }
  fi
  script=$work/signed.sh
  sed "s|^PUBLIC_KEY=.*|PUBLIC_KEY=$key|" "$whole" > "$script"

  fresh
  sign "murmur v0.3.0"
  install || report "signed release"
  installed 0.3.0 || report "signed release: wrong version"
  says "Its signature and checksum are correct." || report "signed release: message"

  with_old
  refuses "missing signature" install.download
  sign "murmur v0.3.0"
  echo changed >> "$latest/SHA256SUMS"
  refuses "changed checksums" install.signature
  sign "something else"
  refuses "signature for something else" install.signature
  sign "murmur v0.1.0"
  cp "$latest"/SHA256SUMS* "$site/download/v0.3.0/"
  refuses "another version" install.version MURMUR_VERSION=0.3.0
  script=$whole
}

# These releases are not signed; test_signature sets a key of its own.
unsigned=$work/install.sh
sed "s|^PUBLIC_KEY=.*|PUBLIC_KEY=|" "$script" > "$unsigned"
script=$unsigned

for test in success setup bad_downloads places truncated signature; do
  "test_$test"
done
if ((failures > 0)); then
  echo "$failures checks failed" >&2
  exit 1
fi
echo "install.sh: all checks passed"
