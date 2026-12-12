# Zasady dla agentów — ykwhoisnthuman

Aktualny stan i plan na następną sesję: `HANDOFF.md`; bieżący etap: `roadmap.md`.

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
- **Stack:** Rust (edition 2024) + `ratatui` + `crossterm`, dane w TOML (`toml` crate).
- **Zasada nadrzędna:** logika w `src/sim/` nie może zależeć od UI. Symulacja jest
  deterministyczna (seed) i testowalna headless.
- **Dane gry** (potwory, itemy, skille, ulepszenia meta, biomy, vaulty) trzymamy w
  `src/content/` (TOML), nie hardkodujemy ich w logice. `content` może być
  czytane przez `sim` i `ui`, ale sam nie zna ani symulacji, ani terminala.

## Layout UI (Preset A — obowiązujący)

| Element | Reguła |
|---|---|
| Sidebar | `clamp(W/5, 22, 30)` kolumn, pełna wysokość nad HUD |
| HUD | `clamp(H/6, 5, 8)` wierszy, pełna szerokość |
| Mapa | pozostałe miejsce |
| Minimum | 100×30, poniżej czytelny komunikat |

Sidebar: zakładki **Skille** / **Postęp od ostatniej próby** / **Statusy**.
Zakładka Skille czyta z symulacji nazwy (z `content/skills.toml`), poziomy i paski
postępu (`Skills::progress_percent`) oraz pokazuje odblokowane perki (nazwa +
opis, przycinane). Statusy pochodzą z `world.player.statuses` (nazwa + liczba
tur). Zakładka Postęp porównuje bieżącą próbę z `profile.last_run`: piętro,
zabójstwa i tury z deltami `▲`/`▼` (bez zmian = brak strzałki), insighty z
formuły oraz rekord piętra; brak historii daje „Pierwsza próba”. HUD: paski
HP/MP/XP (blok `Bohater`), ekwipunek, 3 linie logu; HP pochodzi z `world.player` i używa
`max_hp_total()` (bonusy z amuletu), XP z `Skills::overall_progress()`, a MP jest
placeholderem `(0,0)` do czasu systemu many. Blok `Ekwipunek` ma maksymalnie 4
linie: `Atak A  Obrona D`, `B: broń  P: pancerz`, `A: akcesorium  R: pierścień`
oraz `Zabójstwa: N` tylko gdy panel ma ≥ 4 wiersze wewnątrz. Przeklęty sprzęt ma
w HUD prefiks `!` (np. `B: !Ostrze…`), a w overlayu ekwipunku sufiks
` (przeklęty)`. Sloty są przycinane po znakach UTF-8 z `…`, więc nic nie wychodzi
poza panel (przy 100×30 nie ma linii `Zabójstwa`). Po śmierci cały ekran zastępuje
`ui/death_screen.rs`, który pokazuje przyczynę z `GameState::Dead { cause }`,
piętro, tury, zabójstwa, seed oraz raport meta z `app.death_report` (zdobyte
insighty, rekordy piętra/zabójstw z „(nowy rekord!)”, numer próby) i listę
odblokowanych w próbie perków (`Perki: …`, przycinana, pomijana gdy brak).
Klawisz `m` otwiera overlay ulepszeń także po śmierci — jest rysowany nad
ekranem śmierci, a jego wysokość wynika z liczby wpisów w `content::upgrades()`.

## Architektura symulacji (sim)

- `src/sim/` nie importuje `ratatui` ani `crossterm`. Każda zmiana stanu jest
  deterministyczna i testowalna headless.
- `Point` (`sim/point.rs`) — współrzędne kratowe (`i32`), `Display` w formacie `x,y`.
- `BiomeId` (`sim/biome.rs`) — trzy biomy (`Crypts`/`Scorched`/`Forges`) ze
  stabilnymi id (`crypts`/`scorched`/`forges`); `for_floor(floor)` mapuje
  1–2 Krypty, 3–4 Zgliszcza, 5–6 Kuźnie i powtarza cykl co 6 pięter.
  `World::biome()` wyprowadza biom z piętra, więc zapis nie przechowuje biomu.
  Palety i pule (potwory z wagami + `min_floor`, zarezerwowane `vaults`)
  pochodzą z `content/biomes.toml` (`content::biome(BiomeId)`, `content::biomes()`).
