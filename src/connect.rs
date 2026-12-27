//! "Connect coding agents". The agents' own hook files are the only record of the choice.
use super::*;
use serde_json::{Map, Value, json};
use std::path::Path;

pub struct Agent {
    pub name: &'static str,
    provider: &'static str,
    /// Overrides the folder in the user's profile when set.
    variable: &'static str,
    folder: &'static str,
    file: &'static str,
    events: &'static [&'static str],
    next_step: &'static str,
}

pub const AGENTS: [Agent; 2] = [
    Agent {
        name: "Claude Code",
        provider: "claude",
        variable: "CLAUDE_CONFIG_DIR",
        folder: ".claude",
        file: "settings.json",
        events: &[
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PermissionRequest",
            "SubagentStart",
            "SubagentStop",
            "Stop",
            "Interrupt",
            "PostToolUseFailure",
            "StopFailure",
        ],
        next_step: "If a session that is already open does not react, start a new one.",
    },
    Agent {
        name: "Codex",
        provider: "codex",
        variable: "CODEX_HOME",
        folder: ".codex",
        file: "hooks.json",
        events: &[
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "PermissionRequest",
            "SubagentStart",
            "SubagentStop",
            "Stop",
            "Interrupt",
        ],
        next_step: "One more step: Codex skips new hooks until you trust them. \
            Open Settings > Hooks in Codex, or type /hooks in its command line, \
            then review and trust Kimmix.",
    },
];

fn slashes(path: &str) -> String {
    path.replace('\\', "/")
}

/// The program and arguments of a hook as one line without quotes.
fn command_line(handler: &Value) -> String {
    let args = handler["args"].as_array().into_iter().flatten();
    [&handler["command"]]
        .into_iter()
        .chain(args)
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join(" ")
        .replace('"', "")
}

/// Recognizes hooks from any copy of Kimmix, including the older `--signal` form.
fn is_ours(handler: &Value, exe: &str) -> bool {
    let line = slashes(&command_line(handler));
    let program = if let Some((program, _)) = line.split_once(" --agent-hook ") {
        program
    } else if let Some((program, rest)) = line.split_once(" --signal ")
        && rest.split(' ').any(|arg| arg == "--hook")
    {
        program
    } else {
        return false;
    };
    let file = program.rsplit('/').next().unwrap_or(program);
    program.eq_ignore_ascii_case(exe) || file.to_ascii_lowercase().contains("kimmix")
}

/// Hooks in a group with a matcher only run for some tools.
fn unrestricted(group: &Value) -> bool {
    matches!(group["matcher"].as_str(), None | Some("" | "*"))
}

