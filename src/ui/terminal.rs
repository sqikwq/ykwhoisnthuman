//! Panic-safe terminal setup and restoration.
//!
//! Two independent safety nets are installed:
//!
//! 1. [`install_panic_hook`] runs before `ratatui::try_init` and restores the
//!    terminal before the previously installed (default) hook runs.
//! 2. [`TerminalGuard`] restores the terminal on drop, covering normal exits
//!    and early returns from `main`.

/// Installs a panic hook that restores the terminal first.
///
/// Call this **before** `ratatui::try_init`, which wraps the current hook
/// with its own restore logic.
pub fn install_panic_hook() {
    let previous_hook = std::panic::take_hook();

    std::panic::set_hook(Box::new(move |info| {
        // Ignore errors: we are already panicking.
        let _ = ratatui::try_restore();
        previous_hook(info);
    }));
}

/// RAII guard that restores the terminal when dropped.
pub struct TerminalGuard;

impl TerminalGuard {
    /// Creates the guard.
    pub const fn new() -> Self {
        Self
    }
}

impl Default for TerminalGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // Ignore errors: restoration is best-effort during cleanup.
        let _ = ratatui::try_restore();
    }
}
