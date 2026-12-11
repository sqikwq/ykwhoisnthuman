//! Map viewport: camera, tiles, fog of war, and the player glyph.
//!
//! The camera follows the player and is clamped to the map edges. When the map
//! is smaller than the viewport on an axis, it is centered on that axis. All
//! off-map and unexplored cells are left untouched so the panel background
//! shows through.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};

use crate::content;
use crate::sim::map::Tile;
use crate::sim::point::Point;
use crate::sim::world::World;
use crate::ui::{fit_text, panel, theme};

/// Horizontal and vertical placement of the map inside the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Camera {
    /// First map column shown in the viewport.
    offset_x: i32,
    /// First map row shown in the viewport.
    offset_y: i32,
    /// Number of map columns drawn.
    draw_w: i32,
    /// Number of map rows drawn.
    draw_h: i32,
    /// Empty columns on each side when the map is narrower than the view.
    pad_x: i32,
    /// Empty rows on each side when the map is shorter than the view.
    pad_y: i32,
}

/// Computes the map window for a `view`-sized viewport centered on `player`.
fn camera(map_w: i32, map_h: i32, view_w: i32, view_h: i32, player: Point) -> Camera {
    let map_w = map_w.max(0);
    let map_h = map_h.max(0);
    let view_w = view_w.max(0);
    let view_h = view_h.max(0);

    let draw_w = view_w.min(map_w);
    let draw_h = view_h.min(map_h);

    let offset_x = if map_w > view_w {
        (player.x - view_w / 2).clamp(0, map_w - view_w)
    } else {
        0
    };
    let offset_y = if map_h > view_h {
        (player.y - view_h / 2).clamp(0, map_h - view_h)
    } else {
        0
    };

    Camera {
        offset_x,
        offset_y,
        draw_w,
        draw_h,
        pad_x: (view_w - draw_w) / 2,
        pad_y: (view_h - draw_h) / 2,
    }
}

/// Renders the map panel in `area`.
pub fn render(frame: &mut Frame, area: Rect, world: &World) {
    let biome = content::biome(world.biome());
    let title = fit_text(
        &format!("Piętro {} — {}", world.floor, biome.name),
        usize::from(area.width.saturating_sub(2)),
    );
    let block = panel(&title);
    let inner = block.inner(area);

    frame.render_widget(block, area);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let wall = theme::biome_wall(&biome.wall);
    let floor = theme::biome_floor(&biome.floor);
    let accent = theme::biome_accent(&biome.accent);

    let camera = camera(
        i32::from(world.map.width()),
        i32::from(world.map.height()),
        i32::from(inner.width),
        i32::from(inner.height),
        world.player.pos,
    );

    let origin_x = i32::from(inner.x) + camera.pad_x;
    let origin_y = i32::from(inner.y) + camera.pad_y;

    let buffer = frame.buffer_mut();

    for screen_y in 0..camera.draw_h {
        for screen_x in 0..camera.draw_w {
            let point = Point::new(camera.offset_x + screen_x, camera.offset_y + screen_y);

            if !world.map.is_explored(point) {
                continue;
            }

            let Some(tile) = world.map.get(point) else {
                continue;
            };

            let visible = world.map.is_visible(point);
            let (symbol, style) = tile_cell(tile, visible, wall, floor, accent);

            put_cell(
                buffer,
                origin_x + screen_x,
                origin_y + screen_y,
                symbol,
                style,
            );
        }
    }

    // Ground items sit above tiles and below monsters. Like monsters, they are
    // drawn only while the player's current FOV lights their tile.
    for item in &world.ground {
        if !world.map.is_visible(item.pos) {
            continue;
        }

        let Some(template) = content::item(item.template_id) else {
            continue;
        };

        let item_x = origin_x + (item.pos.x - camera.offset_x);
        let item_y = origin_y + (item.pos.y - camera.offset_y);

        put_cell(
            buffer,
            item_x,
            item_y,
            &template.glyph,
            Style::new().fg(theme::item_color(template.kind)),
        );
    }

    // Monsters sit above tiles but below the player. Only monsters in the
    // player's current FOV are drawn; remembered positions stay hidden.
    for monster in &world.monsters {
        if !world.map.is_visible(monster.pos) {
            continue;
        }

        let monster_x = origin_x + (monster.pos.x - camera.offset_x);
        let monster_y = origin_y + (monster.pos.y - camera.offset_y);
        let glyph = monster.template.glyph.to_string();

        put_cell(
            buffer,
            monster_x,
            monster_y,
            &glyph,
            Style::new().fg(theme::monster_color(&monster.template.color)),
        );
    }

    let player_x = origin_x + (world.player.pos.x - camera.offset_x);
    let player_y = origin_y + (world.player.pos.y - camera.offset_y);
    put_cell(
        buffer,
        player_x,
        player_y,
        "@",
        Style::new().fg(theme::PLAYER),
    );
}

