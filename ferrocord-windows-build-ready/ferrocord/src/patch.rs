//! Installing, updating and removing the FerroCord loader inside a Discord install.
//!
//! An installed Discord has, inside `resources/`:
//!
//! * `_app.asar`: the untouched original `app.asar`, which is the backup
//! * `app/`: Electron prefers this over `app.asar`; it holds the loader and the plugins
//!
//! Uninstalling renames the backup back and deletes `app/`.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::bundle::Bundle;
use crate::discord::{Install, APP_ASAR, BACKUP_ASAR};

const LOADER_DIR: &str = "app";
const SHIM_FILE: &str = "index.js";
/// First line of the loader's `index.js`; the build id follows it.
const MARKER: &str = "// ferrocord loader build=";

/// The rest of the loader's `index.js`: start FerroCord, then boot the original app.
const SHIM: &str = r#"const path = require("path");
const { app } = require("electron");

try {
  require("./ferrocord/main.js");
} catch (err) {
  console.error("[ferrocord] failed to start:", err);
}

// Hand over to the original app as if it had been started directly.
const asar = path.join(__dirname, "..", "_app.asar");
const pkg = require(path.join(asar, "package.json"));
require.main.filename = path.join(asar, pkg.main);
app.setAppPath(asar);
require(require.main.filename);
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// Original Discord, nothing changed.
    Clean,
    /// The FerroCord loader is in place; `current` says whether it matches this build.
    Installed { current: bool },
    /// Changed by another tool; FerroCord leaves it alone.
    Foreign,
    /// There is no `app.asar` to work with.
    Missing,
}

#[derive(Debug)]
pub enum Outcome {
    Installed(Summary),
    Updated(Summary),
    Restored,
    /// `install` on an install that already has the loader.
    AlreadyInstalled,
    /// `uninstall` on an untouched install.
    NotInstalled,
}

impl Outcome {
    /// What happened, as `(label, message)` pairs. The window and the command line tool both
    /// show these.
    pub fn steps(&self, bundle: &Bundle) -> Vec<(&'static str, String)> {
        let finished = ("Finished", "restart Discord to apply".to_owned());
        let loader = |summary: &Summary| {
            vec![
                (
                    "Loader",
                    format!("app/ ({})", plural(summary.files, "file")),
                ),
                ("Plugins", plugin_summary(bundle)),
                finished.clone(),
            ]
        };

        match self {
            Outcome::Installed(summary) => {
                let mut steps = vec![("Backup", "app.asar -> _app.asar".to_owned())];
                steps.extend(loader(summary));
                steps
            }
            Outcome::Updated(summary) => loader(summary),
            Outcome::Restored => vec![("Restored", "app.asar from _app.asar".to_owned()), finished],
            Outcome::AlreadyInstalled => {
                vec![(
                    "Skipped",
                    "already installed; use update to refresh".to_owned(),
                )]
            }
            Outcome::NotInstalled => vec![("Skipped", "nothing to restore".to_owned())],
        }
    }
}

fn plural(count: usize, noun: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{s}")
}

fn plugin_summary(bundle: &Bundle) -> String {
    if bundle.plugins.is_empty() {
        return "none".to_owned();
    }
    let names: Vec<&str> = bundle.plugins.iter().map(|p| p.name).collect();
    format!("{} ({})", names.len(), names.join(", "))
}

#[derive(Debug)]
pub struct Summary {
    pub files: usize,
}

#[derive(Debug)]
pub enum Error {
    Foreign(PathBuf),
    Missing(PathBuf),
    Io { step: String, source: io::Error },
}

impl Error {
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Error::Foreign(_) => {
                Some("remove the other mod first, or restore Discord's original files")
            }
            Error::Missing(_) => Some("reinstall Discord"),
            Error::Io { source, .. } if is_locked(source) => Some(
                "close Discord completely (check the tray icon) and try again; \
                 system-wide installs need sudo or administrator rights",
            ),
            Error::Io { .. } => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Foreign(dir) => {
                write!(
                    f,
                    "{} was changed by another tool; leaving it alone",
                    dir.display()
                )
            }
            Error::Missing(dir) => write!(f, "no app.asar in {}", dir.display()),
            Error::Io { step, source } => write!(f, "{step}: {source}"),
        }
    }
}

