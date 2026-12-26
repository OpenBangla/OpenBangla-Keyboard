# Rust Rewrite Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the C++ engine and Qt frontend with Rust applications that build and install through Cargo while preserving Bengali input behavior and distro packages.

**Architecture:** A root Cargo package provides shared settings/layout logic, an iBus binary, a GTK 3 frontend, and a companion installer. The engine calls the current `riti` Rust API; CMake/CPack remains only for packaging.

**Tech Stack:** Rust 1.75+, Cargo, `riti` from GitHub `master`, GTK 3 Rust bindings (`gtk = "0.18"`), iBus/GLib FFI, serde JSON, CPack.

**Spec:** `docs/superpowers/specs/2026-12-24-rust-rewrite-design.md`

## Global Constraints

- Target Linux and iBus only; do not add Windows, macOS, or Fcitx support.
- Keep GPL-3.0 for the project and MPL-2.0 for `riti`; retain notices.
- Use Rust 1.75 or newer and commit `Cargo.lock`; use locked CI builds.
- Preserve settings keys, XDG paths, data formats, binary names, package names, and version `2.0.0`.
- Preserve migration from `~/.OpenBangla-Keyboard`.
- `cargo install --path .` installs three binaries; `openbangla-keyboard-install` completes the data/desktop installation.
- Keep GitHub Actions distro builds and releases; no C++ compilation in the final build.

## Review Focus

- Legacy migration must not delete old data after a failed conversion: Task 2 tests `migration_preserves_source_on_error`.
- Invalid layout JSON must not overwrite an existing layout: Task 2 tests `invalid_layout_does_not_overwrite`.
- Key release, unknown keys, and AltGr must not create unintended input: Task 3 tests `key_release_and_altgr_are_handled`.
- The installed helper must work without the source checkout: Task 7 tests `installer_uses_embedded_data_with_destdir`.
- Package and release versions must remain `2.0.0`: Task 8 checks `version.txt`, `UPDATES.json`, and CPack metadata agree.

## Task 1: Cargo foundation, settings, and paths

**Files:**
- Create: `Cargo.toml`, `src/lib.rs`, `src/settings.rs`, `src/paths.rs`
- Create: minimal `src/bin/ibus-openbangla.rs`, `src/bin/openbangla-gui.rs`, and `src/bin/openbangla-keyboard-install.rs`
- Test: `tests/paths.rs`, `tests/settings.rs`

**Interfaces:**
- `Paths::system_data_dir() -> PathBuf`
- `Paths::user_data_dir() -> PathBuf`
- `Paths::ensure_user_dirs() -> io::Result<()>`
- `Settings::load() -> Settings`
- `Settings::save(&self) -> Result<(), SettingsError>`
- `Settings::to_riti_config(&self) -> Result<riti::config::Config, ConfigError>`

- [ ] **Step 1: Create a minimal `Cargo.toml` with the `riti` Git dependency and write failing path and settings tests.** Cover `XDG_DATA_HOME`, `HOME` fallback, default layout `Avro Phonetic`, and existing QSettings keys.
- [ ] **Step 2: Run `cargo test`.** Expected: FAIL because the modules do not exist.
- [ ] **Step 3: Implement the Cargo package and modules.** Generate `Cargo.lock` and implement only the interfaces above.
- [ ] **Step 4: Run `cargo test --locked` and `cargo build --locked`.** Expected: PASS.
- [ ] **Step 5: Commit.** Stage `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/settings.rs`, `src/paths.rs`, the three minimal binary files, and the two test files; commit `feat: add Rust cargo foundation`.

## Task 2: Layout, conversion, and legacy migration

**Files:**
- Create: `src/layout.rs`, `src/conversion.rs`, `src/migration.rs`
- Modify: `src/lib.rs`
- Test: `tests/layout.rs`, `tests/conversion.rs`, `tests/migration.rs`

**Interfaces:**
- `discover_layouts(system: &Path, user: &Path) -> io::Result<Vec<LayoutDesc>>`
- `convert_avro_v5(input: &Path, output_dir: &Path) -> Result<PathBuf, ConversionError>`
- `migrate_legacy(home: &Path, user: &Path, settings: &mut Settings) -> Result<MigrationReport, MigrationError>`

- [ ] **Step 1: Write failing tests.** Cover discovery of the six bundled layouts, Avro version-5 import, legacy file copying, old layout conversion, and `migration_preserves_source_on_error`.
- [ ] **Step 2: Run `cargo test`.** Expected: FAIL because the modules do not exist.
- [ ] **Step 3: Implement the pure Rust logic.** Use temporary directories in tests; never delete the legacy directory unless every migration step succeeds.
- [ ] **Step 4: Run `cargo test --locked`.** Expected: PASS, including `invalid_layout_does_not_overwrite`.
- [ ] **Step 5: Commit.** Stage `src/lib.rs`, the three source files, and `tests/layout.rs`, `tests/conversion.rs`, `tests/migration.rs`; commit `feat: port layout and migration logic`.

## Task 3: Rust engine and key mapping

