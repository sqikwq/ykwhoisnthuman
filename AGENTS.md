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
- **Stack:** Rust (edition 2024) + `ratatui` + `crossterm`.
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

## Architektura symulacji (sim)

- `src/sim/` nie importuje `ratatui` ani `crossterm`. Każda zmiana stanu jest
  deterministyczna i testowalna headless.
- `Point` (`sim/point.rs`) — współrzędne kratowe (`i32`), `Display` w formacie `x,y`.
- `Map` (`sim/map.rs`) — kafle `Wall` / `Floor` / `StairsDown`, maski `visible`
  i `explored`; mapa ma **120×60** (`MAP_WIDTH`/`MAP_HEIGHT`), a FOV ma promień
  **8** (`FOV_RADIUS`) i używa rekurencyjnego shadowcastingu (8 oktantów).
- `World` (`sim/world.rs`) — mapa + pozycja gracza + piętro + licznik tur + seed.
  Tylko `try_move`, `wait` i `descend` zmieniają stan; nieudany ruch nie zużywa tury.
- `GameRng` (`sim/rng.rs`) opakowuje `ChaCha8Rng`. Seed piętra to
  `seed ^ (floor * 0x9E3779B97F4A7C15)`, a kolejne próby procgenu używają
  `floor_seed ^ (attempt * 0x9E3779B97F4A7C15)`.
- Procgen: nieparzyste piętra BSP, parzyste cellular automata. Po generacji
  następuje jednoprzebiegowe łączenie komponentów L-korytarzami oraz walidacja:
  flood fill od gracza, dokładnie jedna `StairsDown`, minimum 25% podłogi,
  maksymalnie 5 prób. Start i schody dzieli dystans Chebysheva **≥ 5**
  (relaksacja do 3 tylko dla małych lochów), a start leży na kaflu otwartym
  (≥ 2 ortogonalnych sąsiadów, preferowane ≥ 3). `fallback_floor()` daje
  deterministyczny, walidowany pokój ze startem w środku i schodami w odległości
  ≥ 5. Vaulty przeniesione do M7.
- Kamera (`ui/map_view.rs`): okno o rozmiarze panelu wyśrodkowane na graczu,
  offset `clamp(0, mapa - widok)`; mapa mniejsza niż widok jest centrowana.
  Glify: `#` ściana, `.` podłoga, `>` schody, `@` gracz; pamiętane, ale
  niewidoczne kafle są przyciemnione (`theme::DIM`).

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
- `[profile.test] opt-level = 1` w `Cargo.toml` utrzymuje sweep 1000 seedów
  poniżej 10 s, zachowując debug-assertions.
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