- `Bonuses` (`sim/progression.rs`) — czysta struktura `max_hp`/`attack`/`defense`
  sumująca trwałe ulepszenia profilu. `World::new_with(seed, known, bonuses)`
  dodaje je do startowych statystyk (maks. HP, HP, atak, obrona) bez wpływu na
  RNG; `World::new_known` istnieje tylko w testach i deleguje z `Bonuses::default()`.
- `Map` (`sim/map.rs`) — kafle `Wall` / `Floor` / `StairsDown`, maski `visible`
  i `explored`; mapa ma **120×60** (`MAP_WIDTH`/`MAP_HEIGHT`), a FOV ma promień
  **8** (`FOV_RADIUS`) i używa rekurencyjnego shadowcastingu (8 oktantów).
- `World` (`sim/world.rs`) — mapa + `Player` + `Vec<Monster>` + piętro + licznik tur
  + seed + zabójstwa + XP + umiejętności (`Skills`) + `GameState`
  (`Playing`/`Dead { cause }`) + zegar zagłady (`doom_turns`, `doom_started`,
  `doom_rng`). Stan zmienia wyłącznie
  `World::step(Action) -> Vec<Event>`; wrappery `try_move`, `wait`, `descend`
  istnieją tylko dla testów (`#[cfg(test)]`). `Move` w ścianę daje
  `Event::Blocked` bez zużycia tury; `Descend` poza schodami nic nie robi.
  Po śmierci `step` zwraca pusty wektor i nie zmienia tury.
  Kolejność `step`: martwy → pusto; rozwiąż akcję; brak tury → zwróć;
  `turn += 1`, clamp HP, FOV; XP za akcję; tik statusów istniejących **przed**
  akcją (nowo nałożone nie tikują); śmierć od statusu kończy turę bez AI;
  tik zegara zagłady (pomijany w turze zejścia); AI potworów (może zabić).
  `Drop`/`Unequip` są darmowe (poza turą). Zwój migotania (`blink`) wybiera
  wyłącznie kafle `walkable`, na których nie stoi żaden potwór.
- `Skills` (`sim/skills.rs`) — 5 umiejętności (`Combat`, `Melee`, `Dodge`,
  `Stealth`, `Magic`) z kumulatywnym XP; poziom = `xp / 40 + 1`. XP bez RNG:
  trafienie +2 Combat (+2 Melee z bronią), zabicie +5 Combat, mikstura/zwój +3
  Magic, udany ruch z potworem w FOV 8 +1 Stealth, otrzymany cios +1 Dodge.
  `Wait`/`Descend`/`Pickup`/`Equip`/`Drop`/`Unequip` bez XP. Awans emituje
  `SkillRaised`; perki są informacyjne (bez bonusów).
- `Status` (`sim/status.rs`) — `Bleed`/`Poison` zadają 1 HP/turę z pominięciem
  obrony, `Strength` daje +2 do ataku. Jedna instancja na rodzaj; ponowne
  nałożenie odświeża do `max(pozostało, nowe)`. Tik, wygaśnięcie i śmierć
  emitują `StatusTicked`/`StatusExpired`/`PlayerDiedByStatus`. Potwory mogą
  nakładać status przez `on_hit` (rzut `combat_rng`), a mikstura siły daje
  `Strength` na 10 tur.
- `Action` (`sim/action.rs`) — `Move { dx, dy }`, `Wait`, `Descend`, `Pickup`,
  `Use(index)`, `Equip(index)`, `Drop(index)`, `Unequip(Slot)`. UI mapuje
  klawisze na akcje, symulacja nigdy nie widzi kodów klawiszy.
