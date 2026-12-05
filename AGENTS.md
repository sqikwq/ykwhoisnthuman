# Zasady dla agentów — ykwhoisnthuman

Ten plik obowiązuje każdego agenta (i człowieka) pracującego w tym repozytorium.

## Obowiązkowa aktualizacja dokumentacji

Po **każdym** update — nowej funkcji, poprawce, refaktorze, zmianie konfiguracji — wykonaj:

1. **`roadmap.md`**
   - zaznacz ukończone zadania (`[ ]` → `[x]`), dopisz datę przy etapie,
   - zaktualizuj pole `Aktualny etap`,
   - dopisz wpis w tabeli `Changelog` (data, etap, krótki opis),
   - nie usuwaj ukończonych pozycji.

2. **`AGENTS.md`** (ten plik)
   - zaktualizuj go, gdy zmieniają się: komendy, struktura katalogów, konwencje,
     stack, sposób uruchamiania/testowania lub proces pracy,
   - nie duplikuj informacji z `roadmap.md` — tu trzymamy zasady, tam plan.

Zmiana kodu bez aktualizacji obu plików = nieukończone zadanie.

## Projekt w skrócie

- **Gra:** terminalowy roguelike, mroczne fantasy / loch.
- **Stack:** Rust (edition 2021+) + `ratatui` + `crossterm`.
- **Zasada nadrzędna:** logika w `src/sim/` nie może zależeć od UI. Symulacja jest
  deterministyczna (seed) i testowalna headless.
- **Dane gry** (potwory, itemy, skille, vaulty) trzymamy w `src/content/` (TOML),
  nie hardkodujemy ich w logice.

## Layout UI (Preset A — obowiązujący)

| Element | Reguła |
|---|---|
| Sidebar | `clamp(W/5, 22, 30)` kolumn, pełna wysokość nad HUD |
| HUD | `clamp(H/6, 5, 8)` wierszy, pełna szerokość |
| Mapa | pozostałe miejsce |
| Minimum | 100×30, poniżej czytelny komunikat |

Sidebar: zakładki **Skille** / **Postęp od ostatniej próby** / **Statusy**.
HUD: paski HP/MP/XP, ekwipunek, 3 linie logu.

## Struktura katalogów

```
src/main.rs        // clap + pętla gry
src/sim/           // mapa, FOV, walka, AI, itemy, skille, procgen, rng
src/ui/            // layout, map_view, sidebar, hud, log, theme
src/content/       // dane w TOML
src/meta/          // trwały profil gracza
src/save.rs        // zapis/odczyt, migracje
```

## Komendy

```bash
cargo run                     # uruchomienie
cargo run -- --seed 123       # deterministyczna próba
cargo run -- --debug          # overlay debug (F1)
cargo build                   # kompilacja
cargo test                    # testy
cargo fmt && cargo clippy --all-targets -- -D warnings
```

- Wersja Rusta jest przypięta przez `rust-toolchain.toml` do **1.88.0**
  (komponenty `rustfmt` i `clippy`).
- CI: `.github/workflows/ci.yml` uruchamia `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo build` i `cargo test`
  przy push/PR do `main`.

## Konwencje

- Klawisze: `hjkl`/strzałki + `yubn`, `.` czekaj, `g` podnieś, `i` ekwipunek,
  `>` schody, `Tab` sidebar (następna zakładka), `1`/`2`/`3` bezpośredni wybór
  zakładki, `F1` debug, `?` pomoc, `q`/`Esc` wyjście.
- Proporcje layoutu liczy wyłącznie `src/ui/layout.rs::compute` — jedno źródło
  prawdy dla sidebara, mapy i HUD. Nie duplikuj tych clampów w widgetach.
- Teksty UI mogą zawierać polskie znaki diakrytyczne (UTF-8, szerokość 1), ale
  **emoji są zabronione** — psują szerokość kolumn.
- Każda zmiana zachowania = test (jednostkowy lub integracyjny).
- Zapis gry atomowy (tmp + rename), wersjonowany z migracjami.
- Jeden commit = jedna logiczna zmiana; opis po polsku lub angielsku, ale konsekwentnie.
- Nie commituj `target/`, sekretów ani plików tymczasowych.
