//! Terminal output: cargo-style status lines, with color only where the terminal can show it.

use std::env;
use std::io::{self, IsTerminal, Write};
use std::sync::OnceLock;

/// Like `outln!`, but a closed stdout (`ferrocord status | head -1`) is not a panic.
macro_rules! outln {
    () => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout());
    }};
    ($($arg:tt)*) => {{
        use std::io::Write as _;
        let _ = writeln!(std::io::stdout(), $($arg)*);
    }};
}
pub(crate) use outln;

/// Whether ANSI styling is acceptable at all: honors NO_COLOR, skips dumb terminals and classic
/// Windows consoles, which don't interpret escape codes unless the program asks them to.
fn styling_allowed() -> bool {
    static ALLOWED: OnceLock<bool> = OnceLock::new();
    *ALLOWED.get_or_init(|| {
        let no_color = env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty());
        let dumb_terminal = env::var("TERM").is_ok_and(|term| term == "dumb");
        let legacy_windows = cfg!(windows)
            && ["WT_SESSION", "ANSICON", "TERM_PROGRAM"]
                .iter()
                .all(|name| env::var_os(name).is_none());
        !(no_color || dumb_terminal || legacy_windows)
    })
}

fn paint(is_terminal: bool, codes: &str, text: &str) -> String {
    if is_terminal && styling_allowed() {
        format!("\x1b[{codes}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

fn paint_stdout(codes: &str, text: &str) -> String {
    paint(io::stdout().is_terminal(), codes, text)
}

pub fn bold(text: &str) -> String {
    paint_stdout("1", text)
}

pub fn dim(text: &str) -> String {
    paint_stdout("2", text)
}

pub fn green(text: &str) -> String {
    paint_stdout("32", text)
}

pub fn yellow(text: &str) -> String {
    paint_stdout("33", text)
}

pub fn red(text: &str) -> String {
    paint_stdout("31", text)
}

/// A right-aligned label followed by a message: `   Installing Stable (/opt/discord/resources)`.
pub fn status(label: &str, message: &str) {
    outln!(
        "{} {message}",
        paint_stdout("1;32", &format!("{label:>12}"))
    );
}

/// Prints an error, and an optional hint, to stderr.
pub fn error(message: &str, hint: Option<&str>) {
    let is_terminal = io::stderr().is_terminal();
    eprintln!("{} {message}", paint(is_terminal, "1;31", "error:"));
    if let Some(hint) = hint {
        eprintln!("{} {hint}", paint(is_terminal, "2", "  hint:"));
    }
}

/// Prints `label` and reads one line, trimmed and lowercased. `None` at the end of the input.
pub fn prompt(label: &str) -> Option<String> {
    let _ = write!(io::stdout(), "{label}");
    io::stdout().flush().ok()?;
    let mut line = String::new();
    match io::stdin().read_line(&mut line) {
        Ok(0) | Err(_) => {
            outln!();
            None
        }
        Ok(_) => Some(line.trim().to_lowercase()),
    }
}