impl std::error::Error for Error {}

/// Permission problems, and on Windows a file another process (Discord) still has open.
fn is_locked(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::PermissionDenied
        || (cfg!(windows) && matches!(err.raw_os_error(), Some(32 | 33)))
}

fn io_step<T>(step: impl Into<String>, result: io::Result<T>) -> Result<T, Error> {
    result.map_err(|source| Error::Io {
        step: step.into(),
        source,
    })
}

enum Loader {
    Absent,
    Ours(String),
    Other,
}

impl Loader {
    fn read(dir: &Path) -> Loader {
        if !dir.exists() {
            return Loader::Absent;
        }
        let first_line = fs::read_to_string(dir.join(SHIM_FILE))
            .ok()
            .and_then(|js| js.lines().next().map(str::to_owned));
        match first_line
            .as_deref()
            .and_then(|line| line.strip_prefix(MARKER))
        {
            Some(build) => Loader::Ours(build.trim().to_owned()),
            None => Loader::Other,
        }
    }
}

pub fn inspect(resources: &Path, bundle: &Bundle) -> State {
    let has_app = resources.join(APP_ASAR).is_file();
    let has_backup = resources.join(BACKUP_ASAR).is_file();

    match (
        has_app,
        has_backup,
        Loader::read(&resources.join(LOADER_DIR)),
    ) {
        (true, false, Loader::Absent) => State::Clean,
        // The loader folder is gone but the backup is not: `update` puts it back.
        (false, true, Loader::Absent) => State::Installed { current: false },
        (false, true, Loader::Ours(build)) => State::Installed {
            current: build == bundle.id(),
        },
        (false, false, _) => State::Missing,
        _ => State::Foreign,
    }
}

/// The state of an install FerroCord may work on: never `Foreign` or `Missing`.
fn check(target: &Install, bundle: &Bundle) -> Result<State, Error> {
    match inspect(&target.resources, bundle) {
        State::Foreign => Err(Error::Foreign(target.resources.clone())),
        State::Missing => Err(Error::Missing(target.resources.clone())),
        state => Ok(state),
    }
}

pub fn install(target: &Install, bundle: &Bundle) -> Result<Outcome, Error> {
    match check(target, bundle)? {
        State::Clean => back_up_and_write(target, bundle).map(Outcome::Installed),
        _ => Ok(Outcome::AlreadyInstalled),
    }
}

/// Refreshes the loader. On an untouched Discord (say, after Discord updated itself and dropped
/// the loader) it installs instead.
pub fn update(target: &Install, bundle: &Bundle) -> Result<Outcome, Error> {
    match check(target, bundle)? {
        State::Clean => back_up_and_write(target, bundle).map(Outcome::Installed),
        _ => write_loader(target, bundle).map(Outcome::Updated),
    }
}

pub fn uninstall(target: &Install, bundle: &Bundle) -> Result<Outcome, Error> {
    match check(target, bundle)? {
        State::Clean => Ok(Outcome::NotInstalled),
        _ => restore(target),
    }
}

fn back_up_and_write(target: &Install, bundle: &Bundle) -> Result<Summary, Error> {
    let resources = &target.resources;
    let (app_asar, backup) = (resources.join(APP_ASAR), resources.join(BACKUP_ASAR));

    io_step("backing up app.asar", fs::rename(&app_asar, &backup))?;
    write_loader(target, bundle).inspect_err(|_| {
        // Put everything back so Discord keeps working.
        let _ = fs::remove_dir_all(resources.join(LOADER_DIR));
        let _ = fs::rename(&backup, &app_asar);
    })
}

