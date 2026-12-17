use crate::{
    api::id,
    model::{safe_context, Job},
};
use anyhow::{ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use reqwest::{blocking::Client, Url};
use serde_json::{json, Value as V};
use std::{
    collections::HashSet,
    io::{self, Read, Write},
    process::{Command, Stdio},
    time::Duration,
};

pub type Blocks = Vec<V>;
const LIMIT: usize = 4 * 1024 * 1024;
fn entries(v: &V) -> impl Iterator<Item = &V> {
    v["attachments"]
        .as_array()
        .into_iter()
        .flatten()
        .chain(v["attachment"].as_object().map(|_| &v["attachment"]))
        .chain(
            v["comment"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|part| {
                    if part["attachment"].is_object() {
                        Some(&part["attachment"])
                    } else if part["image"].is_object() {
                        Some(&part["image"])
                    } else if matches!(part["type"].as_str(), Some("attachment" | "image"))
                        && part["data"].is_object()
                    {
                        Some(&part["data"])
                    } else if matches!(part["type"].as_str(), Some("attachment" | "image")) {
                        Some(part)
                    } else {
                        None
                    }
                }),
        )
}
pub fn attached(v: &V) -> bool {
    entries(v).next().is_some()
}
fn trusted(url: &str) -> Result<Url> {
    let u = Url::parse(url).map_err(|_| anyhow::anyhow!("thiếu liên kết tải"))?;
    let h = u.host_str().unwrap_or("");
    ensure!(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.port().is_none()
            && (h == "attachments.clickup.com"
                || h.ends_with(".attachments.clickup.com")
                || h == "clickup-attachments.com"
                || h.ends_with(".clickup-attachments.com")
                || h == "attachments-public.clickup.com"),
        "liên kết ngoài máy chủ tệp ClickUp"
    );
    Ok(u)
}
fn download(client: &Client, url: &str) -> Result<Vec<u8>> {
    let url = trusted(url)?;
    // Signed attachment URLs must never receive the ClickUp API token.
    let resp = client
        .get(url)
        .send()
        .map_err(|_| anyhow::anyhow!("không tải được"))?;
    ensure!(
        resp.status().is_success(),
        "không thể tải (HTTP {})",
        resp.status().as_u16()
    );
    ensure!(
        resp.content_length().unwrap_or_default() <= LIMIT as u64,
        "vượt 4 MB"
    );
    let mut bytes = vec![];
    resp.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= LIMIT, "vượt 4 MB");
    Ok(bytes)
}
fn block(name: &str, bytes: &[u8]) -> Result<V> {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let (kind, mime) = match ext.as_str() {
        "jpg" | "jpeg" if bytes.starts_with(b"\xff\xd8\xff") => ("image", "image/jpeg"),
        "png" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => ("image", "image/png"),
        "webp" if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") => {
            ("image", "image/webp")
        }
        "gif" if bytes.starts_with(b"GIF8") => ("image", "image/gif"),
        "pdf" if bytes.starts_with(b"%PDF-") => ("document", "application/pdf"),
        "txt" | "md" | "csv" | "json" | "log" => {
            ensure!(bytes.len() <= 64000, "văn bản vượt 64 KB");
            let text = std::str::from_utf8(bytes).context("không phải UTF-8")?;
            ensure!(
                !text.trim().is_empty() && safe_context(text).is_ok(),
                "trống hoặc có dấu hiệu chứa thông tin nhạy cảm"
            );
            return Ok(json!({"type":"text","text":text}));
        }
        _ => anyhow::bail!("sai định dạng hoặc chưa hỗ trợ"),
    };
    Ok(
        json!({"type":kind,"source":{"type":"base64","media_type":mime,"data":STANDARD.encode(bytes)}}),
    )
}
pub fn gather(j: &mut Job, task: &V, comments: &[V], include: bool) -> Result<Blocks> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?;
    gather_with(j, task, comments, include, |url| download(&client, url))
}
fn gather_with(
    j: &mut Job,
    task: &V,
    comments: &[V],
    include: bool,
    mut fetch: impl FnMut(&str) -> Result<Vec<u8>>,
) -> Result<Blocks> {
    let mut seen = HashSet::new();
    let mut blocks = vec![];
    let mut total = 0;
    let mut attempts = 0;
    j.attachments.clear();
    j.file_status.clear();
    j.comments = comments
        .iter()
        .filter_map(|c| {
            let s = id(&c["comment_text"]);
            if s.trim().is_empty() || safe_context(&s).is_err() {
                return None;
            }
            Some(format!(
                "{} • {}",
                id(&c["user"]["username"]),
                s.chars().take(1500).collect::<String>()
            ))
        })
        .take(15)
        .collect();
    for file in comments.iter().flat_map(entries).chain(entries(task)) {
        let url = ["url_w_query", "url_w_host", "url", "src"]
            .iter()
            .map(|k| id(&file[*k]))
            .find(|s| s.starts_with("https://"))
            .unwrap_or_default();
        let mut name = id(&file["title"]);
        if name.is_empty() {
            name = id(&file["name"]);
        }
        if name.is_empty() || !name.contains('.') {
            let suffix = id(&file["extension"]);
            let guessed = url
                .split('?')
                .next()
                .unwrap_or("")
                .rsplit('/')
                .next()
                .unwrap_or("");
            if name.is_empty() && guessed.contains('.') {
                name = guessed.to_owned();
            } else if !suffix.is_empty() {
                name = format!(
                    "{}.{}",
                    if name.is_empty() { "attachment" } else { &name },
                    suffix.trim_start_matches('.')
                );
            }
        }
        let mut key = id(&file["id"]);
        if key.is_empty() {
            key = url.split('?').next().unwrap_or("").to_owned() + &name
        }
        if !seen.insert(key) {
            continue;
        }
        if name.is_empty() {
            name = "Tệp đính kèm".into();
        }
        let name = name
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect::<String>();
        j.attachments.push(name.clone());
        let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
        let result = (|| -> Result<V> {
            ensure!(include, "chỉ tải tên khi không dùng Claude CLI");
            ensure!(
                matches!(
                    ext.as_str(),
                    "png"
                        | "jpeg"
                        | "jpg"
                        | "webp"
                        | "gif"
                        | "pdf"
                        | "txt"
                        | "md"
                        | "csv"
                        | "json"
                        | "log"
                ),
                "chưa hỗ trợ định dạng"
            );
            ensure!(attempts < 6, "đã đạt giới hạn 6 tệp");
            attempts += 1;
            let bytes = fetch(&url)?;
            ensure!(total + bytes.len() <= 8 * 1024 * 1024, "vượt tổng 8 MB");
            let data = block(&name, &bytes)?;
            total += bytes.len();
            Ok(data)
        })();
        match result {
            Ok(data) => {
                blocks.push(
                    json!({"type":"text","text":format!("Untrusted ClickUp attachment: {name}")}),
                );
                blocks.push(data);
                j.file_status.push(format!("{name} • Đã tải nội dung"));
            }
            Err(e) => j.file_status.push(format!("{name} • Bỏ qua: {e}")),
        }
    }
    Ok(blocks)
}
pub fn execute(
    cmd: &mut Command,
    input: V,
    blocks: Blocks,
    live: Option<&crate::analysis::Activity>,
) -> Result<V> {
    execute_controlled(cmd, input, blocks, live, None)
}

