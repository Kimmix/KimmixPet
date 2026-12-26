use super::{FindWindowW, NAMES, PostMessageW, Signal, Update, WINDOW_CLASS, WM_APP, sender};
use serde::Deserialize;
use std::io::Read;

pub const AGENT_MESSAGE: u32 = WM_APP + 6;

// The low byte holds an activity code or a helper delta. A helper delta also
// carries a nonzero hash of the helper ID in the remaining bits of WPARAM.
const HELPER_START: usize = 11;
const HELPER_STOP: usize = 12;
const CODE_BITS: usize = 8;

#[derive(Deserialize)]
struct Hook {
    session_id: String,
    hook_event_name: String,
    tool_name: Option<String>,
    agent_id: Option<String>,
}

fn tool_signal(name: &str) -> Signal {
    match name.strip_prefix("functions.").unwrap_or(name) {
        "Edit" | "Write" | "NotebookEdit" | "apply_patch" => Signal::Typing,
        "Bash" | "PowerShell" | "exec_command" | "shell_command" | "local_shell" => {
            Signal::Building
        }
        _ if name == "functions.exec" => Signal::Building,
        _ => Signal::Thinking,
    }
}

fn parse(provider: &str, mut input: impl Read) -> Option<(usize, isize)> {
    if !matches!(provider, "codex" | "claude") {
        return None;
    }
    // Accept a BOM from Windows pipes, while streaming past unused hook fields.
    let mut prefix = Vec::with_capacity(3);
    input.by_ref().take(3).read_to_end(&mut prefix).ok()?;
    let prefix = prefix.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&prefix);
    let payload: Hook = serde_json::from_reader(prefix.chain(input)).ok()?;
    if payload.session_id.trim().is_empty() {
        return None;
    }
    let agent = payload
        .agent_id
        .as_deref()
        .filter(|id| !id.trim().is_empty());
    let code = match payload.hook_event_name.as_str() {
        "UserPromptSubmit" => 6,
        "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => {
            match tool_signal(payload.tool_name.as_deref()?) {
                Signal::Typing => 7,
                Signal::Building => 8,
                _ => 6,
            }
        }
        "PermissionRequest" => 2,
        "Stop" if agent.is_none() => 3,
        "StopFailure" if agent.is_none() => 4,
        "Interrupt" if agent.is_none() => 5,
        event @ ("SubagentStart" | "SubagentStop") => {
            let agent_hash = (sender(agent?) as usize >> CODE_BITS).max(1);
            let delta = if event == "SubagentStart" {
                HELPER_START
            } else {
                HELPER_STOP
            };
            (agent_hash << CODE_BITS) | delta
        }
        _ => return None,
    };
    Some((code, sender(&format!("{provider}\0{}", payload.session_id))))
}

pub(super) fn decode(word: usize) -> Option<Update> {
    let agent = word >> CODE_BITS;
    let code = word & ((1 << CODE_BITS) - 1);
    match (agent, code) {
        (0, 1..=10) => Some(Update::Activity(NAMES[code - 1].1)),
        (1.., HELPER_START) => Some(Update::HelperStart(agent)),
        (1.., HELPER_STOP) => Some(Update::HelperStop(agent)),
        _ => None,
    }
}

pub fn send_agent(args: &[String], input: impl Read) {
    let Some(provider) = args
        .iter()
        .position(|arg| arg == "--agent-hook")
        .and_then(|index| args.get(index + 1))
    else {
        return;
    };
    unsafe {
        let pet = FindWindowW(WINDOW_CLASS, std::ptr::null());
        if !pet.is_null()
            && let Some((code, session)) = parse(provider, input)
        {
            PostMessageW(pet, AGENT_MESSAGE, code, session);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hook(
        provider: &str,
        event: &str,
        tool: Option<&str>,
        agent: Option<&str>,
    ) -> Option<(Update, isize)> {
        let input = json!({
            "session_id": "session",
            "hook_event_name": event,
            "tool_name": tool,
            "agent_id": agent,
            "tool_input": {"unused": "ignored"},
        });
        let (code, session) = parse(provider, input.to_string().as_bytes())?;
        Some((decode(code)?, session))
    }

    #[test]
    fn dispatches_agent_and_tool_events() {
        for (event, signal) in [
            ("UserPromptSubmit", Signal::Thinking),
            ("PermissionRequest", Signal::Waiting),
            ("Stop", Signal::Done),
            ("StopFailure", Signal::Failed),
            ("Interrupt", Signal::Clear),
        ] {
            assert_eq!(
                hook("claude", event, None, None).map(|(update, _)| update),
                Some(Update::Activity(signal))
            );
        }
        for event in ["PreToolUse", "PostToolUse", "PostToolUseFailure"] {
            for (tool, signal) in [
                ("Edit", Signal::Typing),
                ("Write", Signal::Typing),
                ("NotebookEdit", Signal::Typing),
                ("apply_patch", Signal::Typing),
                ("functions.apply_patch", Signal::Typing),
                ("Bash", Signal::Building),
                ("PowerShell", Signal::Building),
                ("functions.exec", Signal::Building),
                ("exec_command", Signal::Building),
                ("functions.exec_command", Signal::Building),
                ("shell_command", Signal::Building),
                ("WebSearch", Signal::Thinking),
            ] {
                assert_eq!(
                    hook("codex", event, Some(tool), None).map(|(update, _)| update),
                    Some(Update::Activity(signal))
                );
            }
        }
    }

    #[test]
    fn scopes_sessions_and_matches_helper_deltas() {
        let start = hook("codex", "SubagentStart", None, Some("helper"));
        let stop = hook("codex", "SubagentStop", None, Some("helper"));
        let (
            Some((Update::HelperStart(start_agent), start_session)),
            Some((Update::HelperStop(stop_agent), stop_session)),
        ) = (start, stop)
        else {
            panic!("expected both helper deltas");
        };
        assert_eq!(start_agent, stop_agent);
        assert_eq!(start_session, stop_session);
        let (_, claude_session) = hook("claude", "SubagentStart", None, Some("helper")).unwrap();
        assert_ne!(start_session, claude_session);
        let (_, session) = parse(
            "codex",
            "\u{feff}{\"session_id\":\"other\",\"hook_event_name\":\"Stop\"}".as_bytes(),
        )
        .unwrap();
        assert_ne!(start_session, session);
    }

    #[test]
    fn malformed_payloads_and_child_completion_are_quiet() {
        for input in [
            "",
            "{}",
            r#"{"session_id":" ","hook_event_name":"Stop"}"#,
            r#"{"session_id":12,"hook_event_name":"Stop"}"#,
            r#"{"session_id":"a","hook_event_name":"Stop"}junk"#,
        ] {
            assert_eq!(parse("codex", input.as_bytes()), None);
        }
        assert_eq!(hook("unknown", "Stop", None, None), None);
        assert_eq!(hook("codex", "Stop", None, Some("helper")), None);
        assert_eq!(hook("codex", "StopFailure", None, Some("helper")), None);
        assert_eq!(hook("claude", "SubagentStop", None, None), None);
        assert_eq!(hook("claude", "PostToolUse", None, None), None);
        assert_eq!(decode(11), None);
        assert_eq!(decode(0x0106), None);
    }
}