fn write_loader(target: &Install, bundle: &Bundle) -> Result<Summary, Error> {
    let app = target.resources.join(LOADER_DIR);
    let home = app.join("ferrocord");

    let mut files = 0;
    let mut put = |path: PathBuf, contents: &str| -> Result<(), Error> {
        io_step(
            format!("writing {}", path.display()),
            fs::write(&path, contents),
        )?;
        files += 1;
        Ok(())
    };

    // Start from empty folders so plugins that left the bundle don't linger.
    let _ = fs::remove_dir_all(&home);
    for sub in ["runtime", "plugins"] {
        let dir = home.join(sub);
        io_step(
            format!("creating {}", dir.display()),
            fs::create_dir_all(&dir),
        )?;
    }

    put(home.join("main.js"), bundle.main)?;
    for script in bundle.runtime {
        put(home.join("runtime").join(script.file), script.source)?;
    }
    for plugin in bundle.plugins.iter() {
        put(home.join("plugins").join(plugin.file), plugin.source)?;
    }
    put(home.join("manifest.json"), &bundle.manifest())?;
    put(
        app.join("package.json"),
        &format!(
            r#"{{"name":"{}","main":"index.js"}}"#,
            target.channel.package_name()
        ),
    )?;
    // Written last: its first line is what marks the loader as ours.
    put(
        app.join(SHIM_FILE),
        &format!("{MARKER}{}\n{SHIM}", bundle.id()),
    )?;

    Ok(Summary { files })
}

