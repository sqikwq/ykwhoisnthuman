# HANDOFF — stan projektu dla nowej sesji

> Ten dokument to „stan na dziś”. Zasady pracy: `AGENTS.md`, plan etapów: `roadmap.md`.
> Czytaj w kolejności: `AGENTS.md` → `HANDOFF.md` → `roadmap.md`.

## 1. W jednym akapicie

`ykwhoisnthuman` to terminalowy roguelike (mroczne fantasy / loch) w Rust edition 2024,
renderowany przez `ratatui` + `crossterm`, z danymi gry w TOML. Symulacja (`src/sim/`)
jest deterministyczna (seed + `ChaCha8Rng`), niezależna od UI i testowalna headless.
Ukończone są etapy M0–M6: szkielet, layout Preset A, mapa/FOV/kamera, walka/AI,
przedmioty/ekwipunek z zapisem JSON i trwałym profilem, skille, perki i statusy
oraz meta-progresja z raportem próby. Trwa etap **M7 — zawartość i balans**:
wdrożono biomy (1/4) i vaulty z lootem i strażnikami (2/4), kolejne części to
bossy/minibossy, bestiariusz, klątwy i zegar zagłady. Od tego miejsca zaczynaj pracę.

## 2. Stan na dziś

| Pole | Wartość |
|---|---|
| Data | 2026-12-12 |
| Branch | `laptop` |
| Ostatni commit | `e7bad5c` |
| Etapy ukończone | M0, M1, M2, M3, M4, M5, M6 |
| Następny etap | M7 — Zawartość i balans (biomy 1/4, vaulty 2/4 gotowe) |
| Testy | **294 passed**, 0 failed |
| CI | zielone: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo build`, `cargo test` |
| Toolchain | Rust **1.88.0** (`rust-toolchain.toml`, komponenty `rustfmt`, `clippy`) |

## 3. Jak zacząć w nowej sesji

1. Przeczytaj `AGENTS.md`, potem ten plik, potem `roadmap.md` (w tej kolejności).
2. Uruchom bramkę i upewnij się, że baza jest zielona:
   `cargo test`, `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`.
3. Otwórz sekcję 10 (plan M7) i zacznij od zawartości/biomów.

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

W tym katalogu leżą `save.json` (żywa próba, JSON v2) i `profile.json` (trwały profil v2).
Uszkodzony `save.json` trafia do `save.corrupt-{timestamp}.json`, a uszkodzony
`profile.json` do `profile.corrupt-{timestamp}.json`; w obu przypadkach `load`
zwraca błąd, a `App` loguje ostrzeżenie i startuje dalej (profil: domyślny).
Zapisy v1 (bez umiejętności/statusów) migrują przy wczytaniu do v2 z domyślnymi
wartościami; profil v0/v1 migruje do v2 z domyślnymi rekordami, insightami i
ulepszeniami, a profil o wersji przyszłej (> 2) jest odrzucany.

## 5. Sterowanie (stan faktyczny w `src/app.rs`)

| Klawisz | Akcja |
|---|---|
| `h` / `←`, `l` / `→`, `k` / `↑`, `j` / `↓` | ruch ortogonalny |
| `y`, `u`, `b`, `n` | ruch po skosie |
| `.` lub `5` | czekanie (tura mija) |
| `g` | podniesienie przedmiotu spod gracza |
| `>` | zejście po schodach (tylko na kaflu `StairsDown`) |
| `i` | otwarcie/zamknięcie overlaya ekwipunku |
| `m` | otwarcie/zamknięcie overlaya ulepszeń meta |
| `Tab` | następna zakładka sidebara |
| `1` / `2` / `3` | bezpośredni wybór zakładki (Skille / Postęp / Statusy) |
| `F1` | przełącznik overlaya debug |
| `q` / `Esc` | wyjście z gry |

Overlay ekwipunku (`i`): `j`/`k` lub strzałki wybierają wiersz (clamp), `e`/`Enter`
używa mikstury/zwoju albo zakłada sprzęt, `d` wyrzuca, `b`/`p`/`a`/`r` zdejmują
broń/pancerz/akcesorium/pierścień, `Esc`/`i` zamyka, `q` nadal wychodzi. Ruch,
czekanie i schody są wtedy zablokowane.

Overlay ulepszeń (`m`): `j`/`k` lub strzałki wybierają, `e`/`Enter` kupuje
(profil zapisywany natychmiast, bonus działa od następnej próby), `Esc`/`m`
zamyka, `q` nadal wychodzi. Pokazuje saldo insightów, poziom/max, koszt oraz
blokady (`zablokowane: wymaga …`, `za mało insightów`, `max`).

Po śmierci działają `r` (nowa próba na `seed + 1`, czysty log, zachowany `--debug`), `m` (overlay ulepszeń) oraz `q`/`Esc`. Uwaga: `?` (ekran pomocy) jest **planowany w M8** — obecnie nieobsługiwany.

## 6. Struktura katalogów

```
src/main.rs          // clap, panic-safe terminal, start App
src/app.rs           // stan aplikacji, mapowanie klawiszy, autosave, restart, raport śmierci
src/save.rs          // JSON save/load, DTO, walidacja, migracje, atomowość (ŹRÓDŁO PRAWDY zapisu)
src/test_util.rs     // TempDir dla testów (tylko #[cfg(test)])
src/meta/mod.rs      // re-eksport profilu, RunRecord, DeathReport, BuyError
src/meta/profile.rs  // profile.json v2: known_items, rekordy, insighty, upgrades (ŹRÓDŁO PRAWDY profilu)
src/content/mod.rs   // ładowanie i walidacja TOML przez include_str! + LazyLock
src/content/monsters.toml // 6 gatunków: szczur, szkielet, ghul, kultysta, ogar, golem (+ on_hit)
src/content/items.toml    // 13 itemów + pule wyglądów mikstur/zwojów (+ filtr biomów)
src/content/biomes.toml   // 3 biomy: palety, pule potworów z wagami, referencje vaultów
src/content/vaults.toml   // 3 prefabrykaty (layouty z otworem, lootem i strażnikiem)
src/content/skills.toml   // 5 umiejętności + po jednym perku
src/content/upgrades.toml // 3 ulepszenia meta: witalność, potęga, ochrona
src/sim/mod.rs       // deklaracje modułów
src/sim/biome.rs     // BiomeId + mapowanie pięter na biomy (cykl 6 pięter)
src/sim/world.rs     // World, Player, GameState/Cause, World::step/ new_with, spawn, disguise (ŹRÓDŁO PRAWDY mutacji)
src/sim/progression.rs // Bonuses (max_hp/attack/defense) z profilu
src/sim/action.rs    // Action: Move/Wait/Descend/Pickup/Use/Equip/Drop/Unequip
src/sim/event.rs     // Event: dane bez tekstu UI
src/sim/skills.rs    // SkillId, Skills, progi XP, perki (ŹRÓDŁO PRAWDY postępu)
src/sim/status.rs    // StatusKind, Status, nakładanie/tik, bonus Siły
src/sim/point.rs     // Point (i32), offset, chebyshev
src/sim/map.rs       // Map 120×60, kafle, FOV shadowcasting (ŹRÓDŁO PRAWDY FOV)
src/sim/procgen.rs   // BSP (nieparzyste) / CA (parzyste), walidacja, floor_seed
src/sim/vault.rs     // prefabrykaty: szansa, wybór miejsca, stampowanie, revert
src/sim/spawn.rs     // deterministyczne itemy na piętrze + loot vaultów (własny strumień RNG)
src/sim/rng.rs       // GameRng nad ChaCha8Rng, serializowany w save
src/sim/entity.rs    // Monster + AiState
src/sim/ai.rs        // decyzje AI, A*, percepcja przez czysty FOV
src/sim/combat.rs    // formuła obrażeń + 10% kryt
src/sim/item.rs      // GroundItem, InvItem, Equipment, Slot
src/ui/mod.rs        // render(), panel(), fit_text(), overlay debug
src/ui/layout.rs     // Preset A: clampy sidebara/HUD (ŹRÓDŁO PRAWDY proporcji)
src/ui/map_view.rs   // kamera, glify, mgła wojny
src/ui/sidebar.rs    // zakładki: umiejętności/perki, delty „od ostatniej próby”, statusy
src/ui/hud.rs        // HP/MP/XP, ekwipunek, 3 linie logu
src/ui/log.rs        // jedyne miejsce tłumaczenia Event → polski tekst (ŹRÓDŁO PRAWDY tekstów)
src/ui/inventory.rs  // overlay ekwipunku
src/ui/meta.rs       // overlay ulepszeń meta (rysowany nad UI i ekranem śmierci)
src/ui/death_screen.rs // ekran śmierci z raportem meta
src/ui/theme.rs      // paleta i style
src/ui/terminal.rs   // panic hook + RAII guard raw mode
```

„Jedno źródło prawdy”: proporcje → `ui/layout.rs::compute`; FOV → `sim/map.rs`;
mutacja stanu → `sim/world.rs::step`; zapis → `save.rs`; teksty/kolory → `ui/log.rs`
i `ui/theme.rs`; profil/insighty/ulepszenia → `meta/profile.rs`; bonusy meta →
`sim/progression.rs`.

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
  `floor_seed ^ 0x17E3_5EED_17E3_5EED`, loot vaultów
  `floor_seed ^ 0x10A7_5EED_10A7_5EED`, strażnicy vaultów
  `floor_seed ^ 0x6A17_5EED_6A17_5EED`, vaulty
  `floor_seed ^ 0x7A17_5EED_7A17_5EED`, disguise `seed ^ 0xD15C_0D15_C0DE_5EED`;
  stan RNG jest w save, więc losowość jest ciągła po wznowieniu.
- **Procgen:** nieparzyste piętra BSP, parzyste cellular automata; łączenie komponentów
  L-korytarzami i walidacja (flood fill od gracza, jedna `StairsDown`, min. 25% podłogi,
  maks. 5 prób). Start–schody ≥ 5 (relaksacja do 3), start na otwartym kaflu,
  `fallback_floor()` awaryjnie. Vaulty nakłada po procgenie `sim/vault.rs`.
- **Vaulty:** `content/vaults.toml` trzyma 3 prefabrykaty (`crypt_ossuary`
  Krypty, `scorched_forge` Zgliszcza, `forge_cache` Kuźnie ze strażnikiem).
  Layout to prostokąt `#`/`.`/`$`/`g` (3..=15 × 3..=15) z dokładnie jednym
  otworem `.` w obramowaniu (bez narożnika) i ≥ 1 `$`; walidacja sprawdza też
  znane biomy, a `biomes.toml` referencjonuje vaulty w obie strony. Umieszczanie
  tylko od piętra 2, szansa 50%, własny strumień
  `floor_seed ^ 0x7A17_5EED_7A17_5EED`; kandydat to prostokąt wyłącznie z
  `Floor`, w granicach mapy z marginesem 1, ≥ 3 kafle od startu i schodów, z
  podłogą za otworem. Stampowanie `#`→`Wall`, potem flood fill (jedna komponenta,
  jedne schody); porażka = pełny revert i kolejny kandydat (maks. 24). Jeden
  vault na piętro; `World::populate_floor` dokłada loot (pula itemów: biom +
  piętro) i strażników (pula potworów biomu). Kolejność: procgen → vaulty →
  loot → itemy (bez kafli vaulta) → potwory (bez lootu/strażników/itemów) →
  strażnicy. Zapis bez zmian (mapa, itemy i potwory już w save).
