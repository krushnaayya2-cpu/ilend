//! Permission decisions, written in Claude Code's documented hook output format.
//!
//! AgentBar answers the `PermissionRequest` hook, which fires only when Claude Code
//! would otherwise ask you in the terminal. "Ask" means: print nothing, so Claude Code
//! shows its normal prompt. AgentBar never approves anything on its own.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    /// Let Claude Code ask in the terminal as usual (also the answer on timeout or error).
    Ask,
}

impl Decision {
    pub fn parse(s: &str) -> Decision {
        match s.trim().to_ascii_lowercase().as_str() {
            "allow" => Decision::Allow,
            "deny" => Decision::Deny,
            _ => Decision::Ask,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Decision::Allow => "allow",
            Decision::Deny => "deny",
            Decision::Ask => "ask",
        }
    }
}

/// What the hook prints on stdout for this decision (None = print nothing).
///
/// `event` is the hook event that asked: `PermissionRequest` (normal) or `PreToolUse`.
pub fn hook_output(event: &str, decision: Decision) -> Option<String> {
    let v: Value = match (event, decision) {
        (_, Decision::Ask) => return None,
        ("PreToolUse", d) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": d.as_str(),
                "permissionDecisionReason": reason(d),
            }
        }),
        (_, Decision::Allow) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "allow" }
            }
        }),
        (_, Decision::Deny) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "deny", "message": reason(Decision::Deny) }
            }
        }),
    };
    Some(v.to_string())
}

fn reason(d: Decision) -> &'static str {
    match d {
        Decision::Allow => "Allowed in AgentBar",
        Decision::Deny => "Denied in AgentBar by the user",
        Decision::Ask => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allow_and_deny_use_the_documented_shape() {
        let a: Value = serde_json::from_str(&hook_output("PermissionRequest", Decision::Allow).unwrap()).unwrap();
        assert_eq!(a["hookSpecificOutput"]["hookEventName"], "PermissionRequest");
        assert_eq!(a["hookSpecificOutput"]["decision"]["behavior"], "allow");
        let d: Value = serde_json::from_str(&hook_output("PermissionRequest", Decision::Deny).unwrap()).unwrap();
        assert_eq!(d["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(d["hookSpecificOutput"]["decision"]["message"].as_str().unwrap().contains("Denied"));
    }

    #[test]
    fn ask_prints_nothing_so_the_terminal_prompt_shows() {
        assert_eq!(hook_output("PermissionRequest", Decision::Ask), None);
        assert_eq!(hook_output("PreToolUse", Decision::Ask), None);
    }

    #[test]
    fn pre_tool_use_shape() {
        let v: Value = serde_json::from_str(&hook_output("PreToolUse", Decision::Deny).unwrap()).unwrap();
        assert_eq!(v["hookSpecificOutput"]["permissionDecision"], "deny");
    }

    #[test]
    fn anything_unknown_is_ask() {
        assert_eq!(Decision::parse("ALLOW"), Decision::Allow);
        assert_eq!(Decision::parse("maybe"), Decision::Ask);
        assert_eq!(Decision::parse(""), Decision::Ask);
    }
}