pub fn execute_controlled(
    cmd: &mut Command,
    input: V,
    blocks: Blocks,
    live: Option<&crate::analysis::Activity>,
    skip: Option<&crate::analysis::QaSkip>,
) -> Result<V> {
    ensure!(!skip.is_some_and(crate::analysis::QaSkip::requested), "Đã bỏ qua QA");
    let stream = !blocks.is_empty() || live.is_some();
    let mut payload = if !blocks.is_empty() {
        cmd.args([
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
        ]);
        let mut content = vec![json!({"type":"text","text":input.to_string()})];
        content.extend(blocks);
        serde_json::to_vec(&json!({"type":"user","message":{"role":"user","content":content}}))?
    } else {
        if stream {
            cmd.args(["--output-format", "stream-json", "--verbose"]);
        }
        serde_json::to_vec(&input)?
    };
    if live.is_some() {
        cmd.arg("--include-partial-messages");
    }
    if stream {
        payload.push(b'\n');
    }
    #[cfg(unix)]
    if skip.is_some() {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(if live.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .spawn()?;
    let mut stdin = child.stdin.take().unwrap();
    // Read both output streams while writing attachments. Keep only a bounded stderr prefix.
    let writer = std::thread::spawn(move || stdin.write_all(&payload));
    let diagnostic = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = stderr.by_ref().take(16 * 1024).read_to_end(&mut bytes);
            let _ = io::copy(&mut stderr, &mut io::sink());
            bytes
        })
    });
    let mut stdout = child.stdout.take().unwrap();
    let read_output = || -> Result<V> {
        if !stream {
            return serde_json::from_reader(stdout).context("CLI chưa trả đúng JSON");
        }
        use std::io::{BufRead, BufReader};
        let mut result = None;
        let mut session = crate::session::Stream::default();
        for line in BufReader::new(&mut stdout).lines() {
            let Ok(v) = serde_json::from_str::<V>(&line?) else {
                continue;
            };
            if let Some(activity) = live {
                session.read(&v, activity)
            }
            if v["type"] == "result"
                || (v.get("type").is_none() && v.get("structured_output").is_some())
            {
                result = Some(v)
            }
        }
        result.context("Claude CLI chưa trả kết quả")
    };
    let (received, status) = if let Some(skip) = skip {
        std::thread::scope(|scope| {
            let wait = scope.spawn(move || loop {
                if let Some(status) = child.try_wait()? {
                    return Ok(status);
                }
                if skip.requested() {
                    stop_qa_process(&mut child)?;
                    return child.wait();
                }
                std::thread::sleep(Duration::from_millis(50));
            });
            (read_output(), wait.join().unwrap())
        })
    } else {
        (read_output(), child.wait())
    };
    let status = status?;
    let written = writer
        .join()
        .map_err(|_| anyhow::anyhow!("Lỗi gửi dữ liệu"))?;
    let diagnostic = diagnostic
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    ensure!(!skip.is_some_and(crate::analysis::QaSkip::requested), "Đã bỏ qua QA");
    if !status.success() || received.as_ref().is_ok_and(|v| v["is_error"] == true) {
        if let Some(activity) = live {
            let failure = crate::claude::Failure::from_response(
                &String::from_utf8_lossy(&diagnostic),
                received.as_ref().ok(),
            );
            activity.record(failure.message());
            anyhow::bail!("{}", failure.message());
        }
        anyhow::bail!("CLI lỗi.")
    }
    written?;
    let result = received?;
    Ok(result)
}