- **FOV i kamera:** `map::visible_tiles` / `visible_tiles_into` to czyste funkcje
  używane przez `compute_fov` i percepcję potworów (promień 8, 8 oktantów); kamera
  w `ui/map_view.rs` centruje na graczu i clampuje do krawędzi mapy.
- **Content:** `monsters.toml`, `items.toml`, `skills.toml`, `upgrades.toml`,
  `biomes.toml` i `vaults.toml` wkompilowane przez `include_str!`; walidacja
  `LazyLock` panikuje na duplikaty, złe glify, brak/nielegalny efekt, ujemne
  statystyki, zerową wagę, złe `on_hit` (status spoza `poison`/`bleed`,
  chance > 100, turns < 1), złe ulepszenia (zerowy bonus, `cost`/`max_level` < 1,
  nieistniejący prerekwizyt), złe biomy (nieznany `BiomeId`, kolor spoza
  `BIOME_COLORS`, nieistniejący potwór, waga 0, `min_floor` 0, nieistniejący
  vault) oraz złe vaulty (duplikaty, puste nazwy, znane biomy, nieprostokątny
  layout, zły znak, brak/dwa otwory, brak lootu). Katalog: 6 potworów, 13 itemów,
  5 umiejętności z perkami, 3 ulepszenia meta, 3 biomy, 3 vaulty.