- `Event` (`sim/event.rs`) — dane bez tekstu UI: zdarzenia walki i ruchu
  (`PlayerHit`, `MonsterHit`, `MonsterKilled { monster, id }`, `PlayerDied`,
  `PlayerDiedByStatus`, `Descended`, `Blocked`) oraz przedmiotów (`ItemPicked`,
  `ItemUsed`, `ItemEquipped { display_name, slot, cursed }`, `ItemDropped`,
  `ItemUnequipped`, `ItemIdentified { id, real_name }`, `Healed`, `InventoryFull`,
  `NothingHere`, `NoEffect`), a także postępu (`SkillRaised { skill, level }`,
  `StatusApplied`, `StatusTicked`, `StatusExpired`) i zegara zagłady
  (`DoomStarted`, `DoomSpawn { monster }`). Polskie zdania i kolory
  powstają wyłącznie w `ui/log.rs`, `ui/bestiary.rs`, `ui/death_screen.rs` i
  `ui/sidebar.rs`.
- Identyfikacja: `World::display_name(id)` zwraca prawdziwą nazwę dla
  przedmiotów w `world.identified` i dla całej broni/pancerza, a dla
  niezidentyfikowanych mikstur/zwojów — deterministyczny `disguises` z seeda.
  `identified` jest seedowane z profilu przez `World::new_with`.
- Potwory (`sim/entity.rs`) mają `&'static MonsterTemplate` z contentu, `hp`,
  `AiState` (`Asleep`/`Patrol`/`Chase`/`Flee`/`Investigate`) i ostatni znany cel.
  Katalog ma 11 gatunków: 6 zwykłych (`rat`, `skeleton`, `ghoul`, `cultist`,
  `hound`, `golem`), 3 bossy (`crypt_lich`, `ash_wyrm`, `forge_titan`) i 2
  minibossy (`hound_alpha`, `skeleton_captain`). `hound` i `ash_wyrm` nakładają
  krwawienie, `golem` jest wolnym, pancernym stworzeniem Kuźni. Szablony mogą
  deklarować `weakness` (jedna z `WEAKNESSES`: `fire`/`silver`/`holy`/`frost`/
  `acid`) wraz z polskim `weakness_hint`; słabości są na razie czysto
  informacyjne (bestiariusz), walka ich nie konsumuje.
- Walka (`sim/combat.rs`): `dmg = (attack - defense/2).max(1) + rng.range(-2, 3)`,
  potem `.max(1)`; 10% szansy na kryt podwajający obrażenia. Bump na kafel
  potwora = atak gracza (gracz się nie rusza, tura mija, zawsze trafia). Potwór
  atakuje, gdy po decyzji jest w odległości Chebysheva ≤ 1; monstra też mogą
  krytować (event nie niesie wtedy osobnego pola).
- AI (`sim/ai.rs`): pusta lista sąsiadów nie panikuje. `Asleep` budzi się na
  kontakt wzrokowy (FOV 8) albo hałas w promieniu `noise_radius`; `Patrol` losowo
  stąpa/sto i przechodzi w `Chase`; `Chase`/`Investigate` idą po A* (8 sąsiadów,
  koszt 10/14) do ostatniej pozycji gracza, omijając ściany, innych potworów
  i gracza; `Flee` włącza się raz przy `hp * 100 <= max_hp * flee_hp_percent`
  i graczu ≤ 2 kafle, trwa do końca i maksymalizuje dystans (albo atakuje
  w kozi rogu). Hałas robi `Move` (także bump-atak) i `Descend`; `Wait` nie.
- `GameRng` (`sim/rng.rs`) opakowuje `ChaCha8Rng`. Seed piętra to
  `seed ^ (floor * 0x9E3779B97F4A7C15)` (`procgen::floor_seed`), kolejne próby
  procgenu używają `floor_seed ^ (attempt * 0x9E3779B97F4A7C15)`. Walka ma
  osobny strumień `seed ^ 0xC0B1_7A11_5EED_1E55` (unikalna nieparzysta sól,
  różna od `procgen::GOLDEN` i pozostałych soli), a spawn
  `GameRng::new(floor_seed ^ 0x5EED_5EED_5EED_5EED)` — akcje gracza nie zmieniają
  ani spawnu, ani procgenu.
