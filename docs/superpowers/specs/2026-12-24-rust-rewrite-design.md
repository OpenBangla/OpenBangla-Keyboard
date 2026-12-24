# Rust rewrite design

Date: 2026-12-24

## Intent

Create a fork of OpenBangla Keyboard that implements the Linux Bengali input
method in Rust. The fork may diverge from the upstream branch, but it must keep
the existing GPL-3.0 license and the licenses and notices of its dependencies.
The typing engine must use `riti` from <https://github.com/OpenBangla/riti> as a
Cargo Git dependency.

## Current state

- The application is C++11 with a Qt 5 frontend and an iBus engine.
- CMake builds the applications and CPack creates distro packages.
- `src/engine/riti` is a Git submodule, currently pinned to
  `1d0dd1cc6cb78bda64219116ef71a63329d627a3`, and is not initialized in this
  checkout.
- The C++ engine adapts iBus events to the `riti` C ABI. The Rust typing engine
  itself already exists in `riti`.
- CI builds on Ubuntu with GCC and Clang. Release builds use Ubuntu, Debian, and
  Fedora containers and produce DEB, RPM, and (when enabled) Arch packages.
- There is no Cargo package in this repository yet.

## Goals

1. Replace the C++ engine and Qt frontend with Rust implementations.
2. Provide a root Cargo package that supports `cargo build`, `cargo test`, and
   `cargo install --path .` on Linux. Cargo will install the two applications
   and a companion `openbangla-keyboard-install` helper. Running that helper
   completes a usable installation by installing the data files, iBus component
   XML, desktop file, and icons, using elevated privileges when required.
3. Use `riti` directly through Cargo, without compiling the C++ submodule or
   linking its C ABI.
4. Preserve the existing user-facing features: Avro Phonetic, fixed layouts,
   dictionary and autocorrect suggestions, preview/candidate windows, layout
   viewing and import, typing automation, settings, and update checks.
5. Preserve the installed binary names, data files, icons, iBus component XML,
   desktop file, package names, and version metadata.
6. Keep GitHub Actions as the cross-distro build and release check. Adapt the
   existing workflows to build the Rust code and packages rather than removing
   them.

## Non-goals

- Adding Windows, macOS, or Fcitx support.
- Changing the existing layout, dictionary, autocorrect, or settings formats.
- Changing the project license or dependency licenses.
- Treating a successful compile as proof of interactive iBus correctness;
  desktop input testing is still required.

## Constraints

- Linux and iBus are the target platform.
- The project remains GPL-3.0; `riti` remains MPL-2.0. Retain copyright and
  license notices when moving code or data.
- Use a Rust version compatible with the selected `riti` revision. Current
  `riti` declares Rust 1.75 or newer; CI must not assume an old distro Rust
  package is sufficient.
- Commit `Cargo.lock` and use locked builds in CI and releases.
- Preserve existing settings keys and XDG data locations so users do not lose
  layouts, autocorrect entries, or candidate selections.
- Preserve the legacy migration from `~/.OpenBangla-Keyboard`, including old
  layout conversion and the existing completion setting.
- Keep the existing distro package artifacts and release workflow inputs.

## Approaches

### Incremental hybrid port

Add Rust modules while retaining the C++ frontend and engine adapter. This is
the lowest-risk migration, but it does not satisfy the selected full-rewrite
goal and leaves two build systems and two implementations to maintain.

### Rust iBus engine only

Replace only the iBus adapter and leave Qt and shared C++ code in place. This
provides a useful early milestone, but it is not a full rewrite and leaves the
GUI and settings migration unresolved.

### Full Rust rewrite (selected)

Replace both applications with Rust binaries and use Cargo as the primary build.
This gives one implementation and one dependency system, but requires careful
feature-by-feature migration and compatibility testing. CMake/CPack may remain
as packaging helpers; they must not compile C++ code.

## Proposed architecture

Use one root Cargo package with a library and two binaries so that Cargo
installation works directly from the repository:

- `src/lib.rs`: shared settings, paths, layout handling, conversion, and engine
  state.
- `src/bin/ibus-openbangla.rs`: the iBus executable.
- `src/bin/openbangla-gui.rs`: the desktop frontend executable.
- `src/bin/openbangla-keyboard-install.rs`: the companion installation helper.
- `src/install.rs`: data, iBus XML, desktop file, and icon installation logic;
  embed the data files and templates with `include_bytes!`/`include_str!` so the
  installed helper does not need the source checkout.
- `src/ibus/`: a small, audited FFI layer for the system iBus/GLib libraries,
  with safe Rust wrappers around callbacks and key events.
- `src/ui/`: GTK-based frontend code.
- `tests/`: unit and integration tests for pure logic and compatibility.

The Rust engine will call `riti`’s public Rust API (`riti::config::Config`,
`riti::context::RitiContext`, and `riti::suggestion::Suggestion`) rather than its
generated C header. The iBus adapter will own key
mapping, modifier handling, preedit/candidate updates, commit/reset behavior,
and session lifecycle. Pure key-mapping and state-transition logic will be
separate from FFI so it can be tested without a running desktop.

The proposed frontend toolkit is GTK 3 through Rust bindings, because GTK 3 is
available across the existing distro matrix and keeps the desktop integration
close to the current Linux environment. This is a design choice to approve, not
a requirement stated by the user. The frontend will be ported feature by
feature: settings and layout selection first, then layout viewing/import,
autocorrect editing, and finally update/single-instance behavior.

## `riti` dependency

Use the current `riti` repository as a Git dependency and commit the resolved
revision in `Cargo.lock`:

```toml
riti = { git = "https://github.com/OpenBangla/riti", branch = "master" }
```

The old submodule revision is not a suitable direct Rust dependency because its
crate only emits a `staticlib`; the current revision exposes a Rust library as
well. Before deleting the submodule, compare the old and new typing behavior
and data requirements. Any intentional `riti` upgrade must be a separate,
tested change rather than an invisible part of the rewrite.

## Build and packaging

1. Add the Cargo package, lockfile, and Rust tests.
2. Build both binaries with `cargo build --release --locked`.
3. Keep the existing data installation layout and binary names. The companion
   installer will reproduce the current data installation for Cargo users;
   CPack will use the same installation logic or an equivalent manifest.
4. Adapt CI to run formatting, tests, and a locked release build.
5. Adapt `tools/build.sh` and the release matrix to use the same Cargo build,
   then create DEB/RPM/Arch packages with the existing package metadata.
6. Remove C++ compilation and the `riti` submodule only after Cargo builds and
   package parity are confirmed. CMake/CPack may remain for packaging; the final
   build must not require a C++ compiler.
7. Document the two-step Cargo installation (`cargo install --path .`, then
   `openbangla-keyboard-install`) and the system libraries needed for iBus and
   the selected GUI toolkit in both README files.

## Verification and delivery

- Run `cargo fmt --check`, `cargo test --workspace`, and
  `cargo build --release --locked` locally where dependencies permit.
- Run the existing GitHub Actions distro builds and inspect their package
  artifacts.
- Add tests for settings defaults, XDG paths, key mapping, layout parsing,
  conversion, and engine session transitions.
- Perform an interactive iBus smoke test before claiming feature parity.
- Keep changes scoped to the rewrite and do not perform branch or remote
  operations without explicit instruction.

## Resolved design decisions

- Use GTK 3 through Rust bindings for the frontend.
- Use the current `riti` master revision through Cargo and lock its revision;
  test compatibility before removing the old submodule.
- Preserve migration from `~/.OpenBangla-Keyboard`, including old layout
  conversion and autocorrect/candidate-selection files.
- Use a companion `openbangla-keyboard-install` helper to complete Cargo
  installations with data and desktop integration files.
- Retain CMake/CPack for packaging only; no C++ compilation is allowed in the
  final build.