- **Biomy:** `sim/biome.rs::BiomeId` mapuje piętra 1–2 Krypty, 3–4 Zgliszcza,
  5–6 Kuźnie i powtarza cykl; `World::biome()` liczy biom z `floor`, więc zapis
  go nie przechowuje. `content/biomes.toml` trzyma nazwy, palety
  `crypt/scorch/forge` i ważone pule potworów z `min_floor` (`hound` od 3,
  `golem` od 5). `sim/spawn.rs` filtruje itemy po opcjonalnym `biomes`
  (`ember_charm` tylko Kuźnie, `bog_ring` tylko Krypty). Piętro 1 nadal losuje
  wyłącznie szczura i szkielet.
- **Umiejętności i statusy:** XP/poziomy w `sim/skills.rs` (kumulatywne, 40/poziom),
  statusy w `sim/status.rs`; `Player::attack_total()` dolicza bonus Siły.
  Perki są informacyjne i wyświetlane w sidebarze po osiągnięciu poziomu.
- **Save JSON v2:** DTO trzymają owned stringi (`&'static str` w symulacji);
  `visible` nie jest zapisywane (FOV liczone od nowa), zapis atomowy
  (tmp → rename). Zapis tylko żywej próby; śmierć kasuje `save.json`, zostawia
  `profile.json`. Jawna migracja `save::migrate` (`1 => 2`, `2 => {}`, reszta
  `Err`) uzupełnia brakujące umiejętności/statusy i odrzuca v3.
