# Roadmap — ykwhoisnthuman

Terminalowy roguelike (Rust + ratatui + crossterm, setting: mroczne fantasy / loch).

> **Zasada aktualizacji:** po ukończeniu dowolnego etapu lub zadania zmień `[ ]` na `[x]`,
> uzupełnij datę w nawiasie i dopisz wpis w sekcji **Changelog** na dole.
> Nie usuwaj ukończonych pozycji — roadmapa jest też historią projektu.
> Zaktualizuj też pole **Aktualny etap**.

**Aktualny etap:** M8 — Polish i wydanie

---

## M0 — Setup projektu (2026-12-03)
Cel: działający szkielet repo, z którego można bezpiecznie renderować TUI.

- [x] Inicjalizacja projektu Cargo + `.gitignore`
- [x] Zależności: `ratatui`, `crossterm`, `serde`, `serde_json`, `rand`, `rand_chacha`, `noise`, `pathfinding`, `anyhow`, `thiserror`, `clap`
- [x] Panic-safe terminal (panic hook + RAII guard przywracający raw mode)
- [x] `clap`: `--seed <u64>`, `--debug`
- [x] Struktura modułów: `sim/`, `ui/`, `content/`, `meta/`, `save.rs`
- [x] `cargo fmt` + `cargo clippy -D warnings` w CI (GitHub Actions)

**Kryterium akceptacji:** `cargo run` uruchamia i czysto zamyka aplikację, wyjście i panic nie psują terminala.

## M1 — Layout UI (Preset A) (2026-12-03)
Cel: dokładny podział ekranu zgodny z projektem, odporny na resize.

- [x] Sidebar: `clamp(W/5, 22, 30)` kolumn, zakładki Skille / Postęp / Statusy
- [x] Mapa: reszta szerokości, górna część ekranu
- [x] HUD: `clamp(H/6, 5, 8)` wierszy — HP/MP/XP, ekwipunek, 3 linie logu
- [x] Minimalny rozmiar 100×30 z czytelnym komunikatem
- [x] Overlay debug (F1): FPS, seed, rozmiar terminala, tura
- [x] Testy jednostkowe layoutu dla różnych `W×H`

**Kryterium akceptacji:** dla 120×40 mapa ma 96×34, sidebar 24 kol., HUD 6 wierszy; resize nie psuje proporcji.

## M2 — Mapa i ruch (2026-12-05)
- [x] Procgen: BSP + pieczary + walidacja spójności (vaulty przeniesione do M7)
- [x] Ruch `@`: hjkl / strzałki / yubn, tura liczona
- [x] FOV (shadowcasting) + mgła wojny + pamięć mapy
- [x] Kamera podążająca za graczem
- [x] Schody (`>`), przejścia między piętrami
- [x] Deterministyczny RNG z seeda

**Kryterium akceptacji:** ten sam seed daje identyczny loch; 1000 seedów przechodzi walidację connectivity.

## M3 — Walka i AI (2026-12-08)
- [x] HP, obrażenia, trafienia/krytyki, śmierć
- [x] Potwory: szczur, szkielet, ghul, kultysta
- [x] AI: patrol, pogoń, ucieczka, tropienie po hałasie
- [x] Log zdarzeń + kolorowe komunikaty
- [x] Ekran śmierci z podsumowaniem próby

**Kryterium akceptacji:** pełna pętla walki bez crashy, log pokazuje wszystkie zdarzenia.

## M4 — Przedmioty i ekwipunek (2026-12-09)
- [x] Sloty: broń, pancerz, akcesorium, pierścień
- [x] Mikstury i zwoje, identyfikacja
- [x] Podnoszenie (`g`), ekwipunek (`i`), użycie, wyrzucanie
- [x] Ekwipunek widoczny w dolnym HUD
- [x] Save/load stanu gry (atomowy zapis po turze)

**Kryterium akceptacji:** ekwipunek przetrwa save/load, identyfikacja działa między próbami.

## M5 — Skille i perki (2026-12-10)
- [x] Wzrost umiejętności przez użycie (walka, magia, skradanie)
- [x] Lewy panel: poziomy, paski postępu, aktywne statusy
- [x] Perki odblokowywane na progach poziomów
- [x] Efekty statusowe (krwawienie, otrucie, buffy)
- [x] Zdejmowanie sprzętu (`Action::Unequip`) + klawisz w overlayu

**Kryterium akceptacji:** użycie skilla zwiększa jego XP i poziom, panel odzwierciedla stan w czasie rzeczywistym.

