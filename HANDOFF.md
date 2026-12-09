# HANDOFF — stan projektu dla nowej sesji

> Ten dokument to „stan na dziś”. Zasady pracy: `AGENTS.md`, plan etapów: `roadmap.md`.
> Czytaj w kolejności: `AGENTS.md` → `HANDOFF.md` → `roadmap.md`.

## 1. W jednym akapicie

`ykwhoisnthuman` to terminalowy roguelike (mroczne fantasy / loch) w Rust edition 2024,
renderowany przez `ratatui` + `crossterm`, z danymi gry w TOML. Symulacja (`src/sim/`)
jest deterministyczna (seed + `ChaCha8Rng`), niezależna od UI i testowalna headless.
Ukończone są etapy M0–M4: szkielet, layout Preset A, mapa/FOV/kamera, walka/AI oraz
przedmioty/ekwipunek z zapisem JSON i trwałym profilem. Następny etap to **M5 — skille,
perki i statusy**; od tego miejsca zaczynaj pracę.

## 2. Stan na dziś

| Pole | Wartość |
|---|---|
| Data | 2026-12-09 |
| Branch | `main` |
| Ostatni commit | `919126e` |
| Etapy ukończone | M0, M1, M2, M3, M4 |
| Następny etap | M5 — Skille i perki |
| Testy | **156 passed**, 0 failed |
| CI | zielone: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build`, `cargo test` |
| Toolchain | Rust **1.88.0** (`rust-toolchain.toml`, komponenty `rustfmt`, `clippy`) |

## 3. Jak zacząć w nowej sesji

1. Przeczytaj `AGENTS.md`, potem ten plik, potem `roadmap.md` (w tej kolejności).
2. Uruchom bramkę i upewnij się, że baza jest zielona:
   `cargo test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
3. Otwórz sekcję 10 (plan M5) i zacznij od nowego modułu `src/sim/skills.rs`.

## 4. Uruchamianie

```bash
cargo run                      # uruchomienie / wznowienie zapisu
cargo run -- --seed 123        # deterministyczna próba (domyślnie seed 0)
cargo run -- --new             # ignoruje istniejący zapis
cargo run -- --save-dir PATH   # nadpisuje katalog zapisu
cargo run -- --debug           # start z overlayem debug (F1)
cargo run -- --help            # potwierdzone: wypisuje --seed/--debug/--new/--save-dir
```

Katalog zapisu (`SaveManager::default_dir` → `resolve_dir`):

1. `--save-dir PATH` — używany bez zmian,
2. `YKW_SAVE_DIR` — używany bez zmian,
3. `XDG_DATA_HOME` → `$XDG_DATA_HOME/ykwhoisnthuman`,
4. `$HOME/.local/share` → `$HOME/.local/share/ykwhoisnthuman`,
5. ostateczny fallback: bieżący katalog `.` (bez podkatalogu).

W tym katalogu leżą `save.json` (żywa próba, JSON v1) i `profile.json` (trwały profil).
Uszkodzony `save.json` trafia do `save.corrupt-{timestamp}.json`; uszkodzony profil jest ignorowany.

## 5. Sterowanie (stan faktyczny w `src/app.rs`)

| Klawisz | Akcja |
|---|---|
| `h` / `←`, `l` / `→`, `k` / `↑`, `j` / `↓` | ruch ortogonalny |
| `y`, `u`, `b`, `n` | ruch po skosie |
| `.` lub `5` | czekanie (tura mija) |
| `g` | podniesienie przedmiotu spod gracza |
| `>` | zejście po schodach (tylko na kaflu `StairsDown`) |
| `i` | otwarcie/zamknięcie overlaya ekwipunku |
| `Tab` | następna zakładka sidebara |
| `1` / `2` / `3` | bezpośredni wybór zakładki (Skille / Postęp / Statusy) |
| `F1` | przełącznik overlaya debug |
| `q` / `Esc` | wyjście z gry |

Overlay ekwipunku (`i`): `j`/`k` lub strzałki wybierają wiersz (clamp), `e`/`Enter`
używa mikstury/zwoju albo zakłada sprzęt, `d` wyrzuca, `Esc`/`i` zamyka, `q` nadal
wychodzi. Ruch, czekanie i schody są wtedy zablokowane.

Po śmierci działają wyłącznie `r` (nowa próba na `seed + 1`, czysty log, zachowany `--debug`) oraz `q`/`Esc`. Uwaga: `?` (ekran pomocy) jest **planowany w M8** — obecnie nieobsługiwany.

