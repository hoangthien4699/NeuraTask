use crate::{analysis::Activity, model::safe_context};
use serde_json::Value as V;
use std::collections::{HashMap, VecDeque};

#[derive(Default)]
pub struct History {
    pub entries: VecDeque<String>,
    pub toggle: Option<bool>,
}
impl History {
    pub fn push(&mut self, line: String) {
        if self.entries.len() >= 160 {
            self.entries.pop_front();
        }
        self.entries.push_back(line);
    }
}
fn clean(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if safe_context(s).is_err()
        || [
            "token",
            "authorization",
            "sk-",
            "secret",
            "signature=",
            "cookie",
            "ghp_",
            "base64",
            "https://",
        ]
        .iter()
        .any(|k| lower.contains(k))
    {
        return "Đã ẩn nội dung có thể chứa thông tin nhạy cảm".into();
    }
    let mut out: String = s
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .take(1800)
        .collect();
    if s.chars().count() > 1800 {
        out.push_str("…")
    }
    out
}
fn field<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn diff(v: &V) -> String {
    let mut out = String::new();
    for (prefix, key) in [("−", "old_string"), ("+", "new_string"), ("+", "content")] {
        for line in field(v, key).lines().take(14) {
            out.push_str(&format!("\n{prefix} {line}"));
        }
    }
    out
}
#[derive(Default)]
pub struct Stream {
    tools: HashMap<String, String>,
    draft: String,
    structured: bool,
}
impl Stream {
    pub fn read(&mut self, v: &V, live: &Activity) {
        let emit = |s: String| live.record(&s);
        match field(v, "type") {
            "stream_event" => {
                let e = &v["event"];
                if e["type"] == "content_block_start" {
                    self.draft.clear();
                    self.structured = e["content_block"]["name"] == "StructuredOutput";
                }
                if e["type"] != "content_block_delta" || self.draft.len() > 16000 {
                    return;
                }
                let d = &e["delta"];
                let mut update = live.clone();
                if d["type"] == "text_delta" {
                    self.draft.push_str(field(d, "text"));
                    update.partial = clean(&self.draft);
                } else if self.structured && d["type"] == "input_json_delta" {
                    self.draft.push_str(field(d, "partial_json"));
                    // A structured response is incomplete until the tool call ends.
                    // Preview only the report string, never arbitrary tool arguments.
                    for key in ["report", "message"] {
                        let Some((_, tail)) = self.draft.split_once(&format!("\"{key}\"")) else {
                            continue;
                        };
                        let Some(raw) = tail
                            .trim_start()
                            .strip_prefix(':')
                            .and_then(|s| s.trim_start().strip_prefix('"'))
                        else {
                            continue;
                        };
                        let quoted = format!("\"{raw}\"");
                        if let Some(Ok(value)) = serde_json::Deserializer::from_str(&quoted)
                            .into_iter::<String>()
                            .next()
                        {
                            update.partial = clean(&value);
                            break;
                        }
                    }
                }
                if !update.partial.is_empty() {
                    update.send()
                }
            }
            "system" if v["subtype"] == "init" => emit(format!(
                "Phiên {} · {}",
                field(v, "session_id"),
                field(v, "model")
            )),
            "assistant" | "user" => {
                for b in v["message"]["content"].as_array().into_iter().flatten() {
                    match field(b, "type") {
                        "text" if v["type"] == "assistant" => {
                            emit(format!("Claude\n{}", field(b, "text")))
                        }
                        "tool_use" => {
                            let name = field(b, "name");
                            let i = &b["input"];
                            let label = format!("{} {}", name, field(i, "file_path"))
                                .trim()
                                .to_owned();
                            self.tools.insert(field(b, "id").to_string(), label.clone());
                            let detail = match name {
                                "Edit" | "Write" => diff(i),
                                "MultiEdit" => i["edits"]
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .take(5)
                                    .map(diff)
                                    .collect(),
                                "Bash" => format!("\n$ {}", field(i, "command")),
                                "Glob" | "Grep" => {
                                    format!("  {}  {}", field(i, "pattern"), field(i, "path"))
                                }
                                "StructuredOutput" => {
                                    format!("\n{}{}", field(i, "report"), field(i, "message"))
                                }
                                _ => String::new(),
                            };
                            emit(format!("{label}{detail}"));
                        }
                        "tool_result" => {
                            let Some(label) = self.tools.remove(field(b, "tool_use_id")) else {
                                continue;
                            };
                            let status = if b["is_error"] == true {
                                "Lỗi"
                            } else {
                                "Hoàn tất"
                            };
                            let output = if label == "Bash" || b["is_error"] == true {
                                field(b, "content")
                                    .lines()
                                    .take(8)
                                    .collect::<Vec<_>>()
                                    .join("\n")
                            } else {
                                String::new()
                            };
                            emit(format!("{status} · {label}\n{output}"));
                        }
                        _ => (),
                    }
                }
            }
            "result" => {
                let result = &v["structured_output"];
                let summary = ["message", "report"]
                    .iter()
                    .find_map(|k| result[*k].as_str())
                    .unwrap_or_default();
                emit(format!(
                    "{}\n{summary}",
                    if v["is_error"] == true {
                        "Claude báo lỗi"
                    } else {
                        "Claude đã trả kết quả"
                    }
                ));
            }
            _ => (),
        }
    }
}
impl Activity {
    pub fn record(&self, s: &str) {
        let mut event = self.clone();
        event.entry = Some(format!(
            "{}  ·  {}\n{}",
            chrono::Local::now().format("%H:%M:%S"),
            self.phase,
            clean(s.trim())
        ));
        event.send();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn stream_filters_private_blocks_and_pairs_results() {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::analysis::observe(tx);
        let live = Activity::new("one");
        let mut stream = Stream::default();
        for v in [
            json!({"type":"stream_event","event":{"type":"content_block_delta","delta":{"type":"text_delta","text":"Kiểm tra"}}}),
            json!({"type":"assistant","message":{"content":[{"type":"thinking","thinking":"hidden"},{"type":"tool_use","id":"x","name":"Edit","input":{"file_path":"main.rs","old_string":"foo","new_string":"bar"}}]}}),
            json!({"type":"user","message":{"content":[{"type":"text","text":"hidden"},{"type":"tool_result","tool_use_id":"x","content":"hidden"}]}}),
            json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"echo token=hidden"}}]}}),
        ] {
            stream.read(&v, &live)
        }
        assert_eq!(rx.try_recv().unwrap().partial, "Kiểm tra");
        let log = rx.try_iter().map(|e| e.entry.unwrap()).collect::<String>();
        assert!(
            log.contains("− foo\n+ bar")
                && log.contains("Hoàn tất · Edit main.rs")
                && !log.contains("hidden")
        );
    }

    #[test]
    #[cfg(unix)]
    fn cli_output_before_exit() {
        use std::{process::Command, sync::mpsc, time::Duration};
        let (tx, rx) = mpsc::channel();
        let gate = crate::engine::home().join("session-stream-go");
        let path = gate.clone();
        let worker = std::thread::spawn(move || {
            crate::analysis::observe(tx);
            let mut cmd = Command::new("sh");
            cmd.env("GATE", path).args([
                "-c",
                r#"
cat >/dev/null
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Đang xem"}]}}'
for i in $(seq 1 100); do test -f "$GATE" && break; sleep .05; done
test -f "$GATE" || exit 1
echo '{"type":"result","structured_output":{"passed":true}}'
"#,
                "fixture",
            ]);
            crate::evidence::execute(&mut cmd, json!({}), vec![], Some(&Activity::new("two")))
                .unwrap()
        });
        let e = rx.recv_timeout(Duration::from_secs(3)).unwrap();
        assert!(e.entry.unwrap().contains("Đang xem") && !worker.is_finished());
        std::fs::create_dir_all(gate.parent().unwrap()).unwrap();
        std::fs::write(&gate, "").unwrap();
        assert_eq!(worker.join().unwrap()["structured_output"]["passed"], true);
        std::fs::remove_file(gate).unwrap();
    }
}