- Spawn potworów: liczba `(3 + floor * 2).min(18)`, kafle `Floor`, nie na graczu,
  nie na schodach, dystans Chebysheva od startu ≥ 10 (relaksowany tylko na
  mikro-mapach), bez duplikatów. Pula pochodzi z biomu piętra
  (`content::biome(BiomeId::for_floor(floor))`): wpisy z `min_floor <= floor`
  losowane wagami z TOML. Na piętrze 1 (Krypty) wypadają wyłącznie `rat` i
  `skeleton` 50/50, bo głębsze wpisy mają `min_floor = 2`; od piętra 2 dochodzą
  `ghoul`/`cultist`, a Zgliszcza i Kuźnie mają własne pule.
- Bossy i minibossy: na każdym piętrze podzielnym przez 3 spawnuje się **jeden**
  boss (poza formułą zwykłego spawnu), a na piętrach niebędących bossowymi od
  piętra 2 jest 15% szansy na miniboss z `biome.minibosses`. Elita ma własny
  strumień `floor_seed ^ 0xB055_5EED_B055_5EED`, więc nie przesuwa zwykłych
  potworów ani strażników vaultów. Boss wybierany jest z rosteru bossów (kolejność
  `BiomeId::ALL`, start od biomu pierwszego piętra bossa i rotacja), bo cykl
  biomów co 2 piętra nigdy nie trafia Krypt na wielokrotność 3 — bez rotacji
  `crypt_lich` byłby nieosiągalny; miniboss pochodzi z puli bieżącego biomu.
  Kafel elity to wyłącznie `Floor`, nie gracz, nie schody, nie loot/itemy,
  nie kafle vaulta ani inne potwory; dystans Chebysheva ≥ 12 dla bossa (relaks
  do 8 na mikro-mapach) i ≥ 10 dla minibossa. Bossy mają `flee_hp_percent = 0`.
  Testy: 1000 seedów × piętra 1–9.
- Zegar zagłady (`sim/world.rs`): każda próba ma `doom_turns` = `doom_for_floor(floor)`
  = **240 + floor × 40** tur; licznik spada o 1 na turę zużywającą czas (darmowe
  akcje, śmierć i tura zejścia go nie ruszają) i zatrzymuje się na 0. Po dojściu
  do 0 `step` emituje raz `Event::DoomStarted`, a następnie co
  `DOOM_SPAWN_INTERVAL = 25` tur (mnożniki bezwzględnego `turn`, bez dodatkowego
  licznika w zapisie) przyzywa `Event::DoomSpawn { monster }`. Dodatkowy potwór
  pochodzi z ważonej puli biomu (bez bossów/minibossów) i staje wyłącznie na
  `Floor`, nie na graczu/schodach/itemach/innych potworach, w odległości
  Chebysheva ≥ 10 (relaks do 6 na mikro-mapach). Pozycję i gatunek losuje osobny,
  serializowany strumień `doom_rng` = `floor_seed ^ 0xD00D_5EED_D00D_5EED`, więc
  determinizm i ciągłość po `load` są zachowane. Przyzwane potwory startują
  w `AiState::Chase` z `target = player.pos` (realnie gonią, a nie czekają
  obudzone). `new_with`/`load_floor` startują pełny zegar; zakładka Statusy
  pokazuje pierwszą linię `Zagłada: N tur` / `Zagłada nadeszła`.
- Procgen: nieparzyste piętra BSP, parzyste cellular automata. Po generacji
  następuje jednoprzebiegowe łączenie komponentów L-korytarzami oraz walidacja:
  flood fill od gracza, dokładnie jedna `StairsDown`, minimum 25% podłogi,
  maksymalnie 5 prób. Start i schody dzieli dystans Chebysheva **≥ 5**
  (relaksacja do 3 tylko dla małych lochów), a start leży na kaflu otwartym
  (≥ 2 ortogonalnych sąsiadów, preferowane ≥ 3). `fallback_floor()` daje
  deterministyczny, walidowany pokój ze startem w środku i schodami w odległości
  ≥ 5. Vaulty dokłada po procgenie `sim/vault.rs`.