/// Returns the glyph and style for a tile, dimming remembered cells.
///
/// Walls, floors, and the stairs accent come from the current biome palette;
/// remembered cells always use [`theme::DIM`].
fn tile_cell(
    tile: Tile,
    visible: bool,
    wall: Color,
    floor: Color,
    accent: Color,
) -> (&'static str, Style) {
    let (symbol, color) = match tile {
        Tile::Wall => ("#", wall),
        Tile::Floor => (".", floor),
        Tile::StairsDown => (">", accent),
    };

    let color = if visible { color } else { theme::DIM };
    (symbol, Style::new().fg(color))
}

/// Writes one cell if it lands inside the buffer.
fn put_cell(buffer: &mut Buffer, x: i32, y: i32, symbol: &str, style: Style) {
    if x < 0 || y < 0 {
        return;
    }

    let (x, y) = (x as u16, y as u16);

    if x >= buffer.area.width || y >= buffer.area.height {
        return;
    }

    let cell = &mut buffer[(x, y)];
    cell.set_symbol(symbol);
    cell.set_style(style);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::App;
    use crate::sim::map::Map;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn draw_app(width: u16, height: u16, app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("test terminal");

        terminal
            .draw(|frame| crate::ui::render(frame, app))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();

        (0..height)
            .map(|y| {
                (0..width)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn camera_centers_a_large_map_on_the_player() {
        let camera = camera(120, 60, 94, 32, Point::new(60, 30));

        assert_eq!(camera.draw_w, 94);
        assert_eq!(camera.draw_h, 32);
        assert_eq!(camera.offset_x, 13);
        assert_eq!(camera.offset_y, 14);
        assert_eq!(camera.pad_x, 0);
        assert_eq!(camera.pad_y, 0);
    }

    #[test]
    fn camera_clamps_offsets_at_the_map_edges() {
        let top_left = camera(120, 60, 94, 32, Point::new(0, 0));
        assert_eq!((top_left.offset_x, top_left.offset_y), (0, 0));

        let bottom_right = camera(120, 60, 94, 32, Point::new(119, 59));
        assert_eq!((bottom_right.offset_x, bottom_right.offset_y), (26, 28));
    }

    #[test]
    fn camera_centers_a_small_map_in_a_larger_view() {
        let camera = camera(10, 8, 40, 20, Point::new(5, 4));

        assert_eq!((camera.offset_x, camera.offset_y), (0, 0));
        assert_eq!((camera.draw_w, camera.draw_h), (10, 8));
        assert_eq!((camera.pad_x, camera.pad_y), (15, 6));
    }

    #[test]
    fn camera_handles_empty_maps_and_views() {
        let camera = camera(0, 0, 10, 10, Point::new(0, 0));

        assert_eq!((camera.draw_w, camera.draw_h), (0, 0));
        assert_eq!((camera.pad_x, camera.pad_y), (5, 5));
    }

    #[test]
    fn render_shows_player_walls_floors_and_the_title() {
        let app = App::new(42, false);
        let text = draw_app(120, 40, &app);

        assert!(text.contains('@'), "buffer was: {text:?}");
        assert!(text.contains('#'), "buffer was: {text:?}");
        assert!(text.contains('.'), "buffer was: {text:?}");
        assert!(
            text.contains("Piętro 1 — Zalane Krypty"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn render_titles_the_biome_of_two_floors() {
        let mut app = App::new(42, false);

        app.world.floor = 3;
        let scorched = draw_app(120, 40, &app);
        assert!(
            scorched.contains("Piętro 3 — Zgliszcza"),
            "buffer was: {scorched:?}"
        );

        app.world.floor = 5;
        let forges = draw_app(120, 40, &app);
        assert!(
            forges.contains("Piętro 5 — Kuźnie"),
            "buffer was: {forges:?}"
        );
    }

    #[test]
    fn biome_title_fits_the_minimum_terminal() {
        let app = App::new(42, false);
        let text = draw_app(100, 30, &app);

        assert!(
            text.contains("Piętro 1 — Zalane Krypty"),
            "buffer was: {text:?}"
        );
    }

    #[test]
    fn biome_palette_colors_tiles_and_dims_memory() {
        let wall = theme::biome_wall("crypt_wall");
        let floor = theme::biome_floor("crypt_floor");
        let accent = theme::biome_accent("crypt_accent");

        let (symbol, style) = tile_cell(Tile::Wall, true, wall, floor, accent);
        assert_eq!(symbol, "#");
        assert_eq!(style.fg, Some(wall));

        let (symbol, style) = tile_cell(Tile::Floor, true, wall, floor, accent);
        assert_eq!(symbol, ".");
        assert_eq!(style.fg, Some(floor));

        let (symbol, style) = tile_cell(Tile::StairsDown, true, wall, floor, accent);
        assert_eq!(symbol, ">");
        assert_eq!(style.fg, Some(accent));

        let (_, style) = tile_cell(Tile::Floor, false, wall, floor, accent);
        assert_eq!(style.fg, Some(theme::DIM));
    }

    #[test]
    fn render_does_not_panic_for_tiny_areas() {
        let world = World::new(1);
        let mut terminal = Terminal::new(TestBackend::new(20, 20)).expect("test terminal");

        for area in [
            Rect::new(0, 0, 0, 0),
            Rect::new(0, 0, 1, 1),
            Rect::new(5, 5, 2, 1),
        ] {
            terminal
                .draw(|frame| render(frame, area, &world))
                .expect("headless draw must not panic");
        }
    }

    #[test]
    fn render_centers_small_map_in_the_view() {
        let mut map = Map::new(4, 3, Tile::Wall);
        map.set(Point::new(2, 1), Tile::Floor);
        map.compute_fov(Point::new(2, 1), 8);

        let mut world = World::new(0);
        world.map = map;
        world.player.pos = Point::new(2, 1);
        world.monsters.clear();

        let mut terminal = Terminal::new(TestBackend::new(20, 9)).expect("test terminal");
        terminal
            .draw(|frame| render(frame, frame.area(), &world))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();
        let text: String = (0..9)
            .map(|y| (0..20).map(|x| buffer[(x, y)].symbol()).collect::<String>())
            .collect();

        assert!(text.contains('@'), "buffer was: {text:?}");
    }

    fn template(id: &str) -> &'static crate::content::MonsterTemplate {
        crate::content::monsters()
            .monsters
            .iter()
            .find(|monster| monster.id == id)
            .expect("template exists")
    }

    /// Draws and returns only the map panel's rows, so unrelated UI text cannot
    /// fake a monster glyph.
    fn draw_map_rows(app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 40)).expect("test terminal");

        terminal
            .draw(|frame| crate::ui::render(frame, app))
            .expect("headless draw");

        let buffer = terminal.backend().buffer();
        let map = crate::ui::layout::compute(Rect::new(0, 0, 120, 40))
            .expect("120x40 is supported")
            .map;

        (map.top()..map.bottom())
            .map(|y| {
                (map.left()..map.right())
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect()
    }

    #[test]
    fn visible_monsters_are_drawn_and_hidden_ones_are_not() {
        let mut app = App::new(42, false);
        app.world.monsters.clear();

        let player = app.world.player.pos;
        let visible = (0..9)
            .flat_map(|dy| (0..9).map(move |dx| player.offset(dx - 4, dy - 4)))
            .find(|&point| {
                point != player
                    && app.world.map.is_visible(point)
                    && app.world.map.is_walkable(point)
            })
            .expect("the player has a visible neighbour");

        app.world
            .monsters
            .push(crate::sim::entity::Monster::new(template("ghoul"), visible));

        let map = draw_map_rows(&app);
        assert!(map.contains('g'), "visible ghoul glyph missing: {map:?}");

        // Put the ghoul on a remembered but currently invisible tile.
        app.world.monsters[0].pos = (0..i32::from(app.world.map.height()))
            .flat_map(|y| (0..i32::from(app.world.map.width())).map(move |x| Point::new(x, y)))
            .find(|&point| app.world.map.is_walkable(point) && !app.world.map.is_visible(point))
            .expect("an invisible walkable tile exists");

        let map = draw_map_rows(&app);
        assert!(
            !map.contains('g'),
            "hidden ghoul glyph must not be drawn: {map:?}"
        );
    }

    #[test]
    fn ground_items_are_drawn_only_in_the_fov() {
        let mut app = App::new(42, false);
        app.world.monsters.clear();
        app.world.ground.clear();

        let player = app.world.player.pos;
        let visible = (0..9)
            .flat_map(|dy| (0..9).map(move |dx| player.offset(dx - 4, dy - 4)))
            .find(|&point| {
                point != player
                    && app.world.map.is_visible(point)
                    && app.world.map.is_walkable(point)
            })
            .expect("the player has a visible neighbour");
        let hidden = (0..i32::from(app.world.map.height()))
            .flat_map(|y| (0..i32::from(app.world.map.width())).map(move |x| Point::new(x, y)))
            .find(|&point| app.world.map.is_walkable(point) && !app.world.map.is_visible(point))
            .expect("an invisible walkable tile exists");

        app.world.ground = vec![
            crate::sim::item::GroundItem {
                pos: visible,
                template_id: "war_axe",
            },
            crate::sim::item::GroundItem {
                pos: hidden,
                template_id: "potion_healing",
            },
        ];

        let map = draw_map_rows(&app);

        assert!(map.contains(')'), "visible axe glyph missing: {map:?}");
        assert!(
            !map.contains('!'),
            "hidden potion glyph must not be drawn: {map:?}"
        );
    }
}