## M6 — Meta-progresja i raport próby (2026-12-11)
- [x] Trwały profil (`meta/profile.rs`) niezależny od zapisu próby
- [x] Panel „Od ostatniej próby": diff stanu trwałego (`▲`/`▼`)
- [x] Ekran śmierci z raportem: głębokość, zabójca, rekordy, odblokowania
- [x] Insight jako waluta meta + drzewko trwałych ulepszeń
- [x] Migracje formatu zapisu (wersjonowanie)

**Kryterium akceptacji:** po śmierci i restarcie panel pokazuje poprawne delty, a postępy są zachowane.

## M7 — Zawartość i balans (2026-12-12)
- [x] 3 biomy: Zalane Krypty, Zgliszcza, Kuźnie (2026-12-11)
- [x] Bossy piętrowe, minibossy (2026-12-12)
- [x] Bestiariusz uczący słabości (2026-12-12)
- [x] Mutacje/klątwy z tradeoffem (2026-12-12)
- [x] Zegar zagłady na piętrze (2026-12-12)
- [x] Vaulty z zawartością (prefabrykaty + loot) (2026-12-12)
- [x] Sweep symulacji na 1000 seedów (win rate, długość prób) (2026-12-12)

**Kryterium akceptacji:** brak przegenerowanych/nieprzechodnich lochów, krzywa trudności rośnie z głębokością.

## M8 — Polish i wydanie
- [ ] Auto-explore, travel, powtórzenie akcji
- [ ] Animacje glifów, opcjonalny dźwięk
- [ ] Tryb ASCII-only, paleta dla daltonistów
- [ ] Ekran pomocy (?) z listą klawiszy i legendą glifów
- [ ] Daily seed + tablica wyników
- [ ] README, zrzuty ekranu, binarki release (Linux/macOS/Windows)

**Kryterium akceptacji:** gracz bez znajomości projektu jest w stanie zainstalować i ukończyć próbę.

---

## Changelog

