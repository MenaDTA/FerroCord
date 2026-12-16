//! What FerroCord ships: the runtime scripts plus every registered plugin, all embedded in the
//! binary at build time.

use std::borrow::Cow;

/// A renderer script every plugin relies on.
pub struct Script {
    pub file: &'static str,
    pub source: &'static str,
}

#[derive(Clone, Copy)]
pub struct Plugin {
    pub name: &'static str,
    /// File name inside `plugins/`, and inside the installed loader.
    pub file: &'static str,
    pub source: &'static str,
}

pub struct Bundle {
    /// The main-process runtime (`runtime/main.js`).
    pub main: &'static str,
    /// Renderer scripts that load before the plugins, in this order.
    pub runtime: &'static [Script],
    pub plugins: Cow<'static, [Plugin]>,
}

/// Everything FerroCord injects. A new tweak is one file in `plugins/` plus one entry in
/// `plugins` below, for example:
///
/// `Plugin { name: "Message Translate", file: "translate.js", source: include_str!("../plugins/translate.js") }`
pub static BUNDLE: Bundle = Bundle {
    main: include_str!("../runtime/main.js"),
    runtime: &[
        Script {
            file: "core.js",
            source: include_str!("../runtime/core.js"),
        },
        Script {
            file: "webpack.js",
            source: include_str!("../runtime/webpack.js"),
        },
        Script {
            file: "serverlist.js",
            source: include_str!("../runtime/serverlist.js"),
        },
    ],
    plugins: Cow::Borrowed(&[Plugin {
        name: "Read All Notifications",
        file: "readAll.js",
        source: include_str!("../plugins/readAll.js"),
    }]),
};

impl Bundle {
    /// The same bundle with only the plugins `keep` accepts.
    pub fn with_plugins(&self, keep: impl Fn(&Plugin) -> bool) -> Bundle {
        Bundle {
            main: self.main,
            runtime: self.runtime,
            plugins: Cow::Owned(self.plugins.iter().filter(|p| keep(p)).copied().collect()),
        }
    }

    /// A fingerprint of everything that gets installed. It changes whenever any script does,
    /// which is how an installed loader is recognised as outdated.
    pub fn id(&self) -> String {
        // FNV-1a, 64 bit.
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut feed = |text: &str| {
            for byte in text.bytes().chain([0xff]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };

        feed(self.main);
        for script in self.runtime {
            feed(script.file);
            feed(script.source);
        }
        for plugin in self.plugins.iter() {
            feed(plugin.name);
            feed(plugin.file);
            feed(plugin.source);
        }
        format!("{hash:016x}")
    }

    /// The contents of `manifest.json`, which the main-process runtime reads.
    pub fn manifest(&self) -> String {
        let runtime: Vec<String> = self.runtime.iter().map(|s| json_str(s.file)).collect();
        let plugins: Vec<String> = self
            .plugins
            .iter()
            .map(|p| {
                format!(
                    r#"{{"name":{},"file":{}}}"#,
                    json_str(p.name),
                    json_str(p.file)
                )
            })
            .collect();

        format!(
            r#"{{"version":{},"build":{},"runtime":[{}],"plugins":[{}]}}"#,
            json_str(env!("CARGO_PKG_VERSION")),
            json_str(&self.id()),
            runtime.join(","),
            plugins.join(",")
        )
    }
}

fn json_str(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    static ONE: Bundle = Bundle {
        main: "main",
        runtime: &[],
        plugins: Cow::Borrowed(&[Plugin {
            name: "A",
            file: "a.js",
            source: "1",
        }]),
    };

    static CHANGED: Bundle = Bundle {
        main: "main",
        runtime: &[],
        plugins: Cow::Borrowed(&[Plugin {
            name: "A",
            file: "a.js",
            source: "2",
        }]),
    };

    #[test]
    fn id_is_stable_and_follows_the_content() {
        assert_eq!(ONE.id(), ONE.id());
        assert_ne!(ONE.id(), CHANGED.id());
        assert_eq!(ONE.id().len(), 16);
    }

    #[test]
    fn registered_scripts_have_plain_unique_file_names() {
        let runtime: Vec<&str> = BUNDLE.runtime.iter().map(|s| s.file).collect();
        let plugins: Vec<&str> = BUNDLE.plugins.iter().map(|p| p.file).collect();
        let names: Vec<&str> = BUNDLE.plugins.iter().map(|p| p.name).collect();

        for files in [&runtime, &plugins] {
            for file in files {
                assert!(
                    file.ends_with(".js") && !file.contains(['/', '\\']),
                    "{file}"
                );
            }
            let mut sorted = files.clone();
            sorted.sort_unstable();
            sorted.dedup();
            assert_eq!(
                sorted.len(),
                files.len(),
                "duplicate file name in {files:?}"
            );
        }
        let mut unique = names.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(
            unique.len(),
            names.len(),
            "duplicate plugin name in {names:?}"
        );
    }

    #[test]
    fn a_bundle_can_be_narrowed_to_some_plugins() {
        let none = BUNDLE.with_plugins(|_| false);
        let all = BUNDLE.with_plugins(|_| true);

        assert!(none.plugins.is_empty());
        assert_eq!(all.plugins.len(), BUNDLE.plugins.len());
        assert_ne!(none.id(), all.id());
    }

    #[test]
    fn manifest_escapes_plugin_names() {
        static QUOTED: Bundle = Bundle {
            main: "",
            runtime: &[Script {
                file: "core.js",
                source: "",
            }],
            plugins: Cow::Borrowed(&[Plugin {
                name: "Say \"hi\" \\ now",
                file: "q.js",
                source: "",
            }]),
        };

        let manifest = QUOTED.manifest();
        assert!(manifest.contains(r#""runtime":["core.js"]"#));
        assert!(manifest.contains(r#"{"name":"Say \"hi\" \\ now","file":"q.js"}"#));
    }
}