- **Meta-progresja:** `profile.json` v2 trzyma `runs`, `best_depth`,
  `best_kills`, `total_kills`, `insights`, `upgrades` i `last_run`
  (`depth`/`kills`/`turns`/`insights_earned`/`seed`/stabilny `cause`).
  `insights_earned = (depth + kills/2).max(1)`, koszt poziomu `L` to
  `cost * (L+1)` (arytmetyka saturująca). `Profile::bonuses()` sumuje zakupione
  ulepszenia do `sim::progression::Bonuses`, a `World::new_with` dodaje je do
  startowych statystyk. Śmierć raz na próbę nagrywa `record_run` (flaga
  `run_recorded` ustawiana po potwierdzeniu `GameState::Dead`); `death_report`
  zasila ekran śmierci (razem z odblokowanymi perkami), a `last_run` panel
  „Od ostatniej próby”. `App::open` bierze seed z wczytanego `world.seed`, a
  `restart` liczy od `world.seed + 1`, więc raport pokazuje faktyczny seed próby.
  Profil odrzuca wersje przyszłe i przenosi uszkodzony dokument do backupu.
- **Identyfikacja:** `World::display_name(id)` zwraca prawdziwą nazwę dla `identified`
  i całej broni/pancerza, a dla niezidentyfikowanych mikstur/zwojów deterministyczny
  `disguises`; `World::new_with` przenosi `known_items` (i bonusy) z profilu.
- **Layout Preset A:** sidebar `clamp(W/5, 22, 30)`, HUD `clamp(H/6, 5, 8)`, mapa
  reszta, minimum 100×30; HUD 44/28/28 (bohater/ekwipunek/log), HP z `max_hp_total()`.

## 8. Co dokładnie działa (M0–M6 oraz M7 w toku)