| Data | Etap | Opis |
|---|---|---|
| 2026-12-03 | M0 | Utworzenie roadmapy i pliku `AGENTS.md`, inicjalizacja repozytorium. |
| 2026-12-03 | M0 | Szkielet Cargo (edition 2024), zależności, panic-safe terminal, `clap`, moduły, placeholder UI, CI; `crossterm` przez re-eksport `ratatui::crossterm`. |
| 2026-12-03 | M0 | Poprawki po przeglądzie: spójność nazwy AGENTS.md w dokumentacji, CI przypięte do Rust 1.88.0. |
| 2026-12-03 | M1 | Layout Preset A w `src/ui/layout.rs::compute`: sidebar `clamp(W/5, 22, 30)`, HUD `clamp(H/6, 5, 8)`, mapa reszta; komunikaty dla terminala < 100×30; sidebar z zakładkami (Skille/Postęp/Statusy), HUD HP/MP/XP + ekwipunek + 3 linie logu, mapa z placeholderem `@`; overlay debug F1 (seed, rozmiar, tura, ramki, FPS); 15 testów zielonych. |
| 2026-12-03 | M1 | Poprawki po przeglądzie: tytuł zakładki, jednolite i kontrastowe etykiety pasków, test Esc, wspólny panel(), zawijanie logu. |
| 2026-12-05 | M1 | Domknięcie: globalne tło UI, testy zawijania logu i etykiet na 100x30/120x40. |
| 2026-12-05 | M2 | Procgen BSP/CA z jednoprzebiegowym łączeniem komponentów i walidacją (1000 seedów × piętra 1–3), rekurencyjny shadowcasting (FOV 8, mgła wojny), mapa 120×60, deterministyczny `ChaCha8Rng`, ruch `hjkl`/strzałki/`yubn`, czekanie `.`/`5`, schody `>`, kamera z clampem, `map_view`, overlay debug z pozycją i piętrem; vaulty przesunięte do M7. |
| 2026-12-05 | M2 | Poprawki po przeglądzie: dystans start-schody >= 5, start na otwartym kaflu, poprawny fallback, usunięty allow(dead_code). Zależności noise/pathfinding pozostają zarezerwowane (M3/M7). |
| 2026-12-08 | M3 | Walka i AI: content potworów w `src/content/monsters.toml` (+ `toml`), model `Action`/`Event`/`Monster`/`Player`, deterministyczna formuła obrażeń z 10% krytem, bump-atak, śmierć i restart (`r`), spawn niezależnym RNG (3+2/piętro, limit 18, dystans >= 10), AI Asleep/Patrol/Chase/Flee/Investigate z czystym FOV i A*, kolorowy log 50 linii, ekran śmierci, HUD z realnym HP i licznikiem zabójstw; 83 testy, w tym sweep 1000 seedów spawnu na piętrach 1–3. |
| 2026-12-08 | M3 | Domknięcie: profile.dev opt-level=1, test death screena 100x30, pomiar step z 18 potworami. |
| 2026-12-09 | M4 | Przedmioty i ekwipunek: content itemów + symulacja (sloty, mikstury/zwoje, używanie/equip/drop, identyfikacja), profil trwały (`profile.json`, `known_items`) przeżywający śmierć, save/load JSON v1 z atomowym zapisem, autosave po zmianie stanu, permadeath kasuje zapis, overlay ekwipunku `i` (nawigacja, `e`, `d`), HUD z założonym ekwipunkiem i sumami ataku/obrony, itemy na mapie w zasięgu FOV. |
| 2026-12-09 | M4 | Poprawki po przeglądzie: widoczne wszystkie sloty w HUD i overlayu, walidacja hp przy load, compact save, poprawki opisów. |
| 2026-12-09 | M4 | Dodano HANDOFF.md — pełny stan projektu dla nowej sesji. |
| 2026-12-10 | M5 | Skille, perki i statusy: `sim/skills.rs` (5 umiejętności, XP 40/poziom, awans z przeniesieniem nadmiaru), `sim/status.rs` (krwawienie/otrucie/siła, odświeżanie bez stackowania), XP z akcji (Combat/Melee/Magic/Stealth/Dodge) bez RNG, kolejność `step` z tikiem statusów przed AI, śmierć od statusu (`Cause::Status`), content `skills.toml` + perki (informacyjne), `on_hit` potworów (szczur trucizna, ghul krwawienie), mikstura siły, `Action::Unequip` (darmowa), save v2 z migracją v1, panel umiejętności/statusów z realnych danych, HUD XP z `overall_progress`, klawisze `b/p/a/r` w overlayu, ekran śmierci z przyczyną; 202 testy. |
| 2026-12-10 | M5 | Poprawki po przeglądzie: Stealth XP tylko dla widocznego potwora (FOV), testy `SkillRaised` z `step`, szczur zatruwa, walidacja `Heal(0)`/`Strength(0)`, komentarz o asymetrii migracji, doc-comment `panel()`, literówka placeholdera; 207 testów. |
| 2026-12-11 | M6 | Profil meta v2 (`runs`, `best_depth`, `best_kills`, `total_kills`, `insights`, `upgrades`, `last_run`), formuła insightów `(depth + kills/2).max(1)`, koszt `cost * (L+1)`, drzewko `upgrades.toml` (witalność/potęga/ochrona z walidacją i prerekwizytami), `sim/progression.rs` (`Bonuses`), `World::new_with`, bonusy w `App::open`/`restart`, jawna migracja zapisu `migrate` v1→v2 i odrzucenie v3. |
| 2026-12-11 | M6 | Raport śmierci (insighty, rekordy, numer próby) zapisywany raz przez `run_recorded`, stabilny `cause` (`monster` / `status:<id>`), panel „Od ostatniej próby” z deltami `▲`/`▼`, overlay ulepszeń pod `m` (zakup `e`, trwały zapis profilu, blokady), ekran śmierci i overlay w 100×30/120×40; 242 testy. |
| 2026-12-11 | M6 | Poprawki po przeglądzie: profil odrzuca przyszłe wersje (v0→v1→v2), uszkodzony `profile.json` trafia do `profile.corrupt-{timestamp}.json` i jest raportowany (App loguje ostrzeżenie), wczytana próba zachowuje własny seed (`open`/`restart` liczą od `world.seed`), `record_death` ustawia flagę po potwierdzeniu śmierci, ekran śmierci pokazuje odblokowane perki, overlay ulepszeń liczy wysokość z liczby wpisów; 251 testów. |
| 2026-12-11 | M7 (1/4) | Biomy: `sim/biome.rs` (`BiomeId` + `for_floor` 1–2 Krypty, 3–4 Zgliszcza, 5–6 Kuźnie, cykl 6 pięter), `content/biomes.toml` (palety `crypt/scorch/forge`, pule potworów z wagami i `min_floor`, puste `vaults`), walidacja `BIOME_COLORS`/potworów/wag, nowe gatunki `hound` i `golem`, itemy `ember_charm` (Kuźnie) i `bog_ring` (Krypty) z filtrem `biomes`, spawn potworów i itemów per biom (piętro 1 nadal tylko szczur/szkielet), palety kafli i tytuł `Piętro N — Biom` w mapie, sweep 1000 seedów × piętra 1–6; 271 testów. |
| 2026-12-12 | M7 (2/4) | Vaulty: `src/content/vaults.toml` (3 prefabrykaty `crypt_ossuary`/`scorched_forge`/`forge_cache`; prostokąt `#`/`.`/`$`/`g`, obramowanie z jednym otworem, ≥1 loot) z walidacją `LazyLock` i referencjami w `biomes.toml` (`vaults = [...]` + zgodność dwukierunkowa), `sim/vault.rs` (własny strumień `floor_seed ^ 0x7A17_5EED_7A17_5EED`, tylko od piętra 2, 50%, kandydaci wyłącznie na `Floor` z marginesem, start/schody ≥ 3, otwór łączy się z podłogą, stampowanie `#`→`Wall`, flood fill + revert przy zerwanej spójności, maks. 24 próby), integracja `World::populate_floor` (kolejność: procgen → vaulty → loot → itemy → potwory → strażnicy), loot z puli itemów i strażnicy z puli potworów, deterministyczne testy i sweep 1000 seedów × piętra 1–6; 294 testy. |
| 2026-12-12 | M7 (3/4) | Bossy, bestiariusz i przeklęte przedmioty: `MonsterTemplate` z `boss`/`miniboss`/`weakness`/`weakness_hint` (stała `WEAKNESSES`: fire/silver/holy/frost/acid) i nowe szablony `crypt_lich`/`ash_wyrm`/`forge_titan` (bossy) oraz `hound_alpha`/`skeleton_captain` (minibossy) z kolorami `lich`/`wyrm`/`titan`; `biomes.toml` z `boss` + `minibosses` i walidacją dwukierunkową (boss/miniboss nie w pulach, unikalne bossy); spawn elit w `World::populate_floor` z własnego strumienia `floor_seed ^ 0xB055_5EED_B055_5EED` (boss co 3 piętra z rotacji rosteru — cykl biomów nigdy nie trafia Krypt na wielokrotność 3, miniboss 15% od piętra 2, dystans 12/10 z relaksem do 8), bez przesuwania zwykłych pul i strażników; profil v3 z `seen_monsters`, `record_kill`/`monster_kills`, próg `WEAKNESS_KILLS = 3`, `Event::MonsterKilled { id }` i atomowy zapis profilu po zabójstwie; overlay bestiariusza `v` (`src/ui/bestiary.rs`, `??? (nie spotkany)` → `słabość: ?` → pełna nazwa PL + hint, przewijanie, 100×30/120×40); przeklęte itemy `cursed_blade`/`ash_armor`/`greed_ring` z walidacją `cursed` ⇔ ujemna + dodatnia statystyka, oznaczenie `!`/`(przeklęty)` w HUD, overlayu i logu (`ItemEquipped { cursed }`); sweep 1000 seedów × piętra 1–9; 335 testów. |
| 2026-12-12 | M7 (4/4) | Zegar zagłady i sweep balansu: `World` z `doom_turns`/`doom_started`/`doom_rng`, `doom_for_floor(floor) = 240 + floor × 40`, tik w `step` po statusach i przed AI (pomijany w turze zejścia), `Event::DoomStarted` raz i `Event::DoomSpawn { monster }` co `DOOM_SPAWN_INTERVAL = 25` tur z ważonej puli biomu (bez elit) na wolnym `Floor` w odległości ≥ 10 (relaks 6), pozycja i gatunek z serializowanego `doom_rng` (`floor_seed ^ 0xD00D_5EED_D00D_5EED`); save v3 (`doom_turns`/`doom_rng`/`doom_started`, `migrate` `1 | 2 => 3`, `3 => {}`, reszta `Err`, testy v1/v2/v3/v4, ciągłość strumienia po `load`); UI: pierwsza linia zakładki Statusy `Zagłada: N tur` / `Zagłada nadeszła`, log tłumaczy oba eventy jako ostrzeżenia; `src/sim/bot.rs` (`#[cfg(test)]`) — deterministyczny bot A* do schodów z atakiem sąsiadów, limity 2000 tur/piętro i 30000 tur/run, `#[ignore] balance_sweep_thousand_seeds` (win rate 8,9%, średnio piętro 5,84, 319 tur) i smoke 100 seedów z determinizmem; 349 testów (+1 ignorowany). |
| 2026-12-12 | M7 | Poprawki po przeglądzie: potwory zagłady startują w `AiState::Chase` z celem na graczu i realnie gonią (test dystansu przy samym `Wait`), zwykłe itemy omijają cały prostokąt vaulta (`vault_tiles` w `blocked`), unikalna sól walki `0xC0B1_7A11_5EED_1E55` (rozłączna z `procgen::GOLDEN`), komentarz kolejności overlayów w `ui/mod.rs`, `validate_biomes` wymaga bossa w każdym biomie, `blink` nie teleportuje na kafle potworów, statystyczny test stopy minibossów (8–22% przy 15%), łagodne progi regresyjne i liczniki `DoomStarted`/`DoomSpawn` w sweepe; sweep po zmianach: win rate 9,0%, średnio piętro 5,78, 315,6 tury; 354 testy (+1 ignorowany). |
