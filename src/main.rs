//! Thin binary: parse the CLI and hand over to the library.

use clap::Parser;

fn main() {
    let cli = hoopoe_cms::cli::Cli::parse();
    if let Err(e) = hoopoe_cms::cli::run(cli) {
        // Saved to logs/ if logging was initialised; always printed.
        tracing::error!("{e:#}");
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}
