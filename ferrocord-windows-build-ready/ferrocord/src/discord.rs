//! Finding Discord installs on disk.

use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_ASAR: &str = "app.asar";
pub const BACKUP_ASAR: &str = "_app.asar";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Ptb,
    Canary,
    Development,
}

impl Channel {
    const ALL: [Channel; 4] = [
        Channel::Stable,
        Channel::Ptb,
        Channel::Canary,
        Channel::Development,
    ];

    /// The name used on the command line.
    pub fn slug(self) -> &'static str {
        match self {
            Channel::Stable => "stable",
            Channel::Ptb => "ptb",
            Channel::Canary => "canary",
            Channel::Development => "dev",
        }
    }

    pub fn from_slug(text: &str) -> Option<Channel> {
        Channel::ALL
            .into_iter()
            .find(|channel| text.eq_ignore_ascii_case(channel.slug()))
    }

    /// The app name Electron derives the profile folder from (`%APPDATA%\discordptb`, ...).
    pub fn package_name(self) -> &'static str {
        match self {
            Channel::Stable => "discord",
            Channel::Ptb => "discordptb",
            Channel::Canary => "discordcanary",
            Channel::Development => "discorddevelopment",
        }
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(match self {
            Channel::Stable => "Stable",
            Channel::Ptb => "PTB",
            Channel::Canary => "Canary",
            Channel::Development => "Development",
        })
    }
}

#[derive(Debug, Clone)]
pub struct Install {
    pub channel: Channel,
    /// The directory that holds `app.asar`.
    pub resources: PathBuf,
}

/// Every Discord install (Stable, PTB, Canary, Development) that has an asar.
pub fn detect() -> Vec<Install> {
    let mut installs = Vec::new();
    let mut seen: Vec<PathBuf> = Vec::new();

    for (channel, resources) in resource_dirs() {
        if !has_asar(&resources) {
            continue;
        }
        // Collapse symlinked duplicates such as /usr/lib64 -> /usr/lib.
        let canonical = fs::canonicalize(&resources).unwrap_or_else(|_| resources.clone());
        if seen.contains(&canonical) {
            continue;
        }
        seen.push(canonical);
        installs.push(Install { channel, resources });
    }
    installs
}

/// The install a folder picked by hand refers to. Accepts the `resources` folder itself, an
/// `app-<version>` folder, a Discord folder that holds `app-*` folders, or a macOS `.app`.
pub fn resolve(picked: &Path) -> Option<Install> {
    let resources = [
        picked.join("resources"),
        picked.join("Contents/Resources"),
        picked.to_path_buf(),
    ]
    .into_iter()
    .find(|dir| has_asar(dir))
    .or_else(|| latest_app_resources(picked))?;

    let channel = guess_channel(&resources);
    Some(Install { channel, resources })
}

/// Which release channel a path belongs to, going by its folder names.
fn guess_channel(path: &Path) -> Channel {
    let text = path.to_string_lossy().to_lowercase();
    if text.contains("canary") {
        Channel::Canary
    } else if text.contains("ptb") {
        Channel::Ptb
    } else if text.contains("development") {
        Channel::Development
    } else {
        Channel::Stable
    }
}

fn has_asar(resources: &Path) -> bool {
    resources.join(APP_ASAR).is_file() || resources.join(BACKUP_ASAR).is_file()
}

/// `app-1.0.9163` -> `[1, 0, 9163]`, so versions compare numerically.
fn parse_app_version(dir_name: &str) -> Option<Vec<u32>> {
    dir_name
        .strip_prefix("app-")?
        .split('.')
        .map(|part| part.parse::<u32>().ok())
        .collect()
}

#[cfg(windows)]
fn resource_dirs() -> Vec<(Channel, PathBuf)> {
    let Some(base) = env::var_os("LOCALAPPDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    [
        (Channel::Stable, "Discord"),
        (Channel::Ptb, "DiscordPTB"),
        (Channel::Canary, "DiscordCanary"),
        (Channel::Development, "DiscordDevelopment"),
    ]
    .into_iter()
    .filter_map(|(channel, name)| {
        latest_app_resources(&base.join(name)).map(|resources| (channel, resources))
    })
    .collect()
}

/// `<root>\app-<version>\resources` for the highest version that has an asar.
fn latest_app_resources(root: &Path) -> Option<PathBuf> {
    fs::read_dir(root)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let version = parse_app_version(&entry.file_name().to_string_lossy())?;
            let resources = entry.path().join("resources");
            has_asar(&resources).then_some((version, resources))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, resources)| resources)
}

