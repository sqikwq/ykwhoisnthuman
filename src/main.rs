//! Entry point for the `ykwhoisnthuman` terminal roguelike.
//!
//! The binary is intentionally thin: it parses CLI arguments, installs the
//! panic-safe terminal hooks, and hands control to [`app::App`].

mod app;
mod content;
mod meta;
mod save;
mod sim;
mod ui;

use clap::Parser;

/// Command-line interface.
#[derive(Debug, Parser)]
#[command(name = "ykwhoisnthuman", version, about)]
struct Cli {
    /// Seed used for all deterministic generation.
    ///
    /// The default is `0` rather than a random value so that a plain
    /// `cargo run` produces a reproducible run. Pass `--seed <u64>` to
    /// explore a different dungeon.
    #[arg(long, default_value_t = 0)]
    seed: u64,

    /// Enable the debug overlay.
    #[arg(long)]
    debug: bool,
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    // Install our hook before `try_init`, which wraps the current hook with
    // its own restore logic. See `ui::terminal::install_panic_hook`.
    ui::terminal::install_panic_hook();

    let terminal = ratatui::try_init()?;
    let _guard = ui::terminal::TerminalGuard::new();

    let app = app::App::new(cli.seed, cli.debug);
    app.run(terminal)?;

    Ok(())
}
