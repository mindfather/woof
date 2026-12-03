# Contributing

## Prerequisites

- Stable Rust with `rustfmt` and `clippy`. Rust 1.81 is the minimum supported
  version for the core library; install that toolchain to run the MSRV checks
  from [CI](.github/workflows/ci.yml).
- The `thumbv7em-none-eabi` target for stable Rust. Install it with
  `rustup target add thumbv7em-none-eabi --toolchain stable`.
- Node.js 24 and pnpm 12 for the workbench frontend. From the web directory,
  Corepack can use the `packageManager` pin in the [web manifest][web].
  If you install pnpm directly, use that pin.

## Making a change

- In a bug report, describe the expected and actual behavior and include a
  minimal reproduction with toolchain versions. Report security issues
  privately as described in [SECURITY.md](SECURITY.md).
- Keep each PR focused. Explain the problem, the behavior that changes, and
  how you verified it. Include a screenshot for visible workbench changes.
- Keep the core crate compatible with `no_std + alloc`. Keep `tracing` as its
  sole direct runtime dependency. When adding or changing a state transition,
  cover its accepted and rejected cases in the relevant model test.
- Use two-space indentation and keep source lines within 80 columns. Follow
  [rustfmt.toml](rustfmt.toml), [.editorconfig](.editorconfig), and the
  frontend's Prettier configuration. Wrap Markdown prose at 80 columns.

## Verification

Run `scripts/check.sh` from your checkout. `scripts/check.sh --help` lists the
individual checks for changes that affect only part of the workspace. CI also
checks the minimum Rust version and runs the dependency policy in
[`deny.toml`](deny.toml).

By submitting a contribution, you agree to license it under the repository's
[BSD 3-Clause License](LICENSE).

[web]: crates/woof-workbench/web/package.json
