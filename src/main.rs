use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde_json::Value;

const SUMMARIES_DB_NAME: &str = "conversation_summaries.db";

fn main() {
    let mut buf = Vec::new();
    let _ = std::io::stdin().read_to_end(&mut buf);
    let root: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
    let _ = std::io::stdout().write_all(render_title(&root).as_bytes());
}

fn render_title(root: &Value) -> String {
    render_title_with_db(root, || find_summaries_db_path(root))
}

fn render_title_with_db<F>(root: &Value, resolve_db: F) -> String
where
    F: FnOnce() -> Option<PathBuf>,
{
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

    let conv_title = non_empty_collapsed(root.get("conversation_title").and_then(Value::as_str));

    let dir_name = root
        .get("workspace")
        .and_then(|w| w.get("current_dir"))
        .or_else(|| root.get("cwd"))
        .and_then(Value::as_str)
        .and_then(last_component)
        .filter(|s| !s.is_empty());

    let label = conv_title
        .or_else(|| lookup_summary_title(root, resolve_db))
        .or_else(|| dir_name.map(str::to_owned))
        .unwrap_or_else(|| "agy".to_owned());

    format!("{icon} {label}\n")
}

fn lookup_summary_title<F>(root: &Value, resolve_db: F) -> Option<String>
where
    F: FnOnce() -> Option<PathBuf>,
{
    let conv_id = root
        .get("conversation_id")
        .and_then(Value::as_str)?
        .trim();
    if conv_id.is_empty() {
        return None;
    }
    let db_path = resolve_db()?;
    query_summary_title(&db_path, conv_id)
}

fn query_summary_title(db_path: &Path, conversation_id: &str) -> Option<String> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags).ok()?;
    let _ = conn.busy_timeout(Duration::from_millis(50));
    let raw: Option<String> = conn
        .query_row(
            "SELECT title FROM conversation_summaries WHERE conversation_id = ?1",
            [conversation_id],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .ok()
        .flatten()
        .flatten();
    non_empty_collapsed(raw.as_deref())
}