## 6. Struktura katalogów

```
src/main.rs          // clap, panic-safe terminal, start App
src/app.rs           // stan aplikacji, mapowanie klawiszy, autosave, restart
src/save.rs          // JSON save/load, DTO, walidacja, atomowość (ŹRÓDŁO PRAWDY zapisu)
src/test_util.rs     // TempDir dla testów (tylko #[cfg(test)])
src/meta/mod.rs      // re-eksport profilu
src/meta/profile.rs  // profile.json: known_items, atomowy zapis (ŹRÓDŁO PRAWDY profilu)
src/content/mod.rs   // ładowanie i walidacja TOML przez include_str! + LazyLock
src/content/monsters.toml // 4 gatunki: szczur, szkielet, ghul, kultysta
src/content/items.toml    // 10 itemów + pule wyglądów mikstur/zwojów
src/sim/mod.rs       // deklaracje modułów; TODO(M5) na skille/statusy
src/sim/world.rs     // World, Player, GameState, World::step, spawn, disguise (ŹRÓDŁO PRAWDY mutacji)
src/sim/action.rs    // Action: Move/Wait/Descend/Pickup/Use/Equip/Drop
src/sim/event.rs     // Event: dane bez tekstu UI
src/sim/point.rs     // Point (i32), offset, chebyshev
src/sim/map.rs       // Map 120×60, kafle, FOV shadowcasting (ŹRÓDŁO PRAWDY FOV)
src/sim/procgen.rs   // BSP (nieparzyste) / CA (parzyste), walidacja, floor_seed
src/sim/spawn.rs     // deterministyczne itemy na piętrze (własny strumień RNG)
src/sim/rng.rs       // GameRng nad ChaCha8Rng, serializowany w save
src/sim/entity.rs    // Monster + AiState
src/sim/ai.rs        // decyzje AI, A*, percepcja przez czysty FOV
src/sim/combat.rs    // formuła obrażeń + 10% kryt
src/sim/item.rs      // GroundItem, InvItem, Equipment, Slot
src/ui/mod.rs        // render(), panel(), fit_text(), overlay debug
src/ui/layout.rs     // Preset A: clampy sidebara/HUD (ŹRÓDŁO PRAWDY proporcji)
src/ui/map_view.rs   // kamera, glify, mgła wojny
src/ui/sidebar.rs    // zakładki; obecnie placeholdery (do podłączenia w M5)
src/ui/hud.rs        // HP/MP/XP, ekwipunek, 3 linie logu
src/ui/log.rs        // jedyne miejsce tłumaczenia Event → polski tekst (ŹRÓDŁO PRAWDY tekstów)
src/ui/inventory.rs  // overlay ekwipunku
src/ui/death_screen.rs // ekran śmierci
src/ui/theme.rs      // paleta i style
src/ui/terminal.rs   // panic hook + RAII guard raw mode
```

„Jedno źródło prawdy”: proporcje → `ui/layout.rs::compute`; FOV → `sim/map.rs`;
mutacja stanu → `sim/world.rs::step`; zapis → `save.rs`; teksty/kolory → `ui/log.rs`
i `ui/theme.rs`; profil → `meta/profile.rs`.

## 7. Architektura (skrót)

- **Granica sim ↔ ui:** `src/sim/` nie importuje `ratatui`/`crossterm` ani nie zawiera
  tekstów UI; `content` może czytać `sim` i `ui`, ale sam nie zna symulacji ani terminala.
- **Jedyna mutacja:** `World::step(Action) -> Vec<Event>`; UI mapuje klawisze na
  `Action`, symulacja nie widzi kodów klawiszy. `Event` niesie dane, a polskie zdania
  i kolory powstają tylko w `ui/log.rs` i `ui/death_screen.rs`.
- **Determinizm:** `GameRng` nad `ChaCha8Rng`; seed piętra
  `seed ^ (floor * 0x9E3779B97F4A7C15)`, próby procgenu
  `floor_seed ^ (attempt * 0x9E3779B97F4A7C15)`. Osobne strumienie: walka
  `seed ^ 0x9E3779B97F4A7C15`, spawn `floor_seed ^ 0x5EED_5EED_5EED_5EED`, itemy
  `floor_seed ^ 0x17E3_5EED_17E3_5EED`, disguise `seed ^ 0xD15C_0D15_C0DE_5EED`;
  stan RNG jest w save, więc losowość jest ciągła po wznowieniu.