impl Agent {
    fn directory(&self) -> Option<PathBuf> {
        std::env::var_os(self.variable)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(self.folder)))
            .filter(|path| path.is_dir())
    }

    fn handler(&self, exe: &str) -> Result<Value, String> {
        if self.provider == "claude" {
            // Claude Code starts the program directly, so the path needs no quoting.
            return Ok(json!({
                "type": "command",
                "command": exe,
                "args": ["--agent-hook", self.provider],
                "timeout": 2,
            }));
        }
        // Codex uses a shell. Quoting single parts of the path works in both
        // PowerShell and cmd, but these characters keep a meaning inside quotes.
        if exe.contains(['$', '`', '%']) {
            return Err(
                "Codex cannot start Kimmix from a folder with $, % or ` in its name. \
                Move Kimmix to another folder and try again."
                    .into(),
            );
        }
        let plain = |c: char| c.is_ascii_alphanumeric() || "._-:".contains(c);
        let path: Vec<_> = exe
            .split('/')
            .map(|part| {
                if part.chars().all(plain) {
                    part.into()
                } else {
                    format!("\"{part}\"")
                }
            })
            .collect();
        Ok(json!({
            "type": "command",
            "command": format!("{} --agent-hook {}", path.join("/"), self.provider),
            "timeout": 2,
        }))
    }

    /// Whether every event reaches this copy of Kimmix.
    fn connected(&self, config: &Value, exe: &str) -> bool {
        let Ok(handler) = self.handler(exe) else {
            return false;
        };
        let line = command_line(&handler);
        self.events.iter().all(|event| {
            config["hooks"][event]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|group| unrestricted(group))
                .filter_map(|group| group["hooks"].as_array())
                .flatten()
                .any(|found| command_line(found).eq_ignore_ascii_case(&line))
        })
    }

    /// Adds or removes Kimmix and leaves every other setting and hook as it is.
    fn apply(&self, config: &mut Value, exe: &str, on: bool) -> Result<(), String> {
        let unexpected = || format!("{} has an unexpected layout.", self.file);
        let handler = self.handler(exe);
        let root = config.as_object_mut().ok_or_else(unexpected)?;
        if on {
            root.entry("hooks").or_insert_with(|| Map::new().into());
        }
        let Some(hooks) = root.get_mut("hooks") else {
            return Ok(());
        };
        let hooks = hooks.as_object_mut().ok_or_else(unexpected)?;
        if on {
            for event in self.events {
                hooks.entry(*event).or_insert_with(|| json!([]));
            }
        }
        let mut emptied = vec![];
        for (event, groups) in hooks.iter_mut() {
            let mut wanted = on && self.events.contains(&event.as_str());
            let Some(groups) = groups.as_array_mut() else {
                if wanted {
                    return Err(unexpected());
                }
                continue;
            };
            let before = groups.len();
            // Codex ties trust to a hook's text and position, so keep or replace
            // an existing entry in place before adding a new one.
            groups.retain_mut(|group| {
                let usable = unrestricted(group);
                let Some(handlers) = group.get_mut("hooks").and_then(Value::as_array_mut) else {
                    return true;
                };
                let count = handlers.len();
                handlers.retain_mut(|found| {
                    if !is_ours(found, exe) {
                        return true;
                    }
                    if !wanted || !usable {
                        return false;
                    }
                    if let Ok(handler) = &handler {
                        wanted = false;
                        if !command_line(found).eq_ignore_ascii_case(&command_line(handler)) {
                            *found = handler.clone();
                        }
                    }
                    true
                });
                handlers.len() == count || !handlers.is_empty()
            });
            if wanted {
                groups.push(json!({ "hooks": [handler.clone()?] }));
            }
            if groups.is_empty() && before > 0 {
                emptied.push(event.clone());
            }
        }
        for event in &emptied {
            hooks.shift_remove(event);
        }
        if hooks.is_empty() && !emptied.is_empty() {
            root.shift_remove("hooks");
        }
        Ok(())
    }

    /// Returns None when the agent is not set up on this PC.
    pub fn state(&self) -> Option<bool> {
        let directory = self.directory()?;
        let config = read(&directory.join(self.file)).map(|(_, config)| config);
        Some(config.is_ok_and(|config| exe().is_some_and(|exe| self.connected(&config, &exe))))
    }

    /// Connects or disconnects, and returns what to tell the user after connecting.
    pub fn set(&self, on: bool) -> Result<String, String> {
        let directory = self
            .directory()
            .ok_or_else(|| format!("{} was not found on this PC.", self.name))?;
        let exe = exe().ok_or("Windows did not report where Kimmix is stored.")?;
        let config = self.save(&directory.join(self.file), &exe, on)?;
        let mut note = format!("Kimmix now follows {}.\n\n{}", self.name, self.next_step);
        if config["disableAllHooks"] == true {
            note += "\n\nHooks are turned off in your Claude Code settings. \
                Remove \"disableAllHooks\" there to let Kimmix react.";
        }
        Ok(note)
    }

    fn save(&self, path: &Path, exe: &str, on: bool) -> Result<Value, String> {
        // Write through a linked settings file instead of replacing the link.
        let path = &fs::canonicalize(path).unwrap_or_else(|_| path.into());
        let (original, mut config) = read(path)?;
        let before = config.clone();
        self.apply(&mut config, exe, on)?;
        if config == before {
            return Ok(config);
        }
        let mut text = serde_json::to_string_pretty(&config).map_err(|e| e.to_string())?;
        if original.is_empty() || original.ends_with(b"\n") {
            text.push('\n');
        }
        if original.windows(2).any(|pair| pair == b"\r\n") {
            text = text.replace('\n', "\r\n");
        }
        let mut bytes = text.into_bytes();
        if original.starts_with(BOM) {
            bytes.splice(0..0, BOM.iter().copied());
        }
        let staged = path.with_extension("kimmix.tmp");
        let write = || {
            if !original.is_empty() {
                fs::write(path.with_extension("before-kimmix.json"), &original)?;
            }
            fs::write(&staged, &bytes)?;
            // The agent may have saved its own change in the meantime.
            if fs::read(path).unwrap_or_default() != original {
                return Err(std::io::Error::other("The file changed. Try again."));
            }
            fs::rename(&staged, path)
        };
        write().map_err(|error| {
            let _ = fs::remove_file(&staged);
            format!("{} could not be saved. {error}", self.file)
        })?;
        Ok(config)
    }
}

const BOM: &[u8] = b"\xef\xbb\xbf";

fn exe() -> Option<String> {
    Some(slashes(std::env::current_exe().ok()?.to_str()?))
}

