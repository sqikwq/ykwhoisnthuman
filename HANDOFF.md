# HANDOFF — stan projektu dla nowej sesji

> Ten dokument to „stan na dziś”. Zasady pracy: `AGENTS.md`, plan etapów: `roadmap.md`.
> Czytaj w kolejności: `AGENTS.md` → `HANDOFF.md` → `roadmap.md`.

## 1. W jednym akapicie

`ykwhoisnthuman` to terminalowy roguelike (mroczne fantasy / loch) w Rust edition 2024,
renderowany przez `ratatui` + `crossterm`, z danymi gry w TOML. Symulacja (`src/sim/`)
jest deterministyczna (seed + `ChaCha8Rng`), niezależna od UI i testowalna headless.
Ukończone są etapy M0–M5: szkielet, layout Preset A, mapa/FOV/kamera, walka/AI,
przedmioty/ekwipunek z zapisem JSON i trwałym profilem oraz skille, perki i
statusy. Następny etap to **M6 — meta-progresja i raport próby**; od tego miejsca
zaczynaj pracę.

## 2. Stan na dziś

| Pole | Wartość |
|---|---|
| Data | 2026-12-10 |
| Branch | `laptop` |
| Ostatni commit | `475d7c2` |
| Etapy ukończone | M0, M1, M2, M3, M4, M5 |
| Następny etap | M6 — Meta-progresja i raport próby |
| Testy | **202 passed**, 0 failed |
| CI | zielone: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build`, `cargo test` |
| Toolchain | Rust **1.88.0** (`rust-toolchain.toml`, komponenty `rustfmt`, `clippy`) |

## 3. Jak zacząć w nowej sesji

1. Przeczytaj `AGENTS.md`, potem ten plik, potem `roadmap.md` (w tej kolejności).
2. Uruchom bramkę i upewnij się, że baza jest zielona:
   `cargo test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
3. Otwórz sekcję 10 (plan M6) i zacznij od panelu „Od ostatniej próby”.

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

W tym katalogu leżą `save.json` (żywa próba, JSON v2) i `profile.json` (trwały profil).
Uszkodzony `save.json` trafia do `save.corrupt-{timestamp}.json`; uszkodzony profil jest ignorowany.
Zapisy v1 (bez umiejętności/statusów) migrują przy wczytaniu do v2 z domyślnymi
wartościami.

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
używa mikstury/zwoju albo zakłada sprzęt, `d` wyrzuca, `b`/`p`/`a`/`r` zdejmują
broń/pancerz/akcesorium/pierścień, `Esc`/`i` zamyka, `q` nadal wychodzi. Ruch,
czekanie i schody są wtedy zablokowane.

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
src/content/monsters.toml // 4 gatunki: szczur, szkielet, ghul, kultysta (+ on_hit)
src/content/items.toml    // 11 itemów + pule wyglądów mikstur/zwojów
src/content/skills.toml   // 5 umiejętności + po jednym perku
src/sim/mod.rs       // deklaracje modułów
src/sim/world.rs     // World, Player, GameState/Cause, World::step, spawn, disguise (ŹRÓDŁO PRAWDY mutacji)
src/sim/action.rs    // Action: Move/Wait/Descend/Pickup/Use/Equip/Drop/Unequip
src/sim/event.rs     // Event: dane bez tekstu UI
src/sim/skills.rs    // SkillId, Skills, progi XP, perki (ŹRÓDŁO PRAWDY postępu)
src/sim/status.rs    // StatusKind, Status, nakładanie/tik, bonus Siły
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
src/ui/sidebar.rs    // zakładki: umiejętności/perki i statusy z symulacji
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
- **Content:** `monsters.toml`, `items.toml` i `skills.toml` wkompilowane przez
  `include_str!`; walidacja `LazyLock` panikuje na duplikaty, złe glify,
  brak/nielegalny efekt, ujemne statystyki, zerową wagę oraz złe `on_hit`
  (status spoza `poison`/`bleed`, chance > 100, turns < 1). Katalog: 4 potwory,
  11 itemów, 5 umiejętności z perkami.
- **Umiejętności i statusy:** XP/poziomy w `sim/skills.rs` (kumulatywne, 40/poziom),
  statusy w `sim/status.rs`; `Player::attack_total()` dolicza bonus Siły.
  Perki są informacyjne i wyświetlane w sidebarze po osiągnięciu poziomu.
- **Save JSON v2:** DTO trzymają owned stringi (`&'static str` w symulacji);
  `visible` nie jest zapisywane (FOV liczone od nowa), zapis atomowy
  (tmp → rename). Zapis tylko żywej próby; śmierć kasuje `save.json`, zostawia
  `profile.json`. Migracja v1→v2 uzupełnia brakujące umiejętności/statusy.