fn find_summaries_db_path(root: &Value) -> Option<PathBuf> {
    find_summaries_db_path_with(
        root,
        std::env::var_os("ANTIGRAVITY_APP_DATA_DIR").as_deref(),
        std::env::var_os("USERPROFILE").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

fn find_summaries_db_path_with(
    root: &Value,
    app_data_dir: Option<&OsStr>,
    userprofile: Option<&OsStr>,
    home: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(dir) = app_data_dir.filter(|s| !s.is_empty()) {
        let candidate = Path::new(dir).join(SUMMARIES_DB_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    if let Some(tp) = root
        .get("transcript_path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        for ancestor in Path::new(tp).ancestors().skip(1).take(6) {
            let candidate = ancestor.join(SUMMARIES_DB_NAME);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    for home_dir in [userprofile, home].into_iter().flatten() {
        if home_dir.is_empty() {
            continue;
        }
        let candidate = Path::new(home_dir)
            .join(".gemini")
            .join("antigravity-cli")
            .join(SUMMARIES_DB_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn non_empty_collapsed(raw: Option<&str>) -> Option<String> {
    raw.map(collapse_whitespace).filter(|s| !s.is_empty())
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
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(prefix: &str) -> Self {
            static COUNTER: AtomicUsize = AtomicUsize::new(0);
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "agy-title-rs-{prefix}-{}-{id}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn create_summaries_db(dir: &Path, rows: &[(&str, &str)]) -> (PathBuf, Connection) {
        let db_path = dir.join(SUMMARIES_DB_NAME);
        let conn = Connection::open(&db_path).expect("open temp db");
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE conversation_summaries (
                 conversation_id TEXT PRIMARY KEY,
                 title TEXT NOT NULL DEFAULT ''
             );",
        )
        .expect("init schema");
        for (id, title) in rows {
            conn.execute(
                "INSERT INTO conversation_summaries (conversation_id, title) VALUES (?1, ?2)",
                [id, title],
            )
            .expect("insert row");
        }
        (db_path, conn)
    }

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

    #[test]
    fn falls_back_to_summary_db_title_when_conversation_title_missing() {
        let tmp = TempDir::new("wal-title");
        let (db_path, _writer) =
            create_summaries_db(&tmp.path, &[("conv-123", "  自动\n生成\t标题  ")]);
        let payload = json!({
            "agent_state": "working",
            "conversation_id": "conv-123",
            "workspace": { "current_dir": "D:\\code\\demo-project" }
        });
        assert_eq!(
            render_title_with_db(&payload, || Some(db_path.clone())),
            "🏃 自动 生成 标题\n"
        );
    }

    #[test]
    fn prefers_explicit_conversation_title_over_summary_db() {
        let payload = json!({
            "agent_state": "idle",
            "conversation_id": "conv-123",
            "conversation_title": "手动重命名",
            "workspace": { "current_dir": "D:\\code\\demo-project" }
        });
        let out = render_title_with_db(&payload, || {
            panic!("summary DB should not be resolved when conversation_title is present");
        });
        assert_eq!(out, "😴 手动重命名\n");
    }

    #[test]
    fn falls_back_to_dir_when_summary_missing_or_empty() {
        let tmp = TempDir::new("empty-summary");
        let (db_path, _writer) = create_summaries_db(&tmp.path, &[("conv-empty", "  \t\n ")]);

        let empty_row = json!({
            "agent_state": "idle",
            "conversation_id": "conv-empty",
            "workspace": { "current_dir": "D:\\code\\demo-project" }
        });
        assert_eq!(
            render_title_with_db(&empty_row, || Some(db_path.clone())),
            "😴 demo-project\n"
        );

        let missing_row = json!({
            "agent_state": "tool_use",
            "conversation_id": "conv-unknown",
            "cwd": "D:/code/demo-project"
        });
        assert_eq!(
            render_title_with_db(&missing_row, || Some(db_path)),
            "🛠️ demo-project\n"
        );

        let missing_db = tmp.path.join("nonexistent.db");
        assert_eq!(
            render_title_with_db(&missing_row, || Some(missing_db)),
            "🛠️ demo-project\n"
        );
    }

    #[test]
    fn resolves_summaries_db_from_app_data_dir_transcript_or_home() {
        let tmp = TempDir::new("resolve-path");
        let app_dir = tmp.path.join("app-data");
        let transcript_root = tmp.path.join("from-transcript");
        let home_dir = tmp.path.join("home");
        let home_app_dir = home_dir.join(".gemini").join("antigravity-cli");

        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(
            transcript_root
                .join("brain")
                .join("conv-1")
                .join(".system_generated")
                .join("logs"),
        )
        .unwrap();
        std::fs::create_dir_all(&home_app_dir).unwrap();

        let app_db = app_dir.join(SUMMARIES_DB_NAME);
        let transcript_db = transcript_root.join(SUMMARIES_DB_NAME);
        let home_db = home_app_dir.join(SUMMARIES_DB_NAME);
        std::fs::write(&app_db, b"").unwrap();
        std::fs::write(&transcript_db, b"").unwrap();
        std::fs::write(&home_db, b"").unwrap();

        let transcript_file = transcript_root
            .join("brain")
            .join("conv-1")
            .join(".system_generated")
            .join("logs")
            .join("transcript.jsonl");
        let payload = json!({
            "transcript_path": transcript_file.to_string_lossy()
        });

        assert_eq!(
            find_summaries_db_path_with(
                &payload,
                Some(app_dir.as_os_str()),
                Some(home_dir.as_os_str()),
                None,
            ),
            Some(app_db)
        );
        assert_eq!(
            find_summaries_db_path_with(&payload, None, Some(home_dir.as_os_str()), None),
            Some(transcript_db)
        );
        assert_eq!(
            find_summaries_db_path_with(&Value::Null, None, None, Some(home_dir.as_os_str())),
            Some(home_db)
        );
    }
}
