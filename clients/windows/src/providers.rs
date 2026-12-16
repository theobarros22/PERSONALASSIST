//! Which model the brain uses, and where its API keys live: the same table
//! as the macOS app (`BrainLaunch.providers`), so both apps offer the same
//! choices. One provider is active at a time; switching restarts the brain
//! the tray started, with only the keys that brain needs.
//!
//! Keys are stored in Windows Credential Manager (`win::creds`), never in a
//! file, on a command line or in the tray's settings. Only the decisions
//! live here, tested on any OS.

use std::path::Path;

/// One choice in the tray's Model menu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Provider {
    /// What the menu shows.
    pub name: &'static str,
    /// The brain's spec prefix (`vendor:model`).
    pub vendor: &'static str,
    /// The environment variable the brain reads the key from; also the
    /// Credential Manager entry's name. None: no key needed.
    pub key_env: Option<&'static str>,
    pub default_model: &'static str,
    /// Where to get a key.
    pub key_hint: &'static str,
}

impl Provider {
    /// The brain's `--provider` value.
    pub fn spec(&self) -> String {
        format!("{}:{}", self.vendor, self.default_model)
    }
}

/// Same order and models as the macOS app, plus NVIDIA (Windows only).
pub const PROVIDERS: [Provider; 9] = [
    Provider {
        name: "OpenAI",
        vendor: "openai",
        key_env: Some("OPENAI_API_KEY"),
        default_model: "gpt-6-luna",
        key_hint: "platform.openai.com/api-keys",
    },
    Provider {
        name: "Anthropic",
        vendor: "anthropic",
        key_env: Some("ANTHROPIC_API_KEY"),
        default_model: "claude-haiku-5-5",
        key_hint: "console.anthropic.com/settings/keys",
    },
    Provider {
        name: "Gemini",
        vendor: "gemini",
        key_env: Some("GEMINI_API_KEY"),
        default_model: "gemini-3.1-flash-lite",
        key_hint: "aistudio.google.com/apikey",
    },
    Provider {
        name: "OpenRouter",
        vendor: "openrouter",
        key_env: Some("OPENROUTER_API_KEY"),
        default_model: "google/gemini-3.1-flash-lite",
        key_hint: "one key for many models: openrouter.ai/keys",
    },
    Provider {
        name: "DeepSeek",
        vendor: "deepseek",
        key_env: Some("DEEPSEEK_API_KEY"),
        default_model: "deepseek-flash",
        key_hint: "platform.deepseek.com/api_keys",
    },
    // Windows only (not in the macOS table yet): the NVIDIA API Catalog,
    // OpenAI-compatible, with a vision model that writes command lines.
    Provider {
        name: "NVIDIA",
        vendor: "nvidia",
        key_env: Some("NVIDIA_API_KEY"),
        default_model: "nvidia/nemotron-3.5-super-vl-120b-a12b",
        key_hint: "build.nvidia.com (API key starts with nvapi-)",
    },
    Provider {
        name: "Local",
        vendor: "ollama",
        key_env: None,
        default_model: "qwen2.5vl:7b",
        key_hint: "runs on this PC with Ollama, no key needed",
    },
    Provider {
        name: "ChatGPT plan",
        vendor: "chatgpt",
        key_env: None,
        default_model: "default",
        key_hint: "uses your own Codex CLI (codex login), no API key",
    },
    Provider {
        name: "Demo",
        vendor: "fake",
        key_env: None,
        default_model: "demo",
        key_hint: "a scripted model for a first look: no key, no network",
    },
];

/// The provider until the user picks another.
pub const DEFAULT_PROVIDER: &str = "OpenAI";

/// The brain also uses the OpenAI key for push-to-talk speech to text and
/// the safety checker (it falls back to an offline checker without one).
pub const SPEECH_KEY_ENV: &str = "OPENAI_API_KEY";

/// By menu name or vendor, any case (`openai`, `OpenAI`, `claude` is not
/// accepted: use the names the menu shows or the vendor).
pub fn find(name: &str) -> Option<&'static Provider> {
    let n = name.trim();
    PROVIDERS
        .iter()
        .find(|p| p.name.eq_ignore_ascii_case(n) || p.vendor.eq_ignore_ascii_case(n))
}

/// The saved choice, or the default when nothing (or something unknown) is
/// saved.
pub fn chosen(saved: Option<&str>) -> &'static Provider {
    saved
        .and_then(find)
        .or_else(|| find(DEFAULT_PROVIDER))
        .expect("the default provider is in the table")
}

/// The keys handed to the brain the tray starts: the provider's and the
/// speech key. Other saved keys stay in Credential Manager.
pub fn brain_key_envs(p: &Provider) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = p.key_env.into_iter().collect();
    if !out.contains(&SPEECH_KEY_ENV) {
        out.push(SPEECH_KEY_ENV);
    }
    out
}

/// Every key the tray can store.
pub fn key_envs() -> impl Iterator<Item = &'static str> {
    PROVIDERS.iter().filter_map(|p| p.key_env)
}

/// The saved choice lives in `<dir>\provider`, one line: the menu name.
pub fn settings_file(dir: &Path) -> std::path::PathBuf {
    dir.join("provider")
}

/// A pasted key, cleaned: surrounding spaces and quotes go; anything else
/// that cannot be in an API key is refused. The key itself is never echoed
/// back in an error.
pub fn clean_key(raw: &str) -> Result<String, String> {
    // A pipe from PowerShell starts with a byte order mark, and text copied
    // from a web page can carry zero-width characters: neither is the key.
    let visible: String = raw
        .chars()
        .filter(|c| !matches!(c, '\u{feff}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{2060}'))
        .collect();
    let k = visible.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    if k.is_empty() {
        return Err("no key was entered".into());
    }
    if k.len() < 16 {
        return Err("that is too short to be an API key".into());
    }
    if k.len() > 512 {
        return Err("that is too long to be an API key".into());
    }
    if !k.chars().all(|c| c.is_ascii_graphic()) {
        return Err("an API key has no spaces or special characters; paste only the key".into());
    }
    Ok(k.to_string())
}