- Vaulty (`sim/vault.rs`): prefabrykaty z `content/vaults.toml` (prostokąt
  `#`/`.`/`$`/`g`, dokładnie jeden otwór `.` w obramowaniu poza narożnikiem,
  ≥ 1 `$`, wymiary 3..=15 × 3..=15, znane biomy; `biomes.toml` referencjonuje
  `vaults`, a vault musi wymieniać biom z powrotem). Umieszczanie tylko od
  piętra 2, szansa 50%, własny strumień
  `floor_seed ^ 0x7A17_5EED_7A17_5EED`. Kandydat musi być prostokątem złożonym
  wyłącznie z `Floor`, w granicach mapy z marginesem 1, w odległości Chebysheva
  ≥ 3 od startu i schodów, a kafel na zewnątrz otworu musi być `Floor`.
  Stampowanie zamienia `#` na `Wall` i zapamiętuje `$`/`g`; potem flood fill od
  gracza (jedna komponenta, dokładnie jedne schody) — przy porażce pełny revert
  i kolejny kandydat (maks. 24). `World::populate_floor` dokłada loot z puli
  itemów (biom + piętro) i strażników z puli potworów biomu; kolejność: procgen
  → vaulty → loot → itemy (bez całego prostokąta vaulta) → potwory (bez lootu/
  strażników/itemów) → strażnicy → boss/miniboss. `VaultPlacement.tiles` niesie
  cały prostokąt prefabu, więc ani elita, ani zwykły item nie staje na kaflach
  vaulta. Jeden vault na piętro; zapis bez zmian.
- FOV: `map::visible_tiles(map, origin, radius) -> Vec<bool>` jest czystą
  funkcją (bez mutacji mapy), używaną zarówno przez `Map::compute_fov`, jak i
  przez percepcję potworów. `compute_fov` jedynie kopiuje wynik do masek
  `visible`/`explored`.
- Kamera (`ui/map_view.rs`): okno o rozmiarze panelu wyśrodkowane na graczu,
  offset `clamp(0, mapa - widok)`; mapa mniejsza niż widok jest centrowana.
  Tytuł panelu to `Piętro N — <nazwa biomu>` (przycinany do szerokości).
  Glify: `#` ściana, `.` podłoga, `>` schody, `@` gracz, potwory własne glify
  (`r`/`s`/`g`/`c`/`h`/`G`) z koloru contentu, przedmioty własne glify z TOML i
  kolor wg `ItemKind` (`theme::item_color`). Ściany/podłogi/schody używają palety
  biomu (`theme::biome_wall/floor/accent`), a zapamiętane kafle są przyciemnione
  (`theme::DIM`). Kolejność: kafel → przedmiot → potwór → gracz; przedmioty i
  potwory rysowane tylko gdy `map.is_visible`.

## Struktura katalogów

```
src/main.rs        // clap + pętla gry
src/app.rs         // stan aplikacji, klawisze, autosave, restart, raport śmierci
src/sim/           // mapa, FOV, walka, AI, itemy, skille, statusy, biomy, procgen, vaulty, rng, progression, zegar zagłady
src/sim/bot.rs     // deterministyczny bot headless + sweep balansu (tylko #[cfg(test)])
src/ui/            // layout, map_view, sidebar, hud, log, theme, inventory, meta, bestiary
src/content/       // dane w TOML (potwory, itemy, umiejętności/perki, ulepszenia, biomy, vaulty)
src/meta/          // profile.rs — trwały profil gracza (v3)
src/save.rs        // zapis/odczyt JSON, migracje
```

## Komendy