**Files:**
- Create: `src/engine.rs`, `src/ibus/mod.rs`, `src/ibus/keycode.rs`
- Modify: `src/lib.rs`
- Test: `tests/engine.rs`, `tests/keycode.rs`

**Interfaces:**
- `map_key(keyval: u32) -> Option<u16>`
- `map_modifiers(state: u32, alt_gr: bool) -> Modifiers`
- `Engine::new(config: riti::config::Config) -> Engine`
- `Engine::handle_key(&mut self, keyval: u32, state: u32) -> KeyAction`
- `Engine::commit(&mut self) -> Option<String>`
- `Engine::reset(&mut self)`

- [ ] **Step 1: Write failing tests.** Assert `0x061` maps to `VC_A`, `0x041` maps to `VC_A_SHIFT`, unknown keys return `None`, and `key_release_and_altgr_are_handled`.
- [ ] **Step 2: Run `cargo test`.** Expected: FAIL because the modules do not exist.
- [ ] **Step 3: Implement key mapping and the riti-backed engine.** Port Backspace, Enter, Space, arrows, Tab, modifiers, commit, and reset behavior from `src/engine/ibus/main.cpp`.
- [ ] **Step 4: Add an integration test using `avro_phonetic`.** Type H, E, L, P and assert the upstream fixture suggestion `["হেল্প", "🆘"]`; adjust only if the locked `riti` revision proves different behavior.
- [ ] **Step 5: Run `cargo test --locked`.** Expected: PASS.
- [ ] **Step 6: Commit.** Stage `src/lib.rs`, `src/engine.rs`, `src/ibus/mod.rs`, `src/ibus/keycode.rs`, `tests/engine.rs`, and `tests/keycode.rs`; commit `feat: port Rust input engine`.

## Task 4: iBus executable

**Files:**
- Create: `src/ibus/ffi.rs`, `src/bin/ibus-openbangla.rs`
- Modify: `src/ibus/mod.rs`, `src/lib.rs`

**Interfaces:**
- Safe Rust wrappers for the iBus/GLib functions used by the engine.
- `run_ibus_engine() -> Result<(), IbusError>`

- [ ] **Step 1: Implement the FFI boundary.** Use `extern "C"` callbacks and keep all unsafe code in `src/ibus/ffi.rs`.
- [ ] **Step 2: Connect the engine to iBus.** Preserve preedit, auxiliary text, candidate table, focus-out, candidate-click, and `--ibus` behavior.
- [ ] **Step 3: Build the binary.** Run `cargo build --bin ibus-openbangla --locked`; expected: PASS where iBus development libraries are installed, otherwise record the CI dependency failure.
- [ ] **Step 4: Commit.** Stage `src/ibus/ffi.rs`, `src/ibus/mod.rs`, `src/bin/ibus-openbangla.rs`, and `src/lib.rs`; commit `feat: add Rust iBus engine`.

## Task 5: GTK settings and layout frontend

**Files:**
- Create: `src/ui/mod.rs`, `src/ui/top_bar.rs`, `src/ui/settings_dialog.rs`, `src/ui/layout_viewer.rs`, `src/bin/openbangla-gui.rs`
- Modify: `src/lib.rs`, `Cargo.toml`

**Interfaces:**
- `run_gui() -> Result<(), UiError>`

- [ ] **Step 1: Implement the GTK top bar and settings dialog.** Wire existing settings keys and window positions.
- [ ] **Step 2: Implement layout selection and viewing.** Use `discover_layouts` and preserve system/user layout precedence.
- [ ] **Step 3: Build the frontend.** Run `cargo build --bin openbangla-gui --locked`; expected: PASS where GTK 3 development libraries are installed.
- [ ] **Step 4: Commit.** Stage `src/ui/mod.rs`, `src/ui/top_bar.rs`, `src/ui/settings_dialog.rs`, `src/ui/layout_viewer.rs`, `src/bin/openbangla-gui.rs`, `src/lib.rs`, and `Cargo.toml`; commit `feat: add Rust GTK settings frontend`.

## Task 6: GTK dialogs and application behavior

**Files:**
- Create: `src/ui/autocorrect_dialog.rs`, `src/ui/about_dialog.rs`, `src/ui/layout_import.rs`, `src/ui/updater.rs`, `src/ui/single_instance.rs`
- Modify: `src/ui/top_bar.rs`, `src/bin/openbangla-gui.rs`

- [ ] **Step 1: Add Avro layout import and autocorrect editing.** Reuse Task 2 conversion logic and existing JSON formats.
- [ ] **Step 2: Add about, update-check, and single-instance behavior.** Preserve the existing update URL and single-instance name `com.openbangla.keyboard`.
- [ ] **Step 3: Run legacy migration at startup.** Call `migrate_legacy` only when `previous_user_data_remains` is true.
- [ ] **Step 4: Run `cargo test --locked` and build `openbangla-gui`.** Expected: PASS.
- [ ] **Step 5: Commit.** Stage the five new UI files and the modified `src/ui/top_bar.rs` and `src/bin/openbangla-gui.rs`; commit `feat: complete Rust frontend features`.

