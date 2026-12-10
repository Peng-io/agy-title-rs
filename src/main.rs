use std::io::{Read, Write};
use std::path::Path;

use serde_json::Value;

fn main() {
    let mut buf = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut buf);
    let root: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
    let _ = std::io::stdout().write_all(render_title(&root).as_bytes());
}

fn render_title(root: &Value) -> String {
    let icon = match root.get("agent_state").and_then(Value::as_str) {
        Some("idle") => "😴",
        Some("working" | "thinking") => "🏃",
        Some("tool_use") => "🛠️",
        Some("reviewing") => "👀",
        Some("initializing") => "🚀",
        Some("authenticating") => "🔑",
        Some("error") => "❌",
        _ => "🤖",
    };

    let conv_title = root
        .get("conversation_title")
        .and_then(Value::as_str)
        .map(collapse_whitespace)
        .filter(|s| !s.is_empty());

    let dir_name = root
        .get("workspace")
        .and_then(|w| w.get("current_dir"))
        .or_else(|| root.get("cwd"))
        .and_then(Value::as_str)
        .and_then(last_component)
        .filter(|s| !s.is_empty());

    let label = conv_title
        .as_deref()
        .or(dir_name)
        .unwrap_or("agy");

    format!("{icon} {label}\n")
}

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.trim().chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

fn last_component(path: &str) -> Option<&str> {
    Path::new(path).file_name().and_then(|n| n.to_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn uses_conversation_title_when_present() {
        let payload = json!({
            "agent_state": "working",
            "conversation_title": "排查终端标题与黑窗",
            "workspace": { "current_dir": "D:\\code\\demo-project" }
        });
        assert_eq!(render_title(&payload), "🏃 排查终端标题与黑窗\n");
    }

    #[test]
    fn falls_back_to_workspace_dir_when_no_title() {
        let payload = json!({
            "agent_state": "idle",
            "workspace": { "current_dir": "D:\\code\\demo-project\\" }
        });
        assert_eq!(render_title(&payload), "😴 demo-project\n");

        let cwd_only = json!({
            "agent_state": "tool_use",
            "cwd": "D:/code/demo-project"
        });
        assert_eq!(render_title(&cwd_only), "🛠️ demo-project\n");
    }

    #[test]
    fn sanitizes_control_chars_in_title() {
        let payload = json!({
            "agent_state": "reviewing",
            "conversation_title": "  修复\t换行\r\n标题  "
        });
        assert_eq!(render_title(&payload), "👀 修复 换行 标题\n");
    }

    #[test]
    fn maps_all_known_agent_states() {
        let cases = [
            ("idle", "😴"),
            ("working", "🏃"),
            ("thinking", "🏃"),
            ("tool_use", "🛠️"),
            ("reviewing", "👀"),
            ("initializing", "🚀"),
            ("authenticating", "🔑"),
            ("error", "❌"),
            ("unknown", "🤖"),
        ];
        for (state, icon) in cases {
            let payload = json!({ "agent_state": state, "conversation_title": "t" });
            assert_eq!(render_title(&payload), format!("{icon} t\n"));
        }
    }

    #[test]
    fn handles_empty_and_invalid_json() {
        assert_eq!(render_title(&Value::Null), "🤖 agy\n");
    }
}