/// `--set-key PROVIDER`, `--delete-key PROVIDER`, `--keys`: manage the
/// saved keys from a terminal. The key is read from the console with echo
/// off (or from a pipe), never from the command line, where other programs
/// and the shell history could see it.
#[derive(Debug, Clone, PartialEq)]
pub enum KeyCommand {
    Set(&'static Provider),
    Delete(&'static Provider),
    List,
}

/// None when `args` is not a key command.
pub fn parse_key_command(args: &[String]) -> Option<Result<KeyCommand, String>> {
    let first = args.first()?.as_str();
    if !matches!(first, "--set-key" | "--delete-key" | "--keys") {
        return None;
    }
    let names = || {
        PROVIDERS
            .iter()
            .filter(|p| p.key_env.is_some())
            .map(|p| p.vendor)
            .collect::<Vec<_>>()
            .join(", ")
    };
    Some(match (first, &args[1..]) {
        ("--keys", []) => Ok(KeyCommand::List),
        ("--set-key" | "--delete-key", [name]) => match find(name) {
            Some(p) if p.key_env.is_some() => Ok(if first == "--set-key" {
                KeyCommand::Set(p)
            } else {
                KeyCommand::Delete(p)
            }),
            Some(p) => Err(format!("{} needs no API key", p.name)),
            None => Err(format!("unknown provider {name} (one of: {})", names())),
        },
        ("--set-key", [_, ..]) => {
            Err("do not put the key on the command line; run `--set-key PROVIDER` and paste it when asked".into())
        }
        _ => Err(format!(
            "usage: --set-key PROVIDER | --delete-key PROVIDER | --keys (providers: {})",
            names()
        )),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn the_table_matches_the_mac_app_and_defaults_to_openai() {
        assert_eq!(chosen(None).name, "OpenAI");
        assert_eq!(chosen(Some("nonsense")).name, "OpenAI");
        assert_eq!(chosen(Some("anthropic")).spec(), "anthropic:claude-haiku-5-5");
        assert_eq!(chosen(Some(" Gemini\n")).spec(), "gemini:gemini-3.1-flash-lite");
        assert_eq!(
            find("OpenRouter").unwrap().spec(),
            "openrouter:google/gemini-3.1-flash-lite"
        );
        assert_eq!(find("openai").unwrap().spec(), "openai:gpt-6-luna");
        // Names and vendors are unique, so a saved name finds one entry.
        for p in PROVIDERS {
            assert_eq!(find(p.name), Some(&p));
            assert_eq!(find(p.vendor), Some(&p));
        }
    }

    #[test]
    fn the_brain_gets_only_the_keys_it_needs() {
        assert_eq!(brain_key_envs(find("openai").unwrap()), ["OPENAI_API_KEY"]);
        assert_eq!(
            brain_key_envs(find("anthropic").unwrap()),
            ["ANTHROPIC_API_KEY", "OPENAI_API_KEY"]
        );
        assert_eq!(brain_key_envs(find("local").unwrap()), ["OPENAI_API_KEY"]);
        assert_eq!(key_envs().count(), 6);
        assert_eq!(
            brain_key_envs(find("nvidia").unwrap()),
            ["NVIDIA_API_KEY", "OPENAI_API_KEY"]
        );
        assert_eq!(
            find("NVIDIA").unwrap().spec(),
            "nvidia:nvidia/nemotron-3.5-super-vl-120b-a12b"
        );
    }

    #[test]
    fn pasted_keys_are_cleaned_and_never_echoed() {
        assert_eq!(
            clean_key("  \"sk-test-1234567890abcd\"\r\n").unwrap(),
            "sk-test-1234567890abcd"
        );
        assert_eq!(
            clean_key("\u{feff}sk-test-1234567890abcd\u{200b}\n").unwrap(),
            "sk-test-1234567890abcd"
        );
        assert!(clean_key("").is_err());
        assert!(clean_key("short").is_err());
        let bad = clean_key("sk-test 1234567890abcd").unwrap_err();
        assert!(!bad.contains("sk-test"), "the key is not in the error");
        assert!(clean_key(&"a".repeat(513)).is_err());
    }

    #[test]
    fn key_commands() {
        assert_eq!(parse_key_command(&s(&["--tray"])), None);
        assert_eq!(parse_key_command(&s(&["--keys"])), Some(Ok(KeyCommand::List)));
        assert_eq!(
            parse_key_command(&s(&["--set-key", "OpenAI"])),
            Some(Ok(KeyCommand::Set(find("openai").unwrap())))
        );
        assert_eq!(
            parse_key_command(&s(&["--delete-key", "gemini"])),
            Some(Ok(KeyCommand::Delete(find("gemini").unwrap())))
        );
        let on_line = parse_key_command(&s(&["--set-key", "openai", "sk-abc"]))
            .unwrap()
            .unwrap_err();
        assert!(on_line.contains("not put the key on the command line") && !on_line.contains("sk-abc"));
        assert!(parse_key_command(&s(&["--set-key", "local"])).unwrap().is_err());
        assert!(
            parse_key_command(&s(&["--set-key", "nope"]))
                .unwrap()
                .unwrap_err()
                .contains("openai")
        );
        assert!(parse_key_command(&s(&["--set-key"])).unwrap().is_err());
    }
}
