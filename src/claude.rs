use anyhow::{ensure, Context, Result};
use std::{
    path::Path,
    process::{Command, Stdio},
};

const LAUNCH_ERROR: &str = "Không mở được Claude CLI.";
const AUTH_ERROR: &str = "Claude CLI cần đăng nhập Claude.ai.";
const LIMIT_ERROR: &str = "Claude CLI đã chạm giới hạn sử dụng.";
const NETWORK_ERROR: &str = "Claude CLI gặp lỗi kết nối.";
const ATTACHMENT_ERROR: &str = "Claude CLI không chấp nhận tệp đính kèm.";
const UNKNOWN_ERROR: &str = "Claude CLI chưa hoàn tất yêu cầu.";

#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    Launch,
    Auth,
    Limit,
    Network,
    Attachment,
    Unknown,
}

impl Failure {
    pub fn from_saved(message: &str) -> Option<Self> {
        // Recognize messages saved before this release as well.
        [
            (LAUNCH_ERROR, Self::Launch),
            ("Phân tích AI chỉ hỗ trợ Claude CLI", Self::Launch),
            (AUTH_ERROR, Self::Auth),
            ("Claude CLI chưa dùng phiên Claude.ai", Self::Auth),
            (LIMIT_ERROR, Self::Limit),
            (NETWORK_ERROR, Self::Network),
            (ATTACHMENT_ERROR, Self::Attachment),
            (UNKNOWN_ERROR, Self::Unknown),
            ("CLI lỗi.", Self::Unknown),
            ("Claude CLI chưa trả kết quả", Self::Unknown),
        ]
        .into_iter()
        .find_map(|(prefix, failure)| message.starts_with(prefix).then_some(failure))
    }

    pub fn from_response(stderr: &str, result: Option<&serde_json::Value>) -> Self {
        // Classify common CLI messages without retaining provider text, URLs or tokens.
        let mut error = stderr.to_ascii_lowercase();
        if let Some(result) = result.filter(|v| v["is_error"] == true) {
            for message in result["result"].as_str().into_iter().chain(
                result["errors"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str()),
            ) {
                error.push('\n');
                error.push_str(&message.to_ascii_lowercase());
            }
        }
        let has = |phrases: &[&str]| phrases.iter().any(|phrase| error.contains(phrase));
        if has(&[
            "not logged in",
            "please run /login",
            "authentication_error",
            "oauth token has expired",
        ]) {
            Self::Auth
        } else if has(&[
            "rate_limit_error",
            "rate limit exceeded",
            "hit your limit",
            "usage limit reached",
        ]) {
            Self::Limit
        } else if has(&[
            "econnreset",
            "econnrefused",
            "enotfound",
            "unable to connect",
            "connection timed out",
        ]) {
            Self::Network
        } else if has(&[
            "invalid image data",
            "invalid pdf",
            "image exceeds",
            "unsupported image type",
        ]) {
            Self::Attachment
        } else {
            Self::Unknown
        }
    }

    pub fn message(&self) -> &'static str {
        match self {
            Self::Launch => LAUNCH_ERROR,
            Self::Auth => AUTH_ERROR,
            Self::Limit => LIMIT_ERROR,
            Self::Network => NETWORK_ERROR,
            Self::Attachment => ATTACHMENT_ERROR,
            Self::Unknown => UNKNOWN_ERROR,
        }
    }
}

fn cli(path: &str, dir: &Path, analysis: bool) -> Command {
    let mut cmd = Command::new(path);
    cmd.current_dir(dir);
    // Scope overrides to this subprocess. Never read, log or store credentials.
    for key in [
        "ANTHROPIC_API_KEY",
        "ANTHROPIC_AUTH_TOKEN",
        "ANTHROPIC_BASE_URL",
        "CLAUDE_CODE_USE_BEDROCK",
        "CLAUDE_CODE_USE_VERTEX",
        "CLAUDE_CODE_USE_FOUNDRY",
        "CLAUDE_CODE_USE_GATEWAY",
        "CLAUDE_CODE_SIMPLE",
    ] {
        cmd.env_remove(key);
    }
    if analysis {
        cmd.arg("--safe-mode");
    }
    cmd
}

pub fn signed_in(path: &str, dir: &Path, analysis: bool) -> Result<Command> {
    let output = cli(path, dir, analysis)
        .args(["auth", "status", "--json"])
        .stdin(Stdio::null())
        .output()
        .context(LAUNCH_ERROR)?;
    let status: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    ensure!(
        output.status.success()
            && status["loggedIn"] == true
            && status["authMethod"] == "claude.ai"
            && status["apiProvider"] == "firstParty",
        AUTH_ERROR
    );
    Ok(cli(path, dir, analysis))
}

#[test]
fn subprocess_settings() {
    for analysis in [false, true] {
        let cmd = cli("claude", Path::new("."), analysis);
        assert!(cmd
            .get_envs()
            .any(|(k, v)| k == "ANTHROPIC_API_KEY" && v.is_none()));
        assert!(!cmd.get_args().any(|a| a == "--bare"));
        assert_eq!(cmd.get_args().any(|a| a == "--safe-mode"), analysis);
    }
}

#[test]
#[ignore = "Uses the installed Claude CLI, without sending prompts"]
fn installed_session() {
    for analysis in [false, true] {
        let _ = signed_in(
            &crate::engine::default_cli(),
            &std::env::temp_dir(),
            analysis,
        )
        .unwrap();
    }
}

#[test]
fn recognizes_saved_and_reported_failures() {
    assert_eq!(
        Failure::from_saved("CLI lỗi. Kiểm tra kết nối, hạn mức hoặc tệp đính kèm."),
        Some(Failure::Unknown)
    );
    assert_eq!(
        Failure::from_response("request failed: ECONNRESET", None),
        Failure::Network
    );
    let limit = serde_json::json!({"is_error":true,"errors":["rate_limit_error"]});
    assert_eq!(Failure::from_response("", Some(&limit)), Failure::Limit);
    let report = serde_json::json!({"is_error":false,"result":"not logged in"});
    assert_eq!(Failure::from_response("", Some(&report)), Failure::Unknown);
}
