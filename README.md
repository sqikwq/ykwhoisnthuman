# ykwhoisnthuman

Terminalowy roguelike w Rust (`ratatui` + `crossterm`), mroczne fantasy / loch.

## Status

Ukończone etapy M0–M7: szkielet projektu, layout Preset A, mapa z FOV i kamerą,
walka z AI, przedmioty i ekwipunek, umiejętności, perki i statusy, meta-progresja
(insighty, rekordy, drzewko ulepszeń, raport śmierci) oraz zawartość i balans:
biomy, vaulty (prefabrykaty z lootem i strażnikami), bossy/minibossy z bestiariuszem
słabości, przeklęte przedmioty, zegar zagłady (presja czasowa na piętrze) i sweep
1000 seedów na headlesowym bocie. Następny etap to M8 — polish i wydanie.
Stan: 354 testów (+1 ignorowany sweep balansu), CI zielone
(`fmt`, `clippy -D warnings`, `build`, `test`).

## Szybki start

```bash
cargo build
cargo run                     # uruchomienie lub wznowienie zapisu (seed 0)
cargo run -- --seed 123       # deterministyczna próba
cargo run -- --new            # ignoruje istniejący zapis
cargo run -- --save-dir PATH  # nadpisuje katalog zapisu
```

## Sterowanie (skrót)

| Klawisz | Akcja |
|---|---|
| `h` `j` `k` `l` / strzałki, `y` `u` `b` `n` | ruch |
| `.` lub `5` | czekanie |
| `g` | podniesienie przedmiotu |
| `i` | ekwipunek (overlay) |
| `m` | ulepszenia meta (overlay) |
| `v` | bestiariusz (overlay) |
| `b` / `p` / `a` / `r` | w overlayu: zdejmij broń/pancerz/akcesorium/pierścień |
| `>` | schody |
| `Tab`, `1` / `2` / `3` | zakładki sidebara |
| `F1` | overlay debug |
| `q` / `Esc` | wyjście |

Pełna tabela, w tym obsługa overlaya ekwipunku, overlaya ulepszeń meta i restart po śmierci: `HANDOFF.md`, sekcja 5.

## Dokumentacja

- `HANDOFF.md` — aktualny stan projektu, architektura, plan M7 i zasady pracy.
- `roadmap.md` — etapy M0–M8, kryteria akceptacji i Changelog.
- `AGENTS.md` — zasady dla agentów i konwencje repozytorium.

## Wymagania

- Rust **1.88.0** (wersja przypięta w `rust-toolchain.toml`, komponenty `rustfmt` i `clippy`).
- Terminal o rozmiarze co najmniej **100×30**; poniżej wyświetlany jest komunikat.

## Zapis gry

`save.json` (żywa próba) i `profile.json` (trwały profil) leżą w katalogu wybieranym
kolejno przez `--save-dir`, `YKW_SAVE_DIR`, `XDG_DATA_HOME`, `$HOME/.local/share`,
a w ostateczności w bieżącym katalogu. Zapis jest atomowy; śmierć kasuje `save.json`
(permadeath), ale zostawia `profile.json`.
