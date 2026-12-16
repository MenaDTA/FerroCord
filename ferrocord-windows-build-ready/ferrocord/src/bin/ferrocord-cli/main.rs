//! FerroCord: installs custom JavaScript tweaks (plugins) into a local Discord.

mod ui;

use std::env;
use std::process::ExitCode;

use ferrocord::bundle::BUNDLE;
use ferrocord::discord::{self, Channel, Install};
use ferrocord::patch::{self, Outcome, State};
use ui::outln;

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
Install custom tweaks into a local Discord.

Usage: ferrocord [COMMAND] [TARGET]

Commands:
  install      Back up app.asar, then add the loader and plugins
  update       Refresh the loader and plugins
  uninstall    Restore the original app.asar
  status       List Discord installs and their state

TARGET is stable, ptb, canary, dev or all. It can be left out when only one
Discord install exists. Without a command, an interactive menu opens.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Install,
    Update,
    Uninstall,
}

impl Action {
    fn parse(word: &str) -> Option<Action> {
        match word {
            "install" => Some(Action::Install),
            "update" => Some(Action::Update),
            "uninstall" => Some(Action::Uninstall),
            _ => None,
        }
    }

    fn progressive(self) -> &'static str {
        match self {
            Action::Install => "Installing",
            Action::Update => "Updating",
            Action::Uninstall => "Restoring",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Target {
    /// The only install, when there is exactly one.
    Auto,
    All,
    Channel(Channel),
}

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Menu,
    Status,
    Run(Action, Target),
}

#[derive(Debug, PartialEq, Eq)]
enum Request {
    Help,
    Version,
    Work(Command),
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let request = match parse(&args) {
        Ok(request) => request,
        Err(message) => {
            ui::error(&message, Some("see `ferrocord --help`"));
            return ExitCode::from(2);
        }
    };

    match request {
        Request::Help => outln!("ferrocord {VERSION}\n{HELP}"),
        Request::Version => outln!("ferrocord {VERSION}"),
        Request::Work(command) => return work(command),
    }
    ExitCode::SUCCESS
}

fn parse(args: &[String]) -> Result<Request, String> {
    let mut words = args.iter().map(String::as_str);
    let request = match words.next() {
        None => Request::Work(Command::Menu),
        Some("-h" | "--help" | "help") => Request::Help,
        Some("-V" | "--version") => Request::Version,
        Some("status") => Request::Work(Command::Status),
        Some(word) => match Action::parse(word) {
            Some(action) => Request::Work(Command::Run(action, parse_target(words.next())?)),
            None => return Err(format!("unknown command `{word}`")),
        },
    };
    match words.next() {
        Some(extra) => Err(format!("unexpected argument `{extra}`")),
        None => Ok(request),
    }
}

fn parse_target(word: Option<&str>) -> Result<Target, String> {
    match word {
        None => Ok(Target::Auto),
        Some("all") => Ok(Target::All),
        Some(text) => Channel::from_slug(text)
            .map(Target::Channel)
            .ok_or_else(|| {
                format!("unknown target `{text}` (use stable, ptb, canary, dev or all)")
            }),
    }
}

fn work(command: Command) -> ExitCode {
    let installs = discord::detect();
    if installs.is_empty() {
        ui::error("no Discord installation found", None);
        return ExitCode::FAILURE;
    }

    match command {
        Command::Menu => {
            menu(&installs);
            ExitCode::SUCCESS
        }
        Command::Status => {
            print_installs(&installs);
            outln!();
            print_plugins();
            ExitCode::SUCCESS
        }
        Command::Run(action, target) => match select(&installs, &target) {
            Ok(targets) if run(action, &targets) => ExitCode::SUCCESS,
            Ok(_) => ExitCode::FAILURE,
            Err(message) => {
                ui::error(&message, None);
                ExitCode::from(2)
            }
        },
    }
}

/// The installs a command line target refers to.
fn select<'a>(installs: &'a [Install], target: &Target) -> Result<Vec<&'a Install>, String> {
    match target {
        Target::All => Ok(installs.iter().collect()),
        Target::Channel(channel) => {
            let found: Vec<&Install> = installs.iter().filter(|i| i.channel == *channel).collect();
            if found.is_empty() {
                Err(format!("no Discord {} install found", channel.slug()))
            } else {
                Ok(found)
            }
        }
        Target::Auto => match installs {
            [only] => Ok(vec![only]),
            _ => {
                let mut names: Vec<&str> = installs.iter().map(|i| i.channel.slug()).collect();
                names.dedup();
                Err(format!(
                    "several Discord installs found; name one ({}) or `all`",
                    names.join(", ")
                ))
            }
        },
    }
}

/// Runs `action` on each target; `false` if any of them failed.
fn run(action: Action, targets: &[&Install]) -> bool {
    let mut all_ok = true;
    for (n, target) in targets.iter().enumerate() {
        if n > 0 {
            outln!();
        }
        ui::status(
            action.progressive(),
            &format!("{} ({})", target.channel, target.resources.display()),
        );
        match perform(action, target) {
            Ok(outcome) => report(&outcome),
            Err(err) => {
                ui::error(&err.to_string(), err.hint());
                all_ok = false;
            }
        }
    }
    all_ok
}

