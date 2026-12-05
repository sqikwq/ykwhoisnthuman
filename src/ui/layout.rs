//! Pure, testable screen layout (Preset A).
//!
//! This module is the single source of truth for the proportions described in
//! `AGENTS.md` and `roadmap.md`: the sidebar takes `clamp(W/5, 22, 30)` columns
//! on the left, the HUD takes `clamp(H/6, 5, 8)` rows at the bottom, and the
//! map fills whatever is left. Everything here is deterministic and free of
//! rendering concerns, so it can be tested headless.

use std::fmt;

use ratatui::layout::Rect;

/// Smallest terminal width that can host the full layout.
pub const MIN_WIDTH: u16 = 100;
/// Smallest terminal height that can host the full layout.
pub const MIN_HEIGHT: u16 = 30;

/// Lower bound for the sidebar width, in columns.
const SIDEBAR_MIN: u16 = 22;
/// Upper bound for the sidebar width, in columns.
const SIDEBAR_MAX: u16 = 30;

/// Lower bound for the HUD height, in rows.
const HUD_MIN: u16 = 5;
/// Upper bound for the HUD height, in rows.
const HUD_MAX: u16 = 8;

/// The three non-overlapping regions that make up the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameLayout {
    /// Left column above the HUD.
    pub sidebar: Rect,
    /// Remaining top-right area.
    pub map: Rect,
    /// Full-width strip along the bottom.
    pub hud: Rect,
}

/// Reason why a terminal cannot host the Preset A layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayoutError {
    /// The terminal is smaller than [`MIN_WIDTH`] × [`MIN_HEIGHT`].
    TooSmall {
        /// Actual terminal width.
        width: u16,
        /// Actual terminal height.
        height: u16,
        /// Required width.
        min_width: u16,
        /// Required height.
        min_height: u16,
    },
}

impl fmt::Display for LayoutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooSmall {
                width,
                height,
                min_width,
                min_height,
            } => write!(
                f,
                "terminal too small: {width}x{height}, requires at least {min_width}x{min_height}"
            ),
        }
    }
}

impl std::error::Error for LayoutError {}

/// Splits `area` into the sidebar, map, and HUD regions.
///
/// The regions never overlap and together cover `area` exactly. An area smaller
/// than [`MIN_WIDTH`] × [`MIN_HEIGHT`] yields [`LayoutError::TooSmall`] instead
/// of panicking, including degenerate 0×0 terminals.
pub fn compute(area: Rect) -> Result<GameLayout, LayoutError> {
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        return Err(LayoutError::TooSmall {
            width: area.width,
            height: area.height,
            min_width: MIN_WIDTH,
            min_height: MIN_HEIGHT,
        });
    }

    let sidebar_width = (area.width / 5).clamp(SIDEBAR_MIN, SIDEBAR_MAX);
    let hud_height = (area.height / 6).clamp(HUD_MIN, HUD_MAX);

    // The sidebar runs the full height of the map region, above the HUD.
    let body_height = area.height.saturating_sub(hud_height);
    let map_width = area.width.saturating_sub(sidebar_width);

    let sidebar = Rect::new(area.x, area.y, sidebar_width, body_height);
    let map = Rect::new(
        area.x.saturating_add(sidebar_width),
        area.y,
        map_width,
        body_height,
    );
    let hud = Rect::new(
        area.x,
        area.y.saturating_add(body_height),
        area.width,
        hud_height,
    );

    Ok(GameLayout { sidebar, map, hud })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: u16, height: u16) -> Rect {
        Rect::new(0, 0, width, height)
    }

    #[test]
    fn computes_layout_for_120x40() {
        let layout = compute(area(120, 40)).expect("120x40 is supported");

        assert_eq!(layout.sidebar.width, 24);
        assert_eq!((layout.map.width, layout.map.height), (96, 34));
        assert_eq!(layout.hud.height, 6);
        assert_eq!(layout.sidebar.height, 34);
        assert_eq!(layout.hud.width, 120);
    }

    #[test]
    fn computes_layout_for_minimum_100x30() {
        let layout = compute(area(100, 30)).expect("100x30 is supported");

        assert_eq!(layout.sidebar.width, 22);
        assert_eq!((layout.map.width, layout.map.height), (78, 25));
        assert_eq!(layout.hud.height, 5);
    }

    #[test]
    fn rejects_too_small_terminals_without_panicking() {
        for (width, height) in [(80, 24), (0, 0), (99, 30), (100, 29), (1, 1)] {
            let error = compute(area(width, height)).expect_err("must be rejected");

            assert_eq!(
                error,
                LayoutError::TooSmall {
                    width,
                    height,
                    min_width: MIN_WIDTH,
                    min_height: MIN_HEIGHT,
                }
            );
        }
    }

    #[test]
    fn clamps_large_screen_proportions() {
        let layout = compute(area(200, 60)).expect("200x60 is supported");

        assert_eq!(layout.sidebar.width, 30);
        assert_eq!((layout.map.width, layout.map.height), (170, 52));
        assert_eq!(layout.hud.height, 8);
    }

    #[test]
    fn tiles_every_supported_size_without_overlap() {
        for width in MIN_WIDTH..=300 {
            for height in MIN_HEIGHT..=80 {
                let layout = compute(area(width, height)).expect("supported size");

                let sidebar = layout.sidebar;
                let map = layout.map;
                let hud = layout.hud;

                assert_eq!(sidebar.width + map.width, width);
                assert_eq!(hud.height + map.height, height);
                assert_eq!(sidebar.x, 0);
                assert_eq!(map.x, sidebar.width);
                assert_eq!(sidebar.y, map.y);
                assert_eq!(hud.y, map.height);
                assert_eq!(sidebar.width + map.width, hud.width);

                assert!((SIDEBAR_MIN..=SIDEBAR_MAX).contains(&sidebar.width));
                assert!((HUD_MIN..=HUD_MAX).contains(&hud.height));

                for rect in [sidebar, map, hud] {
                    assert!(rect.width > 0, "empty rect at {width}x{height}");
                    assert!(rect.height > 0, "empty rect at {width}x{height}");
                }
            }
        }
    }
}