## Task 7: Companion Cargo installer

**Files:**
- Create: `src/install.rs`, `src/bin/openbangla-keyboard-install.rs`
- Test: `tests/install.rs`
- Modify: `src/lib.rs`, `Cargo.toml`

**Interfaces:**
- `InstallOptions { prefix: PathBuf, destdir: Option<PathBuf> }`
- `install(options: &InstallOptions) -> Result<(), InstallError>` rejects an
  untrusted `destdir` before writing.
- `install_trusted(options: &InstallOptions) -> Result<(), InstallError>` is the
  explicit caller-serialized destination entry point.
- CLI: `openbangla-keyboard-install [--prefix /usr] [--trusted-destdir DIR]`;
  plain `--destdir` is rejected with guidance to use the trusted form only
  under the caller's serialization contract.

- [ ] **Step 1: Write a failing `installer_uses_embedded_data_with_destdir` test.** Use a temporary destination and assert data, icons, iBus XML, and desktop file contents.
- [ ] **Step 2: Implement embedded installation.** Use `include_bytes!`/`include_str!` for `data/` and substitute version `2.0.0` and the selected prefix in templates.
- [ ] **Step 3: Run `cargo test --locked`.** Expected: PASS.
- [ ] **Step 4: Verify Cargo installation.** Install into a temporary `CARGO_INSTALL_ROOT`, run the helper with `--trusted-destdir` under the caller's serialization contract, and verify the files; expected: PASS.
- [ ] **Step 5: Commit.** Stage `src/install.rs`, `src/bin/openbangla-keyboard-install.rs`, `tests/install.rs`, `src/lib.rs`, and `Cargo.toml`; commit `feat: add Cargo installation helper`.

## Task 8: Distro packaging, workflows, and documentation

**Files:**
- Modify: `CMakeLists.txt`, `tools/build.sh`, `tools/install.sh`, `tools/PKGBUILD.stub`, `.github/workflows/ci.yml`, `.github/workflows/release.yml`, `README.adoc`, `README.bn.adoc`
- Create: `cmake/install.cmake`

- [ ] **Step 1: Make CMake packaging-only.** Remove C++ subdirectories and compiler/Qt/Rust discovery; install Cargo-built binaries and data through `cmake/install.cmake`; replace Qt package dependencies with the GTK 3 dependencies.
- [ ] **Step 2: Adapt builds.** Run `cargo build --release --locked` before CPack; install a compatible Rust toolchain in containers when distro packages are too old; update `tools/install.sh` version and distro assumptions to match the DEB/RPM release matrix. The PKGBUILD stub is inactive and is not an official release path.
- [ ] **Step 3: Adapt CI and releases.** Keep the existing distro matrix and artifact names; run formatting, tests, and locked builds; stop recursive submodule checkout when the submodule is removed.
- [ ] **Step 4: Update both READMEs.** Document `cargo install --path .`, the companion installer command, GTK/iBus system dependencies, and distro packages.
- [ ] **Step 5: Verify.** Run `cargo fmt --check`, `cargo test --workspace --locked`, `cargo build --release --locked`, and `bash -n tools/build.sh`; check that `version.txt`, `UPDATES.json`, and CPack metadata all say `2.0.0`.
- [ ] **Step 6: Commit.** Stage `CMakeLists.txt`, `cmake/install.cmake`, `tools/build.sh`, `tools/install.sh`, `tools/PKGBUILD.stub`, both workflow files, and both README files; commit `ci: build Rust rewrite for distro packages`.

## Task 9: Remove the C++ implementation and submodule

**Files:**
- Delete after compatibility review: `src/frontend/`, `src/shared/`, `src/engine/`, `.gitmodules`
- Delete obsolete Rust CMake modules: `cmake/CMakeRustInformation.cmake`, `cmake/CMakeDetermineRustCompiler.cmake`, `cmake/CMakeTestRustCompiler.cmake`, `cmake/CMakeRustCompiler.cmake.in`, `cmake/FindRust.cmake`, `cmake/CargoLink.cmake`

- [ ] **Step 1: Confirm Cargo builds, installer tests, and distro workflow results pass.** Do not delete the old implementation before this gate.
- [ ] **Step 2: Remove the listed C++ sources, submodule, and obsolete CMake modules.** Keep packaging-only CMake files.
- [ ] **Step 3: Run final verification.** Run `cargo fmt --check`, `cargo test --workspace --locked`, and `cargo build --release --locked`; expected: PASS.
- [ ] **Step 4: Commit.** Stage the specific deletions and commit `refactor: remove C++ implementation`.

## Final verification

- Run all local checks that the installed system libraries permit.
- If the distro workflows have not run, ask before pushing; do not claim their results without build output. Inspect DEB/RPM artifacts when available. Arch Linux release packages are not produced.
- Perform an interactive iBus smoke test before claiming feature parity.
- Do not push or perform branch operations without explicit instruction.