- **Procgen:** nieparzyste piętra BSP, parzyste cellular automata; łączenie komponentów
  L-korytarzami i walidacja (flood fill od gracza, jedna `StairsDown`, min. 25% podłogi,
  maks. 5 prób). Start–schody ≥ 5 (relaksacja do 3), start na otwartym kaflu,
  `fallback_floor()` awaryjnie; vaulty w M7.
- **FOV i kamera:** `map::visible_tiles` / `visible_tiles_into` to czyste funkcje
  używane przez `compute_fov` i percepcję potworów (promień 8, 8 oktantów); kamera
  w `ui/map_view.rs` centruje na graczu i clampuje do krawędzi mapy.
- **Content:** `monsters.toml` i `items.toml` wkompilowane przez `include_str!`;
  walidacja `LazyLock` panikuje na duplikaty, złe glify, brak/nielegalny efekt, ujemne
  statystyki i zerową wagę. Katalog: 4 potwory, 10 itemów.
- **Identyfikacja:** `World::display_name(id)` zwraca prawdziwą nazwę dla `identified`
  i całej broni/pancerza, a dla niezidentyfikowanych mikstur/zwojów deterministyczny
  `disguises`; `World::new_known` przenosi `known_items` z profilu.
- **Save JSON v1:** DTO trzymają owned stringi (`&'static str` w symulacji); `visible`
  nie jest zapisywane (FOV liczone od nowa), zapis atomowy (tmp → rename). Zapis tylko
  żywej próby; śmierć kasuje `save.json`, zostawia `profile.json`.
- **Layout Preset A:** sidebar `clamp(W/5, 22, 30)`, HUD `clamp(H/6, 5, 8)`, mapa
  reszta, minimum 100×30; HUD 44/28/28 (bohater/ekwipunek/log), HP z `max_hp_total()`.

## 8. Co dokładnie działa (M0–M4)

- [x] TUI: panic-safe terminal, layout Preset A (resize, min. 100×30), sidebar z 3 zakładkami, overlay debug `F1`.
- [x] Loch: determinizm z seeda, procgen BSP/CA, walidacja (1000 seedów × piętra 1–3), FOV, mgła wojny, kamera.
- [x] Ruch i tury: `hjkl`/strzałki/`yubn`, `.`/`5`, schody `>`, zmiana piętra, blokada ścian.
- [x] Walka: obrażenia, 10% kryt, bump-atak, śmierć, restart `r`, ekran śmierci.
- [x] Potwory: 4 gatunki, AI `Asleep`/`Patrol`/`Chase`/`Flee`/`Investigate`, A*, hałas.
- [x] Itemy: 4 sloty, mikstury/zwoje, pickup/use/equip/drop, identyfikacja, itemy na mapie w FOV.
- [x] Save/profil: atomowy JSON v1, autosave, permadeath, `known_items` przeżywające śmierć.
- [x] UI: overlay ekwipunku `i` (nawigacja, `e`, `d`), HUD z HP, sprzętem i sumami ataku/obrony.

## 9. Znane długi i pułapki

- **Brak `Unequip`** — nie da się zdjąć sprzętu; do zrobienia w M5 (`Action::Unequip`).
- **Placeholdery w sidebarze** — `ui/sidebar.rs` ma zahardkodowane `SKILLS`, `PROGRESS`, `STATUSES`; podłączyć do symulacji w M5.
- **ASCII etykiety w sidebarze (spadek z M1)** — np. „Walka wrecz”, „Bron biala”; nowsze teksty mają diakrytyki. Zachowaj spójność z testami lub świadomie je zaktualizuj.
- **Wczesne piętra są zbyt łatwe** — balans contentu/spawnu w M7.
- **AI czasem stoi w korytarzu** — wg przeglądów ok. 1,5% tur (`Flee`/A* bez kroku); obserwować przy M5/M7.
- **`actions/checkout@v4`** w CI — do podbicia na `@v5`.
- **`noise` i `pathfinding`** — `pathfinding` używany w `ai.rs`, `noise` zarezerwowany (M7); nie usuwać bez decyzji.
- **`World::new` i `App::new` są `#[cfg(test)]`** — produkcyjnie `World::new_known` / `App::open`.
- **`?` ekran pomocy** — planowany w M8; obecnie nieobsługiwany w `app.rs`.
- **MP/XP w HUD to placeholdery** (`App::mp = (18, 30)`, `App::xp = (120, 200)`); M5 powinien je podłączyć.
- **Migracje zapisu** formalnie w M6; M5 dotykając formatu musi zadbać o wersję.

## 10. Następny etap M5 — plan wykonania