fn perform(action: Action, target: &Install) -> Result<Outcome, patch::Error> {
    match action {
        Action::Install => patch::install(target, &BUNDLE),
        Action::Update => patch::update(target, &BUNDLE),
        Action::Uninstall => patch::uninstall(target, &BUNDLE),
    }
}

fn report(outcome: &Outcome) {
    for (label, message) in outcome.steps(&BUNDLE) {
        ui::status(label, &message);
    }
}

fn menu(installs: &[Install]) {
    outln!("{}", ui::bold(&format!("FerroCord {VERSION}")));
    outln!();
    print_plugins();

    loop {
        outln!();
        print_installs(installs);
        outln!();
        outln!(
            "  1  Install     {}",
            ui::dim("back up app.asar, add the loader and plugins")
        );
        outln!(
            "  2  Update      {}",
            ui::dim("refresh the loader and plugins")
        );
        outln!(
            "  3  Uninstall   {}",
            ui::dim("restore the original app.asar")
        );
        outln!("  q  Quit");

        let Some(choice) = ui::prompt("> ") else {
            return;
        };
        let action = match choice.as_str() {
            "1" => Action::Install,
            "2" => Action::Update,
            "3" => Action::Uninstall,
            "q" | "quit" | "exit" => return,
            _ => {
                outln!("Pick 1, 2, 3 or q.");
                continue;
            }
        };
        if let Some(targets) = choose(installs) {
            outln!();
            run(action, &targets);
        }
    }
}

/// Asks which install(s) to use when there are several; `None` if cancelled or invalid.
fn choose(installs: &[Install]) -> Option<Vec<&Install>> {
    if let [only] = installs {
        return Some(vec![only]);
    }
    let answer = ui::prompt(&format!(
        "Target [1-{}, a for all, Enter to cancel] ",
        installs.len()
    ))?;
    match answer.as_str() {
        "" => None,
        "a" | "all" => Some(installs.iter().collect()),
        number => {
            let picked = number
                .parse::<usize>()
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| installs.get(i));
            if picked.is_none() {
                outln!("`{number}` is not a listed install.");
            }
            picked.map(|install| vec![install])
        }
    }
}

fn print_installs(installs: &[Install]) {
    let paths: Vec<String> = installs
        .iter()
        .map(|i| i.resources.display().to_string())
        .collect();
    let width = paths.iter().map(|p| p.chars().count()).max().unwrap_or(0);

    outln!("{}", ui::bold("Discord installs"));
    for (n, (install, path)) in installs.iter().zip(&paths).enumerate() {
        let state = patch::inspect(&install.resources, &BUNDLE);
        outln!(
            "  {}  {:<11} {path:<width$}  {}",
            n + 1,
            install.channel,
            state_label(state)
        );
    }
}

fn state_label(state: State) -> String {
    match state {
        State::Clean => ui::dim("clean"),
        State::Installed { current: true } => ui::green("installed"),
        State::Installed { current: false } => ui::yellow("installed, outdated (run update)"),
        State::Foreign => ui::red("modified by another tool"),
        State::Missing => ui::red("app.asar missing"),
    }
}

fn print_plugins() {
    outln!("{}", ui::bold("Plugins"));
    if BUNDLE.plugins.is_empty() {
        outln!("  none registered yet");
    }
    for plugin in BUNDLE.plugins.iter() {
        outln!("  {:<24} {}", plugin.name, ui::dim(plugin.file));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(str::to_owned).collect()
    }

    fn install(channel: Channel) -> Install {
        Install {
            channel,
            resources: PathBuf::from("/discord/resources"),
        }
    }

    #[test]
    fn no_arguments_open_the_menu() {
        assert_eq!(parse(&words("")), Ok(Request::Work(Command::Menu)));
    }

    #[test]
    fn commands_take_an_optional_target() {
        assert_eq!(
            parse(&words("install ptb")),
            Ok(Request::Work(Command::Run(
                Action::Install,
                Target::Channel(Channel::Ptb)
            )))
        );
        assert_eq!(
            parse(&words("update")),
            Ok(Request::Work(Command::Run(Action::Update, Target::Auto)))
        );
        assert_eq!(
            parse(&words("uninstall all")),
            Ok(Request::Work(Command::Run(Action::Uninstall, Target::All)))
        );
    }

    #[test]
    fn bad_input_is_rejected() {
        assert!(parse(&words("frobnicate")).is_err());
        assert!(parse(&words("install beta")).is_err());
        assert!(parse(&words("install ptb now")).is_err());
        assert!(parse(&words("status stable")).is_err());
    }

    #[test]
    fn help_and_version_are_recognised() {
        assert_eq!(parse(&words("--help")), Ok(Request::Help));
        assert_eq!(parse(&words("-V")), Ok(Request::Version));
    }

    #[test]
    fn targets_resolve_against_the_installs_found() {
        let one = [install(Channel::Stable)];
        let two = [install(Channel::Stable), install(Channel::Ptb)];

        assert_eq!(select(&one, &Target::Auto).unwrap().len(), 1);
        assert!(select(&two, &Target::Auto).is_err());
        assert_eq!(select(&two, &Target::All).unwrap().len(), 2);
        assert_eq!(
            select(&two, &Target::Channel(Channel::Ptb)).unwrap().len(),
            1
        );
        assert!(select(&one, &Target::Channel(Channel::Canary)).is_err());
    }
}