- [x] TUI: panic-safe terminal, layout Preset A (resize, min. 100×30), sidebar z 3 zakładkami, overlay debug `F1`.
- [x] Loch: determinizm z seeda, procgen BSP/CA, walidacja (1000 seedów × piętra 1–3), FOV, mgła wojny, kamera.
- [x] Ruch i tury: `hjkl`/strzałki/`yubn`, `.`/`5`, schody `>`, zmiana piętra, blokada ścian.
- [x] Walka: obrażenia, 10% kryt, bump-atak, śmierć, restart `r`, ekran śmierci.
- [x] Potwory: 4 gatunki, AI `Asleep`/`Patrol`/`Chase`/`Flee`/`Investigate`, A*, hałas.
- [x] Biomy M7 (1/4): `BiomeId` z mapowaniem pięter, `biomes.toml` (palety + pule), `hound`/`golem`, itemy `ember_charm`/`bog_ring` z filtrem biomów, paleta kafli i tytuł `Piętro N — Biom`, sweep 1000 seedów × piętra 1–6.
- [x] Vaulty M7 (2/4): `vaults.toml` z 3 prefabrykatami i walidacją, referencje z biomów, `sim/vault.rs` (szansa 50% od piętra 2, kandydaci tylko na `Floor`, stampowanie z revertem), loot i strażnicy w `World::populate_floor`, sweep 1000 seedów × piętra 1–6.
- [x] Itemy: 4 sloty, mikstury/zwoje, pickup/use/equip/drop, identyfikacja, itemy na mapie w FOV.
- [x] Save/profil: atomowy JSON v1, autosave, permadeath, `known_items` przeżywające śmierć.
- [x] UI: overlay ekwipunku `i` (nawigacja, `e`, `d`), HUD z HP, sprzętem i sumami ataku/obrony.
- [x] Umiejętności M5: 5 skilli z XP/poziomami, XP z akcji bez RNG, awans emituje `SkillRaised`.
- [x] Statusy M5: krwawienie/otrucie (1 HP/turę) i siła (+2 atak), tik przed AI, śmierć od statusu.
- [x] Content M5: `skills.toml` z perkami (informacyjne), `on_hit` potworów, mikstura siły.
- [x] Ekwipunek M5: `Action::Unequip` (darmowa) i klawisze `b`/`p`/`a`/`r` w overlayu.
- [x] Save M5: JSON v2 z umiejętnościami i statusami, migracja v1→v2, brak podwójnego tika po load.
- [x] UI M5: panel umiejętności z paskami i perkami, panel statusów, HUD XP z `overall_progress`.
- [x] Profil M6: `PROFILE_VERSION = 2` z rekordami, insightami, ulepszeniami i `last_run`; migracja v1→v2 domyślnymi polami.
- [x] Drzewko M6: `upgrades.toml` (witalność → potęga/ochrona), koszt `cost*(L+1)`, `BuyError`, bonusy w `World::new_with`.
- [x] Raport M6: śmierć nagrywana raz, `DeathReport` na ekranie śmierci (insighty, rekordy, numer próby), stabilny `cause`.
- [x] Panel M6: zakładka „Od ostatniej próby” z deltami `▲`/`▼` i „Pierwsza próba”.
- [x] Overlay M6: `m` w grze i po śmierci, zakup `e`, trwały zapis profilu, blokady; render 100×30/120×40.
- [x] Save M6: jawna `save::migrate`, testy v1/v2/v3.

## 9. Znane długi i pułapki

- **Perki są informacyjne** — odblokowują się na poziomie 3 i są tylko wyświetlane; nie dają bonusów do statystyk (świadome, M5).
- **MP to placeholder `(0,0)`** — brak systemu many; pasek MP czeka na przyszły etap.
- **Ulepszenia działają od następnej próby** — zakup nie zmienia bieżącego `World`; bonusy wchodzą przez `World::new_with` przy `open`/`restart`.
- **Wczesne piętra są zbyt łatwe** — balans contentu/spawnu w M7.
- **AI czasem stoi w korytarzu** — wg przeglądów ok. 1,5% tur (`Flee`/A* bez kroku); obserwować przy M7.
- **`actions/checkout@v4`** w CI — do podbicia na `@v5`.
- **`noise` i `pathfinding`** — `pathfinding` używany w `ai.rs`, `noise` zarezerwowany (M7); nie usuwać bez decyzji.
- **`World::new`, `World::new_known` i `App::new` są `#[cfg(test)]`** — produkcyjnie `World::new_with` / `App::open`.
- **`?` ekran pomocy** — planowany w M8; obecnie nieobsługiwany w `app.rs`.
- **`content::skill(SkillId)`** — jedyny wyjątek od „content nie zna sim”; `content` importuje czysty `SkillId`. Nie dokładać tam logiki.
- **Migracje zapisu i profilu** — save v1→v2 oraz profil v0/v1→v2 obsłużone; profil o wersji przyszłej (> 2) jest odrzucany, a uszkodzony dokument przenoszony do `profile.corrupt-*.json` i raportowany. Przyszłe wersje dodawać w `migrate`/`load` z testem.
- **Vaulty są opcjonalne i tylko od piętra 2** — 50% szans na piętro i jeden vault; przy zerwanej spójności stampowanie jest w pełni revertowane, więc piętro może zostać bez vaulta. Zapis nie przechowuje informacji o vaulcie (mapa, itemy i potwory już w save).

## 10. Następny etap M7 — plan wykonania

Cel z `roadmap.md`: zawartość i balans. Punkt startowy:

1. **Biomy** — 3 zestawy kafli/palety/tabel spawnu (Zalane Krypty, Zgliszcza, Kuźnie) wybierane po piętrze. **(1/4 gotowe: 2026-12-11)**
2. **Bossy i minibossy** — własne szablony, gwarantowany spawn na piętrze progowym, nagroda.
3. **Bestiariusz** — trwała wiedza o słabościach potworów, czytana z profilu.
4. **Mutacje/klątwy** — tradeoffy nakładane przy zejściu; wpływ na statystyki i AI.
5. **Zegar zagłady** — presja czasowa na piętrze.
6. **Vaulty** — prefabrykaty mapy + loot, przeniesione z M2. **(2/4 gotowe: 2026-12-12)**
7. **Balans i sweep** — 1000 seedów: win rate, długość prób, krzywa trudności.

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
| Wszystkie testy | `cargo test` | **294 passed**, 0 failed |
| Sweep 1000 seedów (mapy) | `cargo test thousand_seeds_are_connected_and_have_one_stairs` | ok (piętra 1–6) |
| Sweep 1000 seedów (vaulty) | `cargo test sim::vault::tests::thousand_seeds_keep_vaulted_floors_valid` | ok |
| Vault: determinizm | `cargo test sim::vault::tests::placement_is_deterministic` | ok |
| Vault: revert przy zerwanej spójności | `cargo test sim::vault::tests::try_stamp_reverts` | ok |
| Vault: piętro 1 bez vaulta | `cargo test sim::vault::tests::floor_one_never_places_a_vault` | ok |
| Vault: walidacja prefabów | `cargo test content::tests::vault_validation` | ok |
| Sweep 1000 seedów (potwory) | `cargo test thousand_seeds_spawn_valid_monsters_on_six_floors` | ok |
| Sweep 1000 seedów (itemy) | `cargo test thousand_seeds_spawn_valid_items_on_six_floors` | ok |
| Biomy: cykl pięter | `cargo test sim::biome::tests` | ok |
| Biomy: pule potworów/itemów | `cargo test sim::world::tests::biome_pools_follow_the_floor` oraz `sim::spawn::tests::forge_floors` | ok |
| Biomy: tytuł i paleta mapy | `cargo test ui::map_view::tests::biome` | ok |
| Roundtrip zapisu v2 | `cargo test save::tests::roundtrip_preserves_the_run_state` | ok |
| Migracja v1→v2 i odrzucenie v3 | `cargo test save::tests::version_` | ok |
| Profil v2 i migracja | `cargo test meta::profile::tests::profile_v2` oraz `version_one_profile` | ok |
| Profil: v0/v2, v3, korupcja | `cargo test meta::profile::tests::` (`missing_version`, `version_two`, `future_profile`, `corrupt_profile`, `unreadable_profile`) | ok |
| Seed po wznowieniu | `cargo test app::tests::resuming_uses_the_saved_seed` | ok |
| Ostrzeżenie o profilu | `cargo test app::tests::open_warns_when_the_profile_is_corrupt` | ok |
| Perki na ekranie śmierci | `cargo test ui::death_screen::tests::death_screen_lists_unlocked_perks` | ok |
| Insighty i rekordy | `cargo test meta::profile::tests::record_run` | ok |
| Zakup i bonusy | `cargo test meta::profile::tests::buy` oraz `bonuses_sum` | ok |
| Bonusy startowe | `cargo test sim::world::tests::meta_bonuses` | ok |
| Raport raz na śmierć | `cargo test app::tests::death_records_the_run_exactly_once` | ok |
| Overlay ulepszeń | `cargo test ui::meta::tests` | ok |
| Panel postępu | `cargo test ui::sidebar::tests::progress_tab` | ok |
| Brak podwójnego tika | `cargo test save::tests::statuses_do_not_tick_twice_after_load` | ok |
| Ciągłość RNG po load | `cargo test save::tests::rng_stream_continues_after_load` | ok |
| Atomowość i compact save | `cargo test save::tests::save_is_atomic_and_overwrites` oraz `compact_save_has_no_pretty_whitespace` | ok |
| Profil przeżywa śmierć | `cargo test app::tests::death_deletes_the_save_but_keeps_the_profile` | ok |
| PTY smoke | ręcznie: `cargo run -- --seed 1 --new --save-dir /tmp/ykw-smoke`, zagraj turę, wyjdź `q` | terminal wraca do normalnego trybu, brak paniki |

Uwaga: `cargo run` jest interaktywne (TUI) — agent nie uruchamia go w testach.
Liczbę 294 weryfikuje sama komenda `cargo test`.