Cel: użycie skilla zwiększa jego XP i poziom, a panel odzwierciedla stan w czasie rzeczywistym. Zakres z `roadmap.md`:

1. **`src/sim/skills.rs`** — `SkillId` (walka, broń biała, unik, skradanie, magia), `Skill { xp, level }`, progi i perki; zarejestruj moduł w `src/sim/mod.rs`, usuń `TODO(M5)`.
2. **`World::step`** — naliczaj XP po akcji (trafienie → walka/broń, zwój/mikstura → magia, ruch w pobliżu wrogów → skradanie), z zachowaniem determinizmu i kolejności względem AI.
3. **`Event`** — `SkillRaised { skill, level }`, `StatusApplied`/`StatusExpired`/`StatusTicked`; tłumaczenie tylko w `ui/log.rs`.
4. **Statusy** — krwawienie, otrucie, buffy; tik w `World::step` (ustal i udokumentuj kolejność względem AI), serializowane, bez podwajania po load.
5. **`ui/sidebar.rs`** — zamień placeholdery na dane z `app.world`: poziomy, paski (istniejący `progress_bar`), statusy; zachowaj `NAME_WIDTH`/`LEVEL_WIDTH` i przycinanie.
6. **`ui/hud.rs`** — podłącz MP/XP (obecnie `app.mp`/`app.xp`) do realnego stanu, jeśli M5 wprowadza magię/postęp; nie psuj układu 44/28/28.
7. **`Action::Unequip(Slot)`** — `sim/action.rs`, obsługa w `World::step`, `Event::ItemUnequipped`, klawisz w overlayu (`app.rs` + stopka `ui/inventory.rs`).
8. **Save v2** — dodaj skille/statusy do `SaveGame`, podnieś `SAVE_VERSION` do 2 i dodaj migrację v1→v2 (lub świadomie odrzucaj stare zapisy — udokumentuj); `PROFILE_VERSION` tylko przy nowych polach profilu.
9. **Testy** — wzrost XP/poziomu, próg perka, tik statusu, roundtrip save/load, brak podwójnego tika po load, `Unequip` w symulacji i UI.

## 11. Zasady pracy agenta (bramki)

Przed każdym commitem uruchom i uzyskaj zielone:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo build
cargo test
```

- Po **każdej** zmianie aktualizuj `roadmap.md` (checkboxy, data, `Aktualny etap`, Changelog) oraz `AGENTS.md`, gdy zmieniają się komendy/struktura/konwencje.
- Każda zmiana zachowania = test; **zero emoji w UI** (diakrytyki dozwolone); brak `unwrap()` poza testami.
- Brak nowych zależności bez uzasadnienia; nie usuwaj `noise`/`pathfinding` bez decyzji.
- Zapis zawsze atomowy (tmp + rename) i wersjonowany; permadeath kasuje tylko `save.json`.
- Nie commituj `target/`, sekretów ani plików tymczasowych; jeden commit = jedna logiczna zmiana.

## 12. Weryfikacja ostatniego etapu (jak odtworzyć)

| Sprawdzenie | Komenda | Oczekiwany wynik |
|---|---|---|
| Wszystkie testy | `cargo test` | **156 passed**, 0 failed, ok. 10 s |
| Sweep 1000 seedów (mapy) | `cargo test thousand_seeds_are_connected_and_have_one_stairs` | ok |
| Sweep 1000 seedów (potwory) | `cargo test thousand_seeds_spawn_valid_monsters_on_three_floors` | ok |
| Sweep 1000 seedów (itemy) | `cargo test thousand_seeds_spawn_valid_items_on_three_floors` | ok |
| Roundtrip zapisu | `cargo test save::tests::roundtrip_preserves_the_run_state` | ok |
| Ciągłość RNG po load | `cargo test save::tests::rng_stream_continues_after_load` | ok |
| Atomowość i compact save | `cargo test save::tests::save_is_atomic_and_overwrites` oraz `compact_save_has_no_pretty_whitespace` | ok |
| Profil przeżywa śmierć | `cargo test app::tests::death_deletes_the_save_but_keeps_the_profile` | ok |
| PTY smoke | ręcznie: `cargo run -- --seed 1 --new --save-dir /tmp/ykw-smoke`, zagraj turę, wyjdź `q` | terminal wraca do normalnego trybu, brak paniki |

Uwaga: pełny `cargo test` zajął tu ok. 10,3 s (na CI/szybszym sprzęcie bliżej ~9 s); liczbę 156 weryfikuje sama komenda.