```bash
cargo run                     # uruchomienie / wznowienie zapisu
cargo run -- --seed 123       # deterministyczna próba
cargo run -- --new            # ignoruje istniejący zapis
cargo run -- --save-dir PATH  # nadpisuje katalog zapisu
cargo run -- --debug          # overlay debug (F1)
cargo build                   # kompilacja
cargo test                    # testy
cargo test balance_sweep_thousand_seeds -- --ignored --nocapture   # sweep balansu (1000 seedów)
cargo fmt && cargo clippy --all-targets -- -D warnings
```

- Wersja Rusta jest przypięta przez `rust-toolchain.toml` do **1.88.0**
  (komponenty `rustfmt` i `clippy`).
- `[profile.dev] opt-level = 1` w `Cargo.toml` obowiązuje dla `cargo run`:
  `step` z wieloma potworami (FOV per potwór + A*) jest zbyt wolny przy
  `opt-level = 0`; zostają debug-info i debug-assertions.
- `[profile.test] opt-level = 1` w `Cargo.toml` (dziedziczy po `dev`) utrzymuje
  sweep 1000 seedów poniżej 10 s, zachowując debug-assertions.
- CI: `.github/workflows/ci.yml` uruchamia `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo build` i `cargo test`
  przy push/PR do `main`.

## Zapis i profil (M4–M6)

- Katalog zapisu: `--save-dir` > `YKW_SAVE_DIR` > `XDG_DATA_HOME` >
  `$HOME/.local/share` > `.`. Jawne nadpisania (`--save-dir`, `YKW_SAVE_DIR`)
  są używane bez zmian; dopiero fallbacki doklejają podkatalog
  `ykwhoisnthuman` (`XDG_DATA_HOME/ykwhoisnthuman`,
  `$HOME/.local/share/ykwhoisnthuman`), a ostateczny fallback to bieżący
  katalog `.`.
- `save.json` to JSON z `SAVE_VERSION = 3`. DTO (`SaveGame`, `PlayerSave`,
  `MapSave`, `MonsterSave`, `GroundSave`, `StatusSave`) trzymają owned stringi,
  bo symulacja używa `&'static str`; `visible` nie jest zapisywane — po `load`
  FOV jest liczone od nowa. `GameRng` serializuje stan `ChaCha8Rng`, więc
  losowość jest ciągła po wznowieniu. Umiejętności są w `BTreeMap<String,u32>`
  (`skills`), statusy w `PlayerSave.statuses` (`kind` + `remaining`), a zegar
  zagłady w `doom_turns`, `doom_started` i `doom_rng` (serializowany strumień
  `ChaCha8Rng`).
- Migracje: jawna funkcja `save::migrate(&mut SaveGame)` obsługuje
  `match version { 1 | 2 => 3, 3 => {}, _ => Err }`; dokumenty v1 (bez
  `skills`/`statuses`) i v2 (bez pól zagłady) ładują się z domyślnymi
  wartościami (wszystkie umiejętności na poziomie 1, brak statusów, pełny
  `doom_for_floor(floor)` i strumień `doom_rng_for(seed, floor)`), a wersje
  spoza `1..=3` są odrzucane. Statusy nie tikują przy `load` — tikają dopiero
  w `step`, więc wczytanie nie podwaja obrażeń.
- Zapis jest atomowy (`save.json.tmp` → rename, `create_dir_all`). Uszkodzony
  JSON trafia do `save.corrupt-{timestamp}.json` (bez nadpisywania), a `load`
  zwraca `Err`; `App::open` loguje ostrzeżenie i startuje nową próbę.
- Zapisywana jest tylko żywa próba. Śmierć kasuje `save.json` (permadeath), ale
  zostawia `profile.json`. Autosave następuje po akcji zmieniającej turę,
  ekwipunek, equipment lub przedmioty na ziemi; błąd I/O jest logowany raz na
  sesję („Nie udało się zapisać gry.”).
