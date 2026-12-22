# <img src="crates/lobo-gui/assets/lobo-gui.svg" alt="Lobo icon" width="32" height="32" align="absmiddle" /> lobo

A minimalist, DCSS-inspired ASCII implementation of **Lobo** (designed by James Ernest for the **Vines** deck, formerly known as Postas), featuring a shared Rust rule engine (`lobo-core`), a `ratatui` TUI (`lobo-tui`), and a `gpui` GUI (`lobo-gui`).

**Play online:** [nirvam42.itch.io/lobo](https://nirvam42.itch.io/lobo)

## Workspace Layout

- `crates/lobo-core`: Pure rule engine, Postas deck with 5 cosmetic ASCII suits (`@ # $ % &`), difficulty levels (`easy` A–8, `normal` A–9, `hard` A–10), deterministic seeded RNG, auto-inferred move validation, in-round undo, shared input/form controller, and abstract storage backend (`FileStorage` for XDG JSON ledger + single-slot quick save).
- `crates/lobo-tui`: Terminal interface built with `ratatui` + `crossterm`.
- `crates/lobo-gui`: Native desktop (`gpui_platform_linux`) **and** WebAssembly (`gpui_platform_web`, WebGPU/WebGL2) interface sharing one `LoboView`. Browser builds persist stats and quick saves in `window.localStorage` (`lobo.ledger.v1`, `lobo.quicksave.v1`), use `assets/lobo-gui.svg` as the app icon/favicon, and bundle `JetBrains Mono NL` (SIL OFL-1.1).
- `packaging/`: Desktop entry (`lobo-gui.desktop`) and Arch Linux `PKGBUILD` (`lobo`).

## Rules Summary

- **Deck**: 5 cosmetic ASCII suits (`@`, `#`, `$`, `%`, `&`) across ranks `A` (1) through `8` (Easy, 40 cards), `9` (Normal, 45 cards), or `10` (Hard, default, 50 cards). Suits have no gameplay effect. The top card is kept face-up.
- **Carryover**: The deck carries over across up to 3 rounds, reshuffling before a round if fewer than 9 cards remain or after 3 rounds. If exhausted mid-round, the discard pile (excluding active hands) is reshuffled into the draw pile.
- **Actions** (auto-inferred from selected cards):
  - **Perfect**: 1 HAND `==` 1 WOLF → discard both, draw 1 to HAND.
  - **Sum**: 2+ HAND sum `==` 1 WOLF → discard all, draw 1 to HAND.
  - **Split**: 1 HAND `==` 2+ WOLF sum → discard all, deal 1 to WOLF.
  - **Over**: 1 HAND `>` 1 WOLF → discard both, deal `(HAND - WOLF)` cards to WOLF.
  - **Fold**: End the round voluntarily (or forced when no legal moves exist).
- **Win & Scoring**: Consequence draws resolve **before** checking victory (so only `Perfect` or `Sum` can empty the Wolf's hand and win, and your drawn card counts toward your score). Race to the configured target score (default **100**).

## Controls (TUI & GUI)

| Key | Action |
| --- | --- |
| `F1` | Open **New Game** panel (difficulty, target score, deterministic/random seed) |
| `F2` / `F3` | Quick save / quick restore (single slot, instant, shared across TUI & GUI) |
| `q w e r` | Toggle cards in your **HAND** |
| `1-9`, `0`, `a-m` | Toggle cards in the **WOLF** row |
| `Enter` / `Space` | Commit valid move, or advance to next round / new match |
| `Esc` / `Backspace` | Clear card selection / close overlay |
| `f` | Stage fold for current round (confirm with `Enter` / `Space`) |
| `u` | Undo last move (within current round) |
| `c` | Toggle card tracker / discard counts (off by default) |
| `l` | Toggle persistent ledger & stats (`$XDG_DATA_HOME/lobo/ledger.json`) |
| `?` | Toggle rules & keybind help |
| `Q` / `Ctrl+C` | Quit |

In `lobo-gui`, cards, action labels, and the `F1` New Game options are also clickable with the mouse.

## Build & Run

```bash
make test       # Run full workspace test suite
make lint       # Run native clippy with -D warnings
make lint-web   # Run wasm32 clippy with -D warnings
make run-tui    # Launch the ratatui TUI
make run-gui    # Launch the native gpui GUI
make build      # Build native release binaries
make build-web  # Build static WebAssembly bundle into crates/lobo-gui/dist/
make serve-web  # Serve Web UI locally at http://127.0.0.1:8080
make licenses   # Regenerate THIRD_PARTY_LICENSES.html via cargo-about
```

### Arch Linux (`PKGBUILD`)

```bash
cd packaging && makepkg -si
```

Installs `lobo-tui`, `lobo-gui`, `lobo-gui.desktop`, and the scalable icon (`lobo-gui.svg`).

## Credits & License

- **Game Design & Official Rules**: *Lobo* was designed by James Ernest for the **Vines** deck (formerly known as the Postas deck) from **Crab Fragment Labs**. You can read the official PDF rules for Lobo and explore other Vines games on the [official Vines homepage](https://crabfragmentlabs.com/vines). If you enjoy the game, please support the original creators by picking up a physical Vines deck or supporting Crab Fragment Labs. This project is an unofficial, independent open-source implementation and is not affiliated with or endorsed by James Ernest or Crab Fragment Labs.
- **Source Code**: Licensed under the [MIT License](LICENSE).
- **Bundled Fonts**: `crates/lobo-gui/assets/fonts/JetBrainsMonoNL-*.ttf` are distributed under the [SIL Open Font License 1.1](crates/lobo-gui/assets/fonts/OFL.txt).
- **Third-Party Crates**: Attribution and license texts for all Rust dependencies are listed in [THIRD_PARTY_LICENSES.html](THIRD_PARTY_LICENSES.html) (generated with `cargo-about`).

