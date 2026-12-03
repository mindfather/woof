#!/bin/sh
set -eu

cd "$(dirname "$0")/.."

usage() {
  printf '%s\n' 'Usage: scripts/check.sh [fmt|width|core|nostd|examples|' \
    '                         workbench|web|all] (default: all)'
}

fmt() {
  cargo +stable fmt --all -- --check
}

width() (
  files=$(mktemp)
  trap 'rm -f "$files"' EXIT
  git ls-files -z -co --exclude-standard -- \
    '*.rs' '*.js' '*.svelte' '*.css' '*.html' '*.toml' '*.yml' '*.yaml' \
    '*.sh' '*.json' ':(exclude,glob)**/pnpm-lock.yaml' \
    ':(exclude,glob)**/Cargo.lock' >"$files"
  xargs -0 sh -c '
    for file do
      shift
      if [ -f "./$file" ]; then
        set -- "$@" "./$file"
      fi
    done
    [ "$#" -eq 0 ] && exit 0
    # Count code points: in the C locale every awk sees bytes, so drop
    # UTF-8 continuation bytes before measuring.
    LC_ALL=C awk '\''
      {
        line = $0
        gsub(/[\200-\277]/, "", line)
      }
      length(line) > 80 {
        printf "%s:%d: %d columns\n", substr(FILENAME, 3), FNR, length(line)
        failed = 1
      }
      END { exit failed }
    '\'' "$@"
  ' width <"$files"
)

core() {
  cargo +stable clippy --locked -p woof --all-targets -- -D warnings
  cargo +stable clippy --locked -p woof --all-targets --all-features -- \
    -D warnings
  cargo +stable test --locked -p woof --release --all-targets --all-features
  cargo +stable test --locked -p woof --doc
  RUSTDOCFLAGS='-D warnings' cargo +stable doc --locked -p woof --no-deps
}

nostd() {
  target=thumbv7em-none-eabi
  if ! rustup target list --installed --toolchain stable | grep -qx "$target";
  then
    printf 'Missing Rust target: %s\n' "$target" >&2
    printf 'Install it with: rustup target add %s --toolchain stable\n' \
      "$target" >&2
    exit 1
  fi
  cargo +stable clippy --locked -p woof --all-targets --no-default-features -- \
    -D warnings
  cargo +stable test --locked -p woof --release --all-targets \
    --no-default-features
  cargo +stable test --locked -p woof --doc --no-default-features
  RUSTDOCFLAGS='-D warnings' cargo +stable doc --locked -p woof --no-deps \
    --no-default-features
  cargo +stable check --locked -p woof --lib --no-default-features \
    --target "$target"
}

examples() {
  for path in examples/*.rs; do
    name=${path##*/}
    name=${name%.rs}
    cargo +stable run --locked -p woof --example "$name"
    cargo +stable run --locked -p woof --example "$name" --no-default-features
  done
}

workbench() {
  cargo +stable clippy --locked -p woof-workbench --all-targets -- -D warnings
  cargo +stable test --locked -p woof-workbench
}

web() (
  cd crates/woof-workbench/web
  pnpm install --frozen-lockfile
  pnpm run check
  pnpm run format:check
  pnpm run test
  pnpm run build
)

if [ "$#" -gt 1 ]; then
  usage >&2
  exit 2
fi

case ${1-all} in
  fmt|width|core|nostd|examples|workbench|web) "$1" ;;
  all)
    fmt
    width
    core
    nostd
    examples
    workbench
    web
    ;;
  -h|--help) usage ;;
  *) usage >&2; exit 2 ;;
esac
