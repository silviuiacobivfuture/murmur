#!/usr/bin/env bash
# Runs the local quality gate. CI runs this same script, one step per job.
# Usage: check.sh [lines] [fmt] [clippy] [test]. Without arguments, all of them.
# test_screens and test_rest are the two halves of test. test_screens_1 and test_screens_2
# are the two halves of test_screens.
# The steps are called by name at the end, which shellcheck cannot see.
# shellcheck disable=SC2317,SC2329
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

readonly MAX_LINES=400

check_lines() {
  local failed=0 file lines
  while IFS= read -r -d '' file; do
    lines=$(wc -l < "$file")
    if (( lines > MAX_LINES )); then
      echo "error: $file has $lines lines (limit $MAX_LINES)" >&2
      failed=1
    fi
  done < <(find . \( -name target -o -name .git -o -name .claude \) -prune -o \
    -type f \( -name '*.rs' -o -name '*.sh' -o -name '*.ps1' \) -print0)
  return "$failed"
}

check_fmt() {
  # One crate for each process: a single one would use one core for all of them.
  printf '%s\n' crates/* | xargs -P 6 -I{} cargo fmt --manifest-path {}/Cargo.toml -- --check
}

# Clippy and tests use separate target directories so neither waits for the
# other's build lock.
check_clippy() {
  CARGO_TARGET_DIR=target/clippy cargo clippy --quiet --workspace \
    --all-targets --locked --jobs "$jobs" -- -D warnings
}

check_test() {
  CARGO_TARGET_DIR=target/test cargo test --quiet --locked \
    --no-fail-fast --jobs "$jobs" "${@:---workspace}"
}

# The two halves of `test`, for computers that are slow. A new crate is in the second one.
screens=(murmur murmur-desktop murmur-web murmur-window)
check_test_screens() { check_test "${screens[@]/#/--package=}"; }
# By the first letter of the file, so that a new one is in one of them. Each goes on after
# a failure, so that all of them are shown.
check_test_screens_1() {
  local failed=0
  check_test --package=murmur --package=murmur-desktop --package=murmur-web || failed=1
  check_test --package=murmur-window --lib --test '[!n-z]*' || failed=1
  return "$failed"
}
check_test_screens_2() { check_test --package=murmur-window --test '[n-z]*'; }
check_test_rest() { check_test --workspace "${screens[@]/#/--exclude=}"; }

steps=("$@")
(( $# > 0 )) || steps=(lines fmt clippy test)
for step in "${steps[@]}"; do
  case "$step" in
    lines | fmt | clippy | test | test_screens | test_screens_1 | test_screens_2 | test_rest) ;;
    *) echo "error: unknown step '$step'; use lines, fmt, clippy, test, test_screens, test_screens_1, test_screens_2 or test_rest" >&2; exit 2 ;;
  esac
done

# Steps run at once, so they share the cores.
# A shared computer shows all its cores, but the job has only a part of them.
# MURMUR_CHECK_CORES says how many, for the compiler and for the tests.
cores=${MURMUR_CHECK_CORES:-}
if [[ -n $cores ]]; then
  export RUST_TEST_THREADS=$cores
else
  cores=$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo "${NUMBER_OF_PROCESSORS:-2}")
fi
jobs=$cores
(( ${#steps[@]} == 1 )) || jobs=$(( (cores + 1) / 2 ))

pids=()
for step in "${steps[@]}"; do
  "check_$step" &
  pids+=("$!")
done

failed=0
for index in "${!steps[@]}"; do
  if ! wait "${pids[$index]}"; then
    echo "error: the '${steps[$index]}' check failed" >&2
    failed=1
  fi
done
exit "$failed"