fn restore(target: &Install) -> Result<Outcome, Error> {
    let resources = &target.resources;
    let (app_asar, backup) = (resources.join(APP_ASAR), resources.join(BACKUP_ASAR));
    let loader = resources.join(LOADER_DIR);

    // Rename first: if Discord still holds the asar open, nothing has changed yet.
    io_step("restoring app.asar", fs::rename(&backup, &app_asar))?;
    match fs::remove_dir_all(&loader) {
        Ok(()) => Ok(Outcome::Restored),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(Outcome::Restored),
        Err(source) => {
            let _ = fs::rename(&app_asar, &backup);
            Err(Error::Io {
                step: format!("removing {}", loader.display()),
                source,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bundle::{Plugin, Script};
    use crate::discord::Channel;
    use crate::testutil::Scratch;
    use std::borrow::Cow;

    static BUNDLE: Bundle = Bundle {
        main: "// main",
        runtime: &[Script {
            file: "core.js",
            source: "// core",
        }],
        plugins: Cow::Borrowed(&[Plugin {
            name: "Demo",
            file: "demo.js",
            source: "// demo",
        }]),
    };

    fn read(path: PathBuf) -> String {
        fs::read_to_string(path).unwrap()
    }

    #[test]
    fn install_keeps_the_original_as_backup_and_writes_the_loader() {
        let scratch = Scratch::new();
        let target = scratch.discord();
        let res = &target.resources;

        let outcome = install(&target, &BUNDLE).unwrap();

        assert!(matches!(outcome, Outcome::Installed(Summary { files: 6 })));
        assert_eq!(read(res.join(BACKUP_ASAR)), "original");
        assert!(!res.join(APP_ASAR).exists());
        assert!(read(res.join("app/index.js")).starts_with(MARKER));
        assert!(read(res.join("app/package.json")).contains("discordptb"));
        assert_eq!(read(res.join("app/ferrocord/plugins/demo.js")), "// demo");
        assert_eq!(inspect(res, &BUNDLE), State::Installed { current: true });
    }

    #[test]
    fn outcomes_describe_themselves_in_steps() {
        let scratch = Scratch::new();
        let target = scratch.discord();

        let installed = install(&target, &BUNDLE).unwrap().steps(&BUNDLE);
        let labels: Vec<&str> = installed.iter().map(|(label, _)| *label).collect();
        assert_eq!(labels, ["Backup", "Loader", "Plugins", "Finished"]);
        assert_eq!(installed[1].1, "app/ (6 files)");
        assert_eq!(installed[2].1, "1 (Demo)");

        let restored = uninstall(&target, &BUNDLE).unwrap().steps(&BUNDLE);
        assert_eq!(restored[0].0, "Restored");
    }

    #[test]
    fn installing_twice_changes_nothing() {
        let scratch = Scratch::new();
        let target = scratch.discord();

        install(&target, &BUNDLE).unwrap();
        let again = install(&target, &BUNDLE).unwrap();

        assert!(matches!(again, Outcome::AlreadyInstalled));
    }

    #[test]
    fn update_rewrites_the_loader_and_drops_stale_plugins() {
        let scratch = Scratch::new();
        let target = scratch.discord();
        let plugins = target.resources.join("app/ferrocord/plugins");

        install(&target, &BUNDLE).unwrap();
        fs::write(plugins.join("old.js"), "// old").unwrap();
        let outcome = update(&target, &BUNDLE).unwrap();

        assert!(matches!(outcome, Outcome::Updated(_)));
        assert!(!plugins.join("old.js").exists());
        assert!(plugins.join("demo.js").exists());
    }

    #[test]
    fn update_on_an_untouched_discord_installs() {
        let scratch = Scratch::new();
        let target = scratch.discord();

        let outcome = update(&target, &BUNDLE).unwrap();

        assert!(matches!(outcome, Outcome::Installed(_)));
        assert!(target.resources.join(BACKUP_ASAR).exists());
    }

    #[test]
    fn a_loader_from_another_build_is_reported_as_outdated() {
        let scratch = Scratch::new();
        let target = scratch.discord();
        let shim = target.resources.join("app/index.js");

        install(&target, &BUNDLE).unwrap();
        let stale = read(shim.clone()).replacen(&BUNDLE.id(), "0000", 1);
        fs::write(&shim, stale).unwrap();

        assert_eq!(
            inspect(&target.resources, &BUNDLE),
            State::Installed { current: false }
        );
    }

    #[test]
    fn uninstall_restores_the_original() {
        let scratch = Scratch::new();
        let target = scratch.discord();
        let res = &target.resources;

        install(&target, &BUNDLE).unwrap();
        let outcome = uninstall(&target, &BUNDLE).unwrap();

        assert!(matches!(outcome, Outcome::Restored));
        assert_eq!(read(res.join(APP_ASAR)), "original");
        assert!(!res.join(BACKUP_ASAR).exists());
        assert!(!res.join(LOADER_DIR).exists());
        assert_eq!(inspect(res, &BUNDLE), State::Clean);
    }

    #[test]
    fn uninstall_on_an_untouched_install_does_nothing() {
        let scratch = Scratch::new();
        let target = scratch.discord();

        let outcome = uninstall(&target, &BUNDLE).unwrap();

        assert!(matches!(outcome, Outcome::NotInstalled));
        assert_eq!(read(target.resources.join(APP_ASAR)), "original");
    }

    #[test]
    fn installs_changed_by_other_tools_are_left_alone() {
        // Another mod's loader folder next to the original asar.
        let scratch = Scratch::new();
        let target = scratch.discord();
        let res = &target.resources;
        fs::create_dir_all(res.join("app")).unwrap();
        fs::write(res.join("app/index.js"), "// some other mod").unwrap();

        assert!(matches!(install(&target, &BUNDLE), Err(Error::Foreign(_))));
        assert!(matches!(
            uninstall(&target, &BUNDLE),
            Err(Error::Foreign(_))
        ));
        assert_eq!(read(res.join(APP_ASAR)), "original");

        // An injector that replaced app.asar and kept the original beside it.
        let scratch = Scratch::new();
        let target = scratch.discord();
        fs::write(target.resources.join(BACKUP_ASAR), "theirs").unwrap();

        assert!(matches!(update(&target, &BUNDLE), Err(Error::Foreign(_))));
    }

    #[test]
    fn a_failed_install_is_rolled_back() {
        static BROKEN: Bundle = Bundle {
            main: "",
            runtime: &[],
            plugins: Cow::Borrowed(&[Plugin {
                name: "Broken",
                file: "nested/broken.js",
                source: "",
            }]),
        };
        let scratch = Scratch::new();
        let target = scratch.discord();
        let res = &target.resources;

        let err = install(&target, &BROKEN).unwrap_err();

        assert!(matches!(err, Error::Io { .. }));
        assert_eq!(read(res.join(APP_ASAR)), "original");
        assert!(!res.join(BACKUP_ASAR).exists());
        assert!(!res.join(LOADER_DIR).exists());
    }

    #[test]
    fn a_missing_asar_is_reported() {
        let scratch = Scratch::new();
        let resources = scratch.path().join("resources");
        fs::create_dir_all(&resources).unwrap();
        let target = Install {
            channel: Channel::Stable,
            resources,
        };

        assert!(matches!(install(&target, &BUNDLE), Err(Error::Missing(_))));
    }
}