- **Identyfikacja:** `World::display_name(id)` zwraca prawdziwą nazwę dla `identified`
  i całej broni/pancerza, a dla niezidentyfikowanych mikstur/zwojów deterministyczny
  `disguises`; `World::new_known` przenosi `known_items` z profilu.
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
- [x] Umiejętności M5: 5 skilli z XP/poziomami, XP z akcji bez RNG, awans emituje `SkillRaised`.
- [x] Statusy M5: krwawienie/otrucie (1 HP/turę) i siła (+2 atak), tik przed AI, śmierć od statusu.
- [x] Content M5: `skills.toml` z perkami (informacyjne), `on_hit` potworów, mikstura siły.
- [x] Ekwipunek M5: `Action::Unequip` (darmowa) i klawisze `b`/`p`/`a`/`r` w overlayu.
- [x] Save M5: JSON v2 z umiejętnościami i statusami, migracja v1→v2, brak podwójnego tika po load.
- [x] UI M5: panel umiejętności z paskami i perkami, panel statusów, HUD XP z `overall_progress`.

## 9. Znane długi i pułapki

- **Perki są informacyjne** — odblokowują się na poziomie 3 i są tylko wyświetlane; nie dają bonusów do statystyk (świadome, M5).
- **MP to placeholder `(0,0)`** — brak systemu many; pasek MP czeka na przyszły etap.
- **Zakładka „Postęp od ostatniej próby” to placeholder M6** — nie czyta jeszcze profilu.
- **Wczesne piętra są zbyt łatwe** — balans contentu/spawnu w M7.
- **AI czasem stoi w korytarzu** — wg przeglądów ok. 1,5% tur (`Flee`/A* bez kroku); obserwować przy M7.
- **`actions/checkout@v4`** w CI — do podbicia na `@v5`.
- **`noise` i `pathfinding`** — `pathfinding` używany w `ai.rs`, `noise` zarezerwowany (M7); nie usuwać bez decyzji.
- **`World::new` i `App::new` są `#[cfg(test)]`** — produkcyjnie `World::new_known` / `App::open`.
- **`?` ekran pomocy** — planowany w M8; obecnie nieobsługiwany w `app.rs`.
- **`content::skill(SkillId)`** — jedyny wyjątek od „content nie zna sim”; `content` importuje czysty `SkillId`. Nie dokładać tam logiki.
- **Migracje zapisu** — v1→v2 obsłużone; kolejne wersje w M6 zgodnie z roadmapą.

## 10. Następny etap M6 — plan wykonania

Cel z `roadmap.md`: meta-progresja i raport próby. Punkt startowy:

1. **Panel „Od ostatniej próby”** — podłączyć zakładkę `SidebarTab::Progress` do trwałego profilu (`meta/profile.rs`), pokazać delty (`▲`/`▼`) i zastąpić placeholder `PROGRESS` w `ui/sidebar.rs`.
2. **Raport śmierci** — rozszerzyć `ui/death_screen.rs` o głębokość, zabójcę/przyczynę (`Cause`), rekordy i odblokowania.
3. **Insight jako waluta meta** — nowe pole profilu, drzewko trwałych ulepszeń, migracja `PROFILE_VERSION`.
4. **Migracje formatu zapisu** — sformalizować wersjonowanie; M5 wprowadził v2 i migrację v1→v2.
5. **Testy** — delty po śmierci/restarcie, zachowanie postępów, migracje profilu.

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
| Wszystkie testy | `cargo test` | **202 passed**, 0 failed |
| Sweep 1000 seedów (mapy) | `cargo test thousand_seeds_are_connected_and_have_one_stairs` | ok |
| Sweep 1000 seedów (potwory) | `cargo test thousand_seeds_spawn_valid_monsters_on_three_floors` | ok |
| Sweep 1000 seedów (itemy) | `cargo test thousand_seeds_spawn_valid_items_on_three_floors` | ok |
| Roundtrip zapisu v2 | `cargo test save::tests::roundtrip_preserves_the_run_state` | ok |
| Migracja v1→v2 | `cargo test save::tests::version_one_save_migrates_with_default_skills_and_statuses` | ok |
| Brak podwójnego tika | `cargo test save::tests::statuses_do_not_tick_twice_after_load` | ok |
| Ciągłość RNG po load | `cargo test save::tests::rng_stream_continues_after_load` | ok |
| Atomowość i compact save | `cargo test save::tests::save_is_atomic_and_overwrites` oraz `compact_save_has_no_pretty_whitespace` | ok |
| Profil przeżywa śmierć | `cargo test app::tests::death_deletes_the_save_but_keeps_the_profile` | ok |
| PTY smoke | ręcznie: `cargo run -- --seed 1 --new --save-dir /tmp/ykw-smoke`, zagraj turę, wyjdź `q` | terminal wraca do normalnego trybu, brak paniki |

Uwaga: `cargo run` jest interaktywne (TUI) — agent nie uruchamia go w testach.
Liczbę 202 weryfikuje sama komenda `cargo test`.
