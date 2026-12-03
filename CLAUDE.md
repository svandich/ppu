# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

`ppu` (Ping Pong URLs) is a Rust CLI/TUI tool that acts as a Linux default browser / URI-scheme
handler. The desktop environment invokes `ppu <url>`; ppu matches the URL against a user-defined,
ordered list of glob rules (`~/.config/ppu/config.toml`) and execs the first matching rule's
command, falling back to a configured default browser if nothing matches.

## Commands

```sh
cargo build --release --locked   # build (used by install.sh and PKGBUILD)
cargo run -- edit                 # launch the rule-editor TUI (alias: `cargo run -- gui`)
cargo run -- <url>               # simulate a dispatch, e.g. cargo run -- 'steam://run/440'
cargo test                       # run tests (matcher.rs has the only test module currently)
cargo test matches_first_enabled_rule   # run a single test by name
```

Dev install/uninstall for the current user (builds release, installs to `~/.local/bin` and
`~/.local/share/applications`): `./install.sh`, `./uninstall.sh` (`--purge` also deletes the
saved config). Arch package build: `makepkg -si` (uses `PKGBUILD` at repo root).

## Architecture

Small binary crate, one module per concern, wired together in `src/main.rs` via `clap`:

- `main.rs` — CLI parsing (`edit` — aliased as `gui` for backwards compatibility — `import`,
  `export`, `register-scheme` subcommands, or a bare `<url>` positional arg). With no subcommand
  and no URL, opens the TUI.
- `config.rs` — `Config` (a `default: DefaultAction` plus `rules: Vec<Rule>`), loaded from/saved
  to `~/.config/ppu/config.toml` (path via `dirs::config_dir()`). On first run with no config
  file present, seeds it from `config/config.toml` (bundled via `include_str!` at compile time —
  that file is both the shipped default and the dev fixture, keep them in sync). `import`/`export`
  operate on arbitrary paths and are used by both the CLI subcommands and the TUI.
- `matcher.rs` — `find_action(config, url)`: walks `config.rules` top-to-bottom, skips disabled
  rules, and returns the first rule whose `pattern` matches the whole URL/URI — as a glob (via the
  `glob` crate) by default, or as a regex anchored as `^(?:pattern)$` when the rule has
  `regex = true` (serialized only when true, so glob-only configs are unchanged on save); a rule
  with an invalid pattern is skipped with a stderr warning rather than erroring.
  Falls back to `config.default`. This is the one module with unit tests.
- `action.rs` — `Action { command, args }::execute()`: substitutes `%u` in `args` with the URL (or
  appends the URL if no `%u` placeholder is present), then `Command::spawn()`s it. This is what
  actually launches the target browser/app.
- `xdg.rs` — shells out to `xdg-mime` to register `packaging/ppu.desktop` as the handler for an
  arbitrary URI scheme (`register_scheme`, e.g. `steam`).
- `tui.rs` — `ratatui`/`crossterm` terminal app (`App`) for editing the default action and rule
  list (add/reorder/remove rows) via modal `Form` popups, triggering import/export, and calling
  into `xdg.rs`. Rule/default-action fields are edited as plain strings (args stored as a single
  space-separated string, split via `string_to_args`/joined via `args_to_string` — no shell
  quoting support). Every state-changing key (`save()` call sites in `App::handle_key` and
  `App::submit_form`) writes `Config::save()` immediately — there is no separate "save" step.
  Chosen over the previous `eframe`/`egui` GUI specifically to cut compile times: `egui` pulled in
  `wgpu`/`winit`/`naga`/`ash`/`resvg` (~480 crates total, 13+ minute clean release builds);
  `ratatui`/`crossterm` avoid all of that.

Data flow for a real dispatch: `main.rs` → `Config::load()` → `matcher::find_action()` →
`Action::execute()`. The TUI is a separate code path that edits/saves the same `Config` but never
goes through the matcher.

`packaging/ppu.desktop` and `packaging/ppu-config.desktop` are the two `.desktop` entries
installed system-wide (main handler invoked as `ppu %u`, and a settings entry invoked as
`ppu edit` with `Terminal=true` since it's a TUI); both must keep pointing at binary name `ppu`
and stay consistent with what `xdg.rs`'s `DESKTOP_FILE` constant expects.