- `profile.json` (`PROFILE_VERSION = 3`) jest niezależny od próby i trzyma:
  `known_items`, `seen_monsters` (`BTreeMap<id, zabójstwa>` — bestiariusz),
  `runs`, `best_depth`, `best_kills`, `total_kills`, `insights`,
  `upgrades` (`BTreeMap<id, poziom>`), `last_run` (`depth`, `kills`, `turns`,
  `insights_earned`, `seed`, stabilny `cause`) oraz `version`. Migracja
  v0/v1/v2→v3 to domyślne wartości nowych pól + podbicie wersji; wersja przyszła
  (`> PROFILE_VERSION`) jest odrzucana błędem. Uszkodzony albo nieczytelny
  dokument trafia do `profile.corrupt-{timestamp}.json` (bez nadpisywania) i
  `load` zwraca `Err`; `App::open` loguje wtedy ostrzeżenie i startuje z
  domyślnym profilem. Identyfikacja (`ItemIdentified { id, .. }`) dopisuje id i
  zapisuje profil atomowo; `Event::MonsterKilled { id, .. }` woła
  `Profile::record_kill(id)` i zapisuje profil atomowo (błąd I/O logowany raz),
  a `World::new_with(seed, &known_items, profile.bonuses())` przenosi wiedzę
  i bonusy do nowej próby. Próg ujawnienia słabości w bestiariuszu to
  `WEAKNESS_KILLS = 3`.
- Insight to waluta meta: `insights_earned = (depth + kills / 2).max(1)`, a koszt
  poziomu `L` (0-based) to `cost * (L + 1)` liczone saturująco (`level_cost`). Drzewko z `content/upgrades.toml`
  (`vitality` → `might`/`warding`) jest walidowane przy starcie (unikalne id,
  `max_level >= 1`, `cost >= 1`, niepuste teksty, co najmniej jeden niezerowy
  bonus, istniejący prerekwizyt). `Profile::can_buy`/`buy` zwracają `BuyError`
  (`Unknown`/`MaxLevel`/`Locked`/`NotEnoughInsights`) bez polskich tekstów — UI
  tłumaczy je w overlayu `m`. Zakup zapisuje profil natychmiast i działa od
  następnej próby.
- Śmierć raz na próbę: `App::apply` po `GameState::Dead` kasuje `save.json` i —
  jeśli `run_recorded` jeszcze nie ustawione — woła `profile.record_run` z
  bieżącym piętrem, zabójstwami, turami i seedem, ustawia `death_report` i
  zapisuje profil. Flaga `run_recorded` jest ustawiana dopiero po potwierdzeniu
  `GameState::Dead` i resetuje się przy `open`/`restart`, więc kolejne `apply`
  nie naliczają próby dwa razy. `Cause::Monster` mapuje się na `"monster"`, a
  `Cause::Status(kind)` na `"status:<kind.id()>"`.
- Seed próby: `App::open` ustawia `self.seed` z wczytanego `world.seed` (CLI
  `--seed` liczy się tylko dla nowej próby), a `restart` startuje od
  `self.world.seed + 1`. Ekran śmierci czyta `world.seed`, więc raport zawsze
  pokazuje faktyczny seed próby.

## Konwencje

- Klawisze: `hjkl`/strzałki + `yubn`, `.` czekaj, `g` podnieś, `i` ekwipunek,
  `m` ulepszenia meta, `v` bestiariusz, `>` schody, `Tab` sidebar (następna
  zakładka), `1`/`2`/`3` bezpośredni wybór zakładki, `F1` debug, `?` — ekran
  pomocy (planowane w M8), `q`/`Esc` wyjście. Po śmierci działają `r` (nowa
  próba na `seed + 1`, czysty log, zachowany `--debug`), `m` (overlay ulepszeń)
  oraz `q`/`Esc`; ruch jest zablokowany.
- Overlay ulepszeń (`m`): nagłówek pokazuje saldo insightów i notę „działają od
  następnej próby”; lista ma poziom/max, koszt następnego poziomu, opis oraz
  stany `zablokowane: wymaga <nazwa> Lv<n>`, `za mało insightów`, `max`.
  `j`/`k` lub strzałki wybierają, `e`/`Enter` kupuje (profil zapisywany od razu),
  `Esc`/`m` zamyka, a `q` nadal wychodzi. Overlay nie zużywa tury i jest
  rysowany nad normalnym UI oraz nad ekranem śmierci.
