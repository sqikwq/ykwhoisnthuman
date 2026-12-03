# Roadmap — ykwhoisnthuman

Terminalowy roguelike (Rust + ratatui + crossterm, setting: mroczne fantasy / loch).

> **Zasada aktualizacji:** po ukończeniu dowolnego etapu lub zadania zmień `[ ]` na `[x]`,
> uzupełnij datę w nawiasie i dopisz wpis w sekcji **Changelog** na dole.
> Nie usuwaj ukończonych pozycji — roadmapa jest też historią projektu.
> Zaktualizuj też pole **Aktualny etap**.

**Aktualny etap:** M1 — Layout UI (Preset A)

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

## M1 — Layout UI (Preset A)
Cel: dokładny podział ekranu zgodny z projektem, odporny na resize.

- [ ] Sidebar: `clamp(W/5, 22, 30)` kolumn, zakładki Skille / Postęp / Statusy
- [ ] Mapa: reszta szerokości, górna część ekranu
- [ ] HUD: `clamp(H/6, 5, 8)` wierszy — HP/MP/XP, ekwipunek, 3 linie logu
- [ ] Minimalny rozmiar 100×30 z czytelnym komunikatem
- [ ] Overlay debug (F1): FPS, seed, rozmiar terminala, tura
- [ ] Testy jednostkowe layoutu dla różnych `W×H`

**Kryterium akceptacji:** dla 120×40 mapa ma 96×34, sidebar 24 kol., HUD 6 wierszy; resize nie psuje proporcji.

## M2 — Mapa i ruch
- [ ] Procgen: BSP + pieczary + vaulty, walidacja spójności (flood fill)
- [ ] Ruch `@`: hjkl / strzałki / yubn, tura liczona
- [ ] FOV (shadowcasting) + mgła wojny + pamięć mapy
- [ ] Kamera podążająca za graczem
- [ ] Schody (`>`), przejścia między piętrami
- [ ] Deterministyczny RNG z seeda

**Kryterium akceptacji:** ten sam seed daje identyczny loch; 1000 seedów przechodzi walidację connectivity.

## M3 — Walka i AI
- [ ] HP, obrażenia, trafienia/krytyki, śmierć
- [ ] Potwory: szczur, szkielet, ghul, kultysta
- [ ] AI: patrol, pogoń, ucieczka, tropienie po hałasie
- [ ] Log zdarzeń + kolorowe komunikaty
- [ ] Ekran śmierci z podsumowaniem próby

**Kryterium akceptacji:** pełna pętla walki bez crashy, log pokazuje wszystkie zdarzenia.

## M4 — Przedmioty i ekwipunek
- [ ] Sloty: broń, pancerz, akcesorium, pierścień
- [ ] Mikstury i zwoje, identyfikacja
- [ ] Podnoszenie (`g`), ekwipunek (`i`), użycie, wyrzucanie
- [ ] Ekwipunek widoczny w dolnym HUD
- [ ] Save/load stanu gry (atomowy zapis po turze)

**Kryterium akceptacji:** ekwipunek przetrwa save/load, identyfikacja działa między próbami.

## M5 — Skille i perki
- [ ] Wzrost umiejętności przez użycie (walka, magia, skradanie)
- [ ] Lewy panel: poziomy, paski postępu, aktywne statusy
- [ ] Perki odblokowywane na progach poziomów
- [ ] Efekty statusowe (krwawienie, otrucie, buffy)

**Kryterium akceptacji:** użycie skilla zwiększa jego XP i poziom, panel odzwierciedla stan w czasie rzeczywistym.

## M6 — Meta-progresja i raport próby
- [ ] Trwały profil (`meta/profile.rs`) niezależny od zapisu próby
- [ ] Panel „Od ostatniej próby": diff stanu trwałego (`▲`/`▼`)
- [ ] Ekran śmierci z raportem: głębokość, zabójca, rekordy, odblokowania
- [ ] Insight jako waluta meta + drzewko trwałych ulepszeń
- [ ] Migracje formatu zapisu (wersjonowanie)

**Kryterium akceptacji:** po śmierci i restarcie panel pokazuje poprawne delty, a postępy są zachowane.

## M7 — Zawartość i balans
- [ ] 3 biomy: Zalane Krypty, Zgliszcza, Kuźnie
- [ ] Bossy piętrowe, minibossy
- [ ] Bestiariusz uczący słabości
- [ ] Mutacje/klątwy z tradeoffem
- [ ] Zegar zagłady na piętrze
- [ ] Sweep symulacji na 1000 seedów (win rate, długość prób)

**Kryterium akceptacji:** brak przegenerowanych/nieprzechodnich lochów, krzywa trudności rośnie z głębokością.

## M8 — Polish i wydanie
- [ ] Auto-explore, travel, powtórzenie akcji
- [ ] Animacje glifów, opcjonalny dźwięk
- [ ] Tryb ASCII-only, paleta dla daltonistów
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