#[cfg(target_os = "macos")]
fn resource_dirs() -> Vec<(Channel, PathBuf)> {
    let mut roots = vec![PathBuf::from("/Applications")];
    if let Some(home) = env::var_os("HOME") {
        roots.push(PathBuf::from(home).join("Applications"));
    }

    let mut dirs = Vec::new();
    for (channel, app) in [
        (Channel::Stable, "Discord.app"),
        (Channel::Ptb, "Discord PTB.app"),
        (Channel::Canary, "Discord Canary.app"),
        (Channel::Development, "Discord Development.app"),
    ] {
        for root in &roots {
            dirs.push((channel, root.join(app).join("Contents/Resources")));
        }
    }
    dirs
}

#[cfg(all(unix, not(target_os = "macos")))]
fn resource_dirs() -> Vec<(Channel, PathBuf)> {
    const FLATPAK: &str = "app/com.discordapp.Discord/current/active/files";

    let mut roots: Vec<PathBuf> = ["/usr/share", "/usr/lib", "/usr/lib64", "/opt"]
        .into_iter()
        .map(PathBuf::from)
        .collect();
    roots.push(Path::new("/var/lib/flatpak").join(FLATPAK));
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".local/share/flatpak").join(FLATPAK));
        roots.push(home.join(".local/share"));
        roots.push(home);
    }

    let names: [(Channel, &[&str]); 4] = [
        (Channel::Stable, &["discord", "Discord"]),
        (Channel::Ptb, &["discord-ptb", "DiscordPTB"]),
        (Channel::Canary, &["discord-canary", "DiscordCanary"]),
        (
            Channel::Development,
            &["discord-development", "DiscordDevelopment"],
        ),
    ];

    let mut dirs = Vec::new();
    for (channel, folders) in names {
        for folder in folders {
            for root in &roots {
                dirs.push((channel, root.join(folder).join("resources")));
            }
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::Scratch;

    #[test]
    fn app_versions_compare_numerically() {
        assert_eq!(parse_app_version("app-1.0.9163"), Some(vec![1, 0, 9163]));
        assert!(parse_app_version("app-1.0.10") > parse_app_version("app-1.0.9"));
        assert_eq!(parse_app_version("Update.exe"), None);
        assert_eq!(parse_app_version("app-1.x"), None);
    }

    fn discord_at(root: &Path, relative: &str) -> PathBuf {
        let resources = root.join(relative);
        fs::create_dir_all(&resources).unwrap();
        fs::write(resources.join(APP_ASAR), "asar").unwrap();
        resources
    }

    #[test]
    fn a_picked_folder_resolves_to_its_resources() {
        let scratch = Scratch::new();
        let root = scratch.path();
        let resources = discord_at(root, "Discord/app-1.0.9163/resources");

        // The resources folder, the versioned folder and the Discord folder all work.
        for picked in [
            resources.clone(),
            resources.parent().unwrap().to_path_buf(),
            root.join("Discord"),
        ] {
            let install = resolve(&picked).expect("should resolve");
            assert_eq!(install.resources, resources);
        }
        assert!(resolve(root).is_none());
        assert!(resolve(&root.join("nowhere")).is_none());
    }

    #[test]
    fn the_newest_version_wins_when_picking_a_discord_folder() {
        let scratch = Scratch::new();
        discord_at(scratch.path(), "DiscordCanary/app-1.0.9/resources");
        let newest = discord_at(scratch.path(), "DiscordCanary/app-1.0.10/resources");

        let install = resolve(&scratch.path().join("DiscordCanary")).unwrap();

        assert_eq!(install.resources, newest);
        assert_eq!(install.channel, Channel::Canary);
    }

    #[test]
    fn a_macos_app_bundle_resolves() {
        let scratch = Scratch::new();
        let resources = discord_at(scratch.path(), "Discord PTB.app/Contents/Resources");

        let install = resolve(&scratch.path().join("Discord PTB.app")).unwrap();

        assert_eq!(install.resources, resources);
        assert_eq!(install.channel, Channel::Ptb);
    }

    #[test]
    fn channels_parse_from_their_slugs() {
        assert_eq!(Channel::from_slug("PTB"), Some(Channel::Ptb));
        assert_eq!(Channel::from_slug("dev"), Some(Channel::Development));
        assert_eq!(Channel::from_slug("beta"), None);
    }
}