- Overlay ekwipunku (`i`): nagłówek `Założone: B:… P:… A:… R:…` pokazuje
  założone przedmioty (przycinany do szerokości), a lista ma 20 slotów `a..t`.
  `j`/`k` lub strzałki wybierają wiersz (clamp do liczby przedmiotów),
  `e`/`Enter` używa mikstury/zwoju albo zakłada sprzęt, `d` wyrzuca,
  `b`/`p`/`a`/`r` zdejmują broń/pancerz/akcesorium/pierścień (`Action::Unequip`,
  darmowa), `Esc`/`i` zamykają. Przy otwartym overlayu ruch, czekanie i schody
  są zablokowane, a `q` nadal wychodzi z gry.
- Overlay bestiariusza (`v`): lista wszystkich potworów w kolejności katalogu —
  nazwa i zabójstwa z profilu, słabość dopiero od `WEAKNESS_KILLS = 3` zabójstw
  (nazwa PL mapowana w UI + `weakness_hint`), wcześniej `słabość: ? (pokonaj 3×)`,
  a nieznany gatunek to `??? (nie spotkany)`. `j`/`k` lub strzałki wybierają
  (lista przewija się, gdy nie mieści się w panelu), `Esc`/`v` zamykają, `q`
  wychodzi. Otwiera się tylko z normalnego ekranu (nie z overlaya ekwipunku),
  nie zużywa tury i jest rysowany nad UI. Przy 100×30 mieści cały katalog.
- Przeklęte przedmioty: `ItemTemplate.cursed` jest dozwolone wyłącznie przy co
  najmniej jednej ujemnej i jednej dodatniej statystyce (walidacja). Efekty
  działają przez istniejące `attack_total`/`defense_total`/`max_hp_total`, a HP
  jest clampowane po zmianie maksimum. Oznaczenie jest czysto UI-owe: `!` w HUD,
  ` (przeklęty)` w overlayu ekwipunku i w logu przy zakładaniu
  (`ItemEquipped { cursed }`). Brak mechaniki zdejmowania klątw.
- Postęp umiejętności (`sim/skills.rs`) i statusy (`sim/status.rs`) są częścią
  stanu symulacji i zapisu; wszelkie teksty (nazwy umiejętności, statusów,
  przyczyn śmierci) powstają w UI z danych, nie w `sim`.
- `content::skill(SkillId)` i `content::biome(BiomeId)` to jedyne wyjątki od
  zasady „content nie zna sim”: `content` importuje lekkie, czyste typy
  `SkillId`/`BiomeId` do wyszukiwania szablonów. Nie przenosić tam logiki
  symulacji.
- Spawn itemów (`sim/spawn.rs`) filtruje katalog po `min_floor` i opcjonalnym
  `biomes` z `items.toml` (puste = wszystkie biomy); pule korzystają z własnego
  strumienia RNG, więc determinizm jest niezależny od akcji gracza.
- Log (`ui/log.rs`) trzyma ostatnie 50 linii (HUD pokazuje 3) i jako jedyny
  tłumaczy `Event` na polskie, kolorowe komunikaty. `sim` nie zawiera tekstów UI.
- Proporcje layoutu liczy wyłącznie `src/ui/layout.rs::compute` — jedno źródło
  prawdy dla sidebara, mapy i HUD. Nie duplikuj tych clampów w widgetach.
- Teksty UI mogą zawierać polskie znaki diakrytyczne (UTF-8, szerokość 1), ale
  **emoji są zabronione** — psują szerokość kolumn.
- Każda zmiana zachowania = test (jednostkowy lub integracyjny).
- Zapis gry atomowy (tmp + rename), wersjonowany z migracjami.
- Jeden commit = jedna logiczna zmiana; opis po polsku lub angielsku, ale konsekwentnie.
- Nie commituj `target/`, sekretów ani plików tymczasowych.