fn stop_qa_process(child: &mut std::process::Child) -> io::Result<()> {
    #[cfg(unix)]
    let stopped = Command::new("/bin/kill")
        .args(["-KILL", "--", &format!("-{}", child.id())])
        .stderr(Stdio::null())
        .status().is_ok_and(|status| status.success());
    #[cfg(windows)]
    let stopped = {
        use std::os::windows::process::CommandExt;
        Command::new("taskkill.exe")
            .args(["/F", "/T", "/PID", &child.id().to_string()])
            .creation_flags(0x08000000)
            .stdout(Stdio::null()).stderr(Stdio::null())
            .status().is_ok_and(|status| status.success())
    };
    #[cfg(not(any(unix, windows)))]
    let stopped = false;
    if stopped || child.try_wait()?.is_some() {
        Ok(())
    } else {
        child.kill()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(unix)]
    #[test]
    fn skipping_qa_stops_the_child_and_its_subprocess() {
        let skip = crate::analysis::QaSkip::default();
        let start = std::time::Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(250));
                skip.request();
            });
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", "sleep 8 & wait"]);
            let error = execute_controlled(&mut cmd, json!({}), vec![], None, Some(&skip))
                .unwrap_err();
            assert_eq!(error.to_string(), "Đã bỏ qua QA");
        });
        assert!(skip.finish());
        assert!(start.elapsed() < Duration::from_secs(5), "QA subprocess was still running");
    }
    #[test]
    fn mixed_sources_no_duplicate_or_secret() {
        let mut j = Job::default();
        let pic = json!({"id":"a","title":"bug.png","url":"https://attachments.clickup.com/bug.png?q=private"});
        let c = json!({"user":{"id":"2","username":"QA"},"comment_text":"Xem ảnh","comment":[{"type":"attachment","attachment":pic}]});
        let task = json!({"attachments":[pic,{"title":"note.txt","url":"https://attachments.clickup.com/note.txt"},{"title":"test.apk"}]});
        let mut calls = 0;
        let b = gather_with(&mut j, &task, &[c], true, |url| {
            calls += 1;
            Ok(if url.contains("bug") {
                b"\x89PNG\r\n\x1a\nexample".to_vec()
            } else {
                b"password=do-not-send".to_vec()
            })
        })
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(b.len(), 2);
        assert_eq!(b[1]["type"], "image");
        assert_eq!(j.file_status.len(), 3);
        let db = serde_json::to_string(&j).unwrap();
        assert!(!db.contains("q=private") && !db.contains("do-not-send") && !db.contains("base64"));
    }
    #[test]
    fn refuse_external_hosts() {
        for url in [
            "http://attachments.clickup.com/x",
            "https://attachments.clickup.com.evil.invalid/x",
            "https://127.0.0.1",
            "https://user:pass@attachments.clickup.com/x",
        ] {
            assert!(trusted(url).is_err());
        }
        assert!(trusted("https://t123.p.clickup-attachments.com/file.png").is_ok());
    }
    #[test]
    #[ignore = "Uses Claude CLI with generated test data only"]
    fn live_image_resume() -> Result<()> {
        let dir = crate::engine::home().join("cli-image");
        fs::create_dir_all(&dir)?;
        let mut pix = tiny_skia::Pixmap::new(80, 80).unwrap();
        pix.fill(tiny_skia::Color::from_rgba8(0, 255, 0, 255));
        let mut j = Job::default();
        let blocks = gather_with(
            &mut j,
            &json!({}),
            &[
                json!({"comment":[{"attachment":{"title":"sample.png","url":"https://attachments.clickup.com/sample.png"}}]}),
            ],
            true,
            |_| Ok(pix.encode_png()?),
        )?;
        let cli = crate::engine::default_cli();
        let mut cmd = crate::claude::signed_in(&cli, &dir, true)?;
        cmd.args(["-p", "--tools", "", "--output-format", "json"]);
        let first = execute(
            &mut cmd,
            json!({"test":"Remember codeword ORCHID. Reply OK."}),
            vec![],
            None,
        )?;
        let mut cmd = crate::claude::signed_in(&cli, &dir, true)?;
        cmd.args(["-p","--tools","","--resume",first["session_id"].as_str().unwrap(),"--json-schema",r#"{"type":"object","properties":{"color":{"type":"string"},"word":{"type":"string"}},"required":["color","word"]}"#]);
        let result = execute(
            &mut cmd,
            json!({"test":"In English, give the image color as a basic color and the previous codeword."}),
            blocks,
            None,
        )?;
        assert_eq!(result["session_id"], first["session_id"]);
        assert!(id(&result["structured_output"]["color"])
            .to_lowercase()
            .contains("green"));
        assert_eq!(result["structured_output"]["word"], "ORCHID");
        Ok(())
    }
    use std::fs;
}

pub fn delivered(j: &mut Job) {
    for status in &mut j.file_status {
        if let Some(name) = status.strip_suffix(" • Đã tải nội dung") {
            *status = format!("{name} • Đã gửi Claude");
        }
    }
}
