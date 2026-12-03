# Contributing

`woof` is kept intentionally small, dependency-light, and explicit about its
invariants.

## Core Principles

- Keep the root `woof` crate `no_std + alloc` compatible with `tracing` as its
  sole direct runtime dependency.
- Preserve strict separation between structure validation, lifecycle rules,
  storage layouts, and host policy.
- Prefer direct, single-pass data structures and explicit state transitions over
  implicit state machines or unnecessary abstraction layers.

## Verification Checklist

Run the full local suite before opening a PR:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --release --all-targets --all-features
cargo test --locked --all-targets --no-default-features
cargo test --locked --doc
cargo doc --locked --no-deps
cargo tree --locked --no-default-features -e normal,features
cargo test --locked -p woof-workbench
node --test crates/woof-workbench/web/src/lib/markdown.test.js
pnpm --dir crates/woof-workbench/web build
```