/// A missing file counts as empty. An unreadable one is an error, so it is never replaced.
fn read(path: &Path) -> Result<(Vec<u8>, Value), String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(error) => return Err(format!("{} could not be read. {error}", path.display())),
    };
    let text = bytes.strip_prefix(BOM).unwrap_or(&bytes);
    let config = if text.trim_ascii().is_empty() {
        Map::new().into()
    } else {
        serde_json::from_slice(text)
            .map_err(|error| format!("{} is not valid JSON. {error}", path.display()))?
    };
    Ok((bytes, config))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = "C:/My Pets/Kimmix Desktop Pet.exe";
    const OLD: &str = "D:/Old/KimmixPet-Windows-x64.exe";

    fn agent(provider: &str) -> &'static Agent {
        AGENTS.iter().find(|a| a.provider == provider).unwrap()
    }

    fn other() -> Value {
        json!({ "type": "command", "command": "C:/Users/Kimmix/lint.exe --signal x --hook" })
    }

    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("kimmix-{name}-{}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn commands_match_the_documented_form() {
        assert_eq!(
            agent("codex").handler(EXE).unwrap()["command"],
            r#"C:/"My Pets"/"Kimmix Desktop Pet.exe" --agent-hook codex"#
        );
        assert_eq!(agent("claude").handler(EXE).unwrap()["command"], EXE);
        assert!(agent("codex").handler("C:/$x/Kimmix.exe").is_err());
        assert!(agent("claude").handler("C:/$x/Kimmix.exe").is_ok());
    }

    #[test]
    fn connects_and_restores_the_original() {
        for agent in &AGENTS {
            for original in [
                json!({}),
                json!({ "z": 1, "hooks": { "Stop": [{ "hooks": [other()] }] }, "a": [2.5] }),
                json!({ "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [other()] }], "Setup": [] } }),
            ] {
                let mut config = original.clone();
                assert!(!agent.connected(&config, EXE));
                agent.apply(&mut config, EXE, true).unwrap();
                assert!(agent.connected(&config, EXE));
                assert!(!agent.connected(&config, OLD));
                let once = config.clone();
                agent.apply(&mut config, EXE, true).unwrap();
                assert_eq!(config, once, "connecting twice changes nothing");
                agent.apply(&mut config, EXE, false).unwrap();
                assert_eq!(config.to_string(), original.to_string());
            }
        }
    }

    #[test]
    fn replaces_older_copies_in_place() {
        for agent in &AGENTS {
            let old = agent.handler(OLD).unwrap();
            let signal = json!({ "type": "command", "command": OLD, "args": ["--signal", "done", "--hook"] });
            let mut config = json!({ "hooks": {
                "Stop": [{ "hooks": [signal, other(), old] }, { "hooks": [other()] }],
                "PreToolUse": [{ "matcher": "Bash", "hooks": [old] }, { "hooks": [other()] }],
                "Setup": [{ "hooks": [old] }],
            }});
            agent.apply(&mut config, EXE, true).unwrap();
            let new = agent.handler(EXE).unwrap();
            let hooks = &config["hooks"];
            assert_eq!(
                hooks["Stop"],
                json!([{ "hooks": [new, other()] }, { "hooks": [other()] }])
            );
            assert_eq!(
                hooks["PreToolUse"],
                json!([{ "hooks": [other()] }, { "hooks": [new] }])
            );
            assert!(hooks.get("Setup").is_none());
            assert!(agent.connected(&config, EXE));
        }
    }

    #[test]
    fn unexpected_layouts_are_refused() {
        for config in [
            json!([]),
            json!({ "hooks": [] }),
            json!({ "hooks": { "Stop": 1 } }),
        ] {
            let agent = agent("claude");
            assert!(agent.apply(&mut config.clone(), EXE, true).is_err());
            assert!(!agent.connected(&config, EXE));
        }
    }

    #[test]
    fn saving_keeps_the_file_format_and_a_backup() {
        let folder = Folder::new("connect");
        let path = folder.0.join("settings.json");
        let agent = agent("claude");

        agent.save(&path, EXE, true).unwrap();
        assert!(agent.connected(&read(&path).unwrap().1, EXE));
        agent.save(&path, EXE, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"{}\n");

        let original = "\u{feff}{\r\n  \"z\": \"\u{e9}\",\r\n  \"a\": 1\r\n}";
        fs::write(&path, original).unwrap();
        agent.save(&path, EXE, true).unwrap();
        let backup = path.with_extension("before-kimmix.json");
        assert_eq!(fs::read(&backup).unwrap(), original.as_bytes());
        agent.save(&path, EXE, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), original.as_bytes());

        for broken in ["{ \"a\": 1, }", "// note\n{}", "{ \"hooks\": 3 }"] {
            fs::write(&path, broken).unwrap();
            assert!(agent.save(&path, EXE, true).is_err());
            assert_eq!(fs::read(&path).unwrap(), broken.as_bytes());
        }
        assert!(!path.with_extension("kimmix.tmp").exists());
    }
}
