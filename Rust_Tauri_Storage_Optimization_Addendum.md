# Rust and Tauri storage plan addendum

## First pilot — ce-desktop-tools on Windows

The 2026-12-19 inventory points to development builds. Start with cache growth before changing release settings or adding a compiler cache.

| Existing path under `src-tauri/target` | Logical GiB | What to check |
| --- | ---: | --- |
| `debug` | 53.09 | Total for this profile |
| ↳ `debug/incremental` | 31.32 | 59% of debug bytes, first priority |
| ↳ `debug/deps` | 16.56 | Compare dependency debug settings |
| ↳ `debug/build` | 2.19 | Check repeated build script outputs |
| `release` | 4.98 | Includes a 90 MiB bundle directory |

These are sums of file lengths before cleanup, skipping reparse points. Child rows are included in their parent. Hard links may count more than once. The two profiles totaled about 58.1 GiB logically.

### Cleanup result — 2026-12-19

Cargo 1.99.1 resolved both output directories to `src-tauri/target`. After a matching dry run, `cargo clean --profile dev --offline --locked` from `src-tauri` removed 20,996 files (53.1 GiB logical). Free space on C: rose from 74.55 to 112.48 GiB, a **37.93 GiB net increase**. Other Rust processes were active, so the volume delta is approximate. Unique allocated bytes were not measured separately.

The debug directory was absent afterward. SHA-256 hashes matched for all 38 release bundle files, including 18 installers and their signatures. No configuration changed. The next dev build will recreate the cache. The trials below remain unmeasured.

### Diagnose growth before changing defaults

1. The incremental tree contains 57 top-level directories, including 22 for the app library and 20 for the executable. Multiple directories alone do not prove anything is stale. Record size and last write time per directory before and after a normal dev session, check and test. Compare toolchain, target triple, features, profile, compiler flags and working directory across editor, tasks and agents. Align unintended differences while preserving required variants.
2. If space is tight, prioritize an approved cleanup of an idle workspace before creating another artifact tree. Keep enough free space for the peak rebuild and retained outputs. In this project the registered **Cargo Clean** task runs unrestricted `cargo clean` from `src-tauri`. It can remove release bundles too. For a development-only review, run `cargo clean --profile dev --dry-run` from `src-tauri` after confirming local flag support. Check both resolved directories, active tasks, editor builds and installer backups. Stop at the preview until separate cleanup authorization. Avoid deleting individual incremental sessions by age.
3. Establish a fresh baseline with unchanged settings. Compare equally fresh trials on the same commit and toolchain, using one scratch location at a time. Measure a cold build, a no-change build, the median of three equivalent small Rust edits and the full dev/check/test cycle. Record peak disk use, final allocated GiB and elapsed seconds. Repeat after a week of normal use to capture regrowth.
4. Try only `[profile.dev.package."*"] debug = false` first, then try line tables for workspace code if acceptable. Keep the normal incremental default. If incremental data still dominates, benchmark `CARGO_INCREMENTAL=0` for a short-lived process running a one-off job. Keep active development incremental unless the measured tradeoff warrants a change. Restore the previous environment and profile before the next trial. Changing flags can create more artifacts.
5. Review `src-tauri/Cargo.toml` separately. The debug static library alone measures 1,696 MiB logically. The crate emits `staticlib`, `cdylib` and `rlib`. Only trial an `rlib`-only desktop build after checking native and mobile consumers, Tauri tooling and supported packaging workflows. Keep all formats until compatibility is verified. Release already sets `strip = true` and `panic = "abort"`.

### Keep the pilot reversible

- Prefer a temporary workspace-local profile change before editing Cargo home. Run metadata from the same working directory as each build. Record the workspace root, target directory and build directory where reported. Check effective configuration and actual writes if metadata omits the latter. Cargo discovers configuration from the invocation directory and ancestors. A manifest argument alone does not switch directories.
- Keep final outputs in place. Windows build and publish scripts expect `src-tauri/target/release/bundle/nsis`. macOS and Linux scripts expect target-specific release folders. The dev feedback server and Rust code use `src-tauri/target/ce-desktop-tools-dev.json`. Check **Run Dev Hidden** or reuse an active dev task and verify feedback connectivity. Reserve packaging tests for an authorized release.
- If moving intermediates, map each checkout to its cache path and record the old location. Check for duplicate trees after moves or renames. Roll back by restoring the saved configuration and environment, verifying paths and repeating the same checks. Review abandoned paths separately for approved cleanup.
- Set a per-workspace storage budget from the measured steady state. Review the largest increases weekly and flag inactive workspaces for human review. Never schedule unattended deletion based on age alone.

## Changes to the cross-project plan

- **Phase 1** — Append `| Select-Object Name` to the environment inventory. Inspect only the specific path and flag values needed locally. A broad dump can expose registry tokens. Use `cargo metadata --locked --no-deps --format-version 1` from the crate directory when a lockfile exists. Investigate a lockfile error before continuing.
- **Phases 2–3** — Omit both global `incremental = true` examples. The dev profile already enables incremental compilation for eligible local crates. A global override can affect release builds too. Test isolated build directories separately from symbol changes so the savings can be attributed correctly.
- **Phases 5–6** — Benchmark compression only on an isolated idle pilot cache. Keep separate totals for reclaimed disk space after cleanup and steady-state savings after rebuilding.
- **Phase 9** — Trial sccache with the existing incremental settings first. Compare hit rates and total bytes across the compiler cache and all workspace directories before considering broader changes. Prefer process-scoped settings during the pilot.

## Measurement log

| Trial | Peak allocated GiB | End allocated GiB | Cold seconds | No-change seconds | Median edit seconds | Day 7 GiB |
| --- | --- | --- | --- | --- | --- | --- |
| Fresh defaults | — | — | — | — | — | — |
| Dependency symbols off | — | — | — | — | — | — |
| Add workspace line tables | — | — | — | — | — | — |
| Optional one-off job without incremental | — | — | — | — | — | — |

Dashes indicate unmeasured values. Keep a change only if it saves allocated space under the same workload and preserves required debugging and acceptable edit times.

See [Cargo profiles](https://doc.rust-lang.org/cargo/reference/profiles.html), [configuration and discovery](https://doc.rust-lang.org/cargo/reference/config.html), and [cargo clean](https://doc.rust-lang.org/cargo/commands/cargo-clean.html).
