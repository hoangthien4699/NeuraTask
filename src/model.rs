use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}
pub fn hash(s: &str) -> String {
    format!(
        "{:x}",
        Sha256::digest(s.replace("\r\n", "\n").trim().as_bytes())
    )
}
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Project {
    pub agents: crate::agents::Settings,
    pub roles: Vec<String>,
    pub pending_roles: Vec<String>,
    pub test_guide: String,
    pub qa_from_dev: bool,
    pub runner: String,
    pub runner_hash: String,
    pub auto_reply: bool,
    pub android_auto: bool,
    pub android_device: String,
    pub android_devices: String,
    pub adb_path: String,
    pub kind: String,
    pub delivery_script: String,
    pub local_api_url: String,
    pub environments: Vec<crate::environment::Profile>,
    pub active_environment: String,
    pub ai: bool,
    pub id: String,
    pub repo: String,
    pub md: String,
    pub branch: String,
    pub agent: String,
    pub tester: String,
    pub active: String,
    pub done: String,
    pub apk_dir: String,
    pub apk: String,
}
impl Project {
    pub fn environment(&self) -> Option<&crate::environment::Profile> {
        self.environments.iter().find(|profile| profile.id == self.active_environment)
    }

    pub fn qa_local_url(&self) -> &str {
        self.environment().map(|profile| profile.health_url.trim()).filter(|url| !url.is_empty())
            .unwrap_or_else(|| self.local_api_url.trim())
    }

    pub fn agent_tests(&self) -> bool {
        self.runner.is_empty() && (!self.pending_roles.is_empty() || !self.test_guide.trim().is_empty())
    }

    pub fn register_role(&mut self, role: String) {
        let roles = if self.runner.is_empty() {
            &mut self.pending_roles
        } else {
            &mut self.roles
        };
        if !roles.contains(&role) {
            roles.push(role);
        }
    }

    pub fn context(&self) -> Result<String> {
        // New links let the agent inspect documentation inside its isolated worktree.
        if self.md.is_empty() {
            return Ok(String::new());
        }
        let raw = fs::read_to_string(&self.md)?;
        safe_context(&raw)?;
        Ok(raw)
    }
    pub fn validate(&self) -> Result<()> {
        safe_context(&self.test_guide)?;
        if !self.roles.is_empty() || !self.runner.is_empty() {
            let r = Path::new(&self.runner);
            ensure!(
                r.is_absolute()
                    && r.is_file()
                    && !r
                        .canonicalize()?
                        .starts_with(Path::new(&self.repo).canonicalize()?),
                "Chọn bộ test tin cậy bên ngoài kho Git"
            );
        }
        ensure!(
            valid_key(&self.id),
            "ID liên kết ClickUp không hợp lệ."
        );
        ensure!(
            Path::new(&self.repo).join(".git").exists(),
            "Chọn thư mục gốc Git"
        );
        crate::android::validate(self)?;
        crate::local_delivery::validate(self)?;
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
pub enum Phase {
    #[default]
    Link,
    Analyze,
    Info,
    Ready,
    Start,
    Run,
    AwaitChecks,
    Audit,
    AwaitEnvironment,
    Check,
    CheckFailed,
    Tech,
    Question,
    Wait,
    Roles,
    Review,
    Build,
    Upload,
    Tester,
    Close,
    Done,
}
use Phase::*;
impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Link => "Chưa liên kết",
            Analyze => "Chờ phân tích",
            Info => "Cần bổ sung",
            Ready => "Sẵn sàng",
            Start => "Chuẩn bị",
            Audit => "Agent review",
            AwaitEnvironment => "Review đạt · Chờ chuẩn bị kiểm thử",
            Check => "Agent kiểm thử",
            Run => "Đang thực thi",
            AwaitChecks => "Lập trình xong · Chờ Review và QA",
            CheckFailed => "Review hoặc QA chưa đạt",
            Tech => "Chờ kỹ thuật",
            Question => "Duyệt câu hỏi",
            Wait => "Chờ tester",
            Roles => "Kiểm thử theo vai trò",
            Review => "Chờ kiểm tra",
            Build => "Build APK",
            Upload => "Gửi APK",
            Tester => "Chờ tester xác nhận",
            Close => "Đang đóng",
            Done => "Đã xong",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaFile {
    pub id: String,
    pub name: String,
}
impl QaFile {
    pub fn is_markdown(&self) -> bool {
        self.name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"))
    }
}
impl std::fmt::Display for QaFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QaSource {
    pub file: QaFile,
    pub digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TestCase {
    pub steps: String,
    pub expected: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttachmentCleanup {
    #[default]
    None,
    Pending,
    Verified,
    Removed,
    AlreadyAbsent,
}

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct Job {
    pub qa_device: String,
    pub workflow: Workflow,
    pub task_tester: String,
    pub passed: Vec<String>,
    pub qa_blocked: bool,
    pub qa_scenario: String,
    pub qa_files: Vec<QaFile>,
    pub qa_attachment: String,
    pub qa_source: Option<QaSource>,
    pub qa_cases: Vec<TestCase>,
    pub qa_question: String,
    pub blocked_stage: Option<Phase>,
    pub work_base: String,
    pub qa_environment_tree: String,
    pub review_tree: String,
    pub publication: crate::pull_requests::Publication,
    pub qa_delivery_status: String,
    pub verified_reply: bool,
    pub session: String,
    // Transient completion marker. Loading saved jobs must not replay notifications.
    #[serde(skip)]
    pub analysis_revision: Option<u64>,
    pub analysis_session: String,
    pub analysis_scope: String,
    pub business_rules_checked: bool,
    pub analysis_completed: bool,
    pub analysis_already_implemented: bool,
    pub digest: String,
    pub inactive: bool,
    pub clickup_listed: Option<bool>,
    pub created_at: Option<u64>,
    pub updated: String,
    pub deadline: u64,
    pub original_estimate: u64,
    pub creator: String,
    pub watchers: Vec<String>,
    pub attachments: Vec<String>,
    pub file_status: Vec<String>,
    pub comments: Vec<String>,
    pub keys: Vec<String>,
    pub owner: String,
    pub context_hash: String,
    pub id: String,
    pub title: String,
    pub list: String,
    pub group_name: String,
    pub name: String,
    pub desc: String,
    pub remote: String,
    pub remote_color: String,
    pub note: String,
    pub report: String,
    pub implementation_plan: String,
    pub tester_brief: String,
    pub phase: Phase,
    pub cfg: Option<Project>,
    pub start: u64,
    pub estimate: u64,
    pub answer: String,
    pub output: String,
    pub question: String,
    pub inquiry: Inquiry,
    pub uploaded: String,
    pub attachment_cleanup: AttachmentCleanup,
    pub attachment_cleanup_error: String,
    pub verified_delivery_attachment: String,
    pub cleanup_all_attachments: bool,
    pub upload_zip: bool,
    pub delivery_stem: String,
    pub error: String,
    pub log: Vec<String>,
    pub revision: u64,
    pub pending: String,
}
impl Job {
    pub fn already_implemented(&self) -> bool {
        self.phase == Ready && self.analysis_already_implemented
    }

    pub fn analysis_button_label(&self) -> &'static str {
        if self.analysis_completed || !self.report.trim().is_empty() || !self.analysis_session.is_empty() {
            "Phân tích lại"
        } else {
            "Phân tích"
        }
    }

    pub fn listed_on_clickup(&self) -> bool {
        self.clickup_listed
            .unwrap_or(!self.inactive && !matches!(self.phase, Done | Close))
    }

    pub fn step(&mut self, p: Phase) {
        if p != Tech {
            self.blocked_stage = None;
        }
        self.phase = p;
        if p != Ready {
            self.analysis_already_implemented = false;
        }
        self.log.push(format!(
            "{} · {}",
            chrono::Local::now().format("%d/%m %H:%M:%S"),
            p.label()
        ));
        self.revision += 1;
    }
    pub fn start(&mut self, p: Project, at: u64) -> Result<()> {
        ensure!(self.phase == Ready && self.start == 0, "Phiên đã thay đổi");
        self.start = at;
        self.cfg = Some(p);
        self.step(Start);
        Ok(())
    }
    pub fn finish(&mut self) -> Result<()> {
        ensure!(self.phase == Review, "Chưa được duyệt");
        let p = self.cfg.as_ref().unwrap();
        if p.android() {
            self.qa_delivery_status = self.workflow.apk_delivery_status().unwrap_or(&p.active).to_owned();
            ensure!(
                !p.device_testing() || !self.qa_delivery_status.is_empty(),
                "Thiếu trạng thái ClickUp của task"
            );
        }
        self.estimate = now().saturating_sub(self.start).max(60000);
        self.step(if p.android() { Build } else { Close });
        Ok(())
    }
    pub fn can_edit_qa_scenario(&self) -> bool {
        !self.inactive && self.pending.is_empty()
            && !matches!(self.phase, Build | Upload | Tester | Close | Done)
    }

    pub fn can_skip_qa(&self) -> bool {
        !self.inactive && self.start > 0
            && (matches!(self.phase, Check | CheckFailed)
                || self.phase == Question && !self.qa_question.is_empty() && self.pending.is_empty()
                || self.phase == Tech && (self.qa_blocked || matches!(self.blocked_stage, Some(Audit | Check)))
                || matches!(self.phase, Audit | Roles) && !self.error.is_empty())
            && self.cfg.as_ref().is_some_and(Project::android)
    }

    pub fn skip_qa(&mut self) -> Result<()> {
        ensure!(self.can_skip_qa(), "Task không ở bước QA Android");
        let p = self.cfg.as_ref().unwrap();
        self.qa_delivery_status = self.workflow.apk_delivery_status().unwrap_or(&p.active).to_owned();
        ensure!(!self.qa_delivery_status.is_empty(), "Thiếu trạng thái ClickUp của task");
        self.qa_blocked = false;
        self.passed.clear();
        self.error.clear();
        self.estimate = now().saturating_sub(self.start).max(60000);
        self.log.push("Người dùng xác nhận build và gửi APK khi Review hoặc QA chưa đạt.".into());
        self.step(Build);
        Ok(())
    }
    fn finish_analysis(&mut self, ready: bool) {
        self.step(if ready { Ready } else { Info });
        self.analysis_completed = true;
        self.analysis_revision = Some(self.revision);
    }

    pub fn analyze(&mut self, p: &Project) -> Result<()> {
        self.analyze_using(p, None)
    }
    pub fn analyze_using(&mut self, p: &Project, api: Option<&crate::api::Api>) -> Result<()> {
        ensure!(
            matches!(self.phase, Link | Analyze | Ready | Info),
            "Đã bắt đầu"
        );
        let mut live = crate::analysis::Activity::new(&self.id);
        let blocks = if !self.owner.is_empty() {
            live.change("Đang tải trao đổi và tệp từ ClickUp");
            let owned;
            let api = match api {
                Some(v) => v,
                None => {
                    owned = crate::api::Api::new()?;
                    &owned
                }
            };
            api.evidence(self, p.ai)?
        } else {
            vec![]
        };
        live.detail = format!(
            "{} bình luận · {} tệp đã tải",
            self.comments.len(),
            blocks.len() / 2
        );
        live.change("Đang đọc ngữ cảnh dự án");
        let context = p.context()?;
        self.context_hash = hash(&context);
        if self.analysis_scope != crate::analysis::scope(self, p) {
            self.analysis_session.clear();
            self.analysis_scope.clear();
        }
        self.tester_brief.clear();
        self.implementation_plan.clear();
        self.analysis_already_implemented = false;
        if p.ai {
            let (ready, report, brief, already_implemented) =
                crate::analysis::inspect(self, p, &context, &mut live, blocks)?;
            self.report = report;
            self.tester_brief = brief;
            self.business_rules_checked = ready;
            crate::evidence::delivered(self);
            self.finish_analysis(ready);
            self.analysis_already_implemented = already_implemented;
            self.log.push(format!("Phân tích với Claude • {}", live.elapsed()));
            return Ok(());
        }

        // Keyword matching is only used by the offline report.
        if !self.analysis_session.is_empty() {
            self.business_rules_checked = false;
            self.report = "Chọn Phân tích với CLI để kiểm tra lại các quy tắc nghiệp vụ đã phân tích bằng Claude.".into();
            self.finish_analysis(false);
            return Ok(());
        }
        live.change("Đang quét mã nguồn");
        let request = format!(
            "{} {} {} {}",
            self.title,
            self.desc,
            self.note,
            self.comments.join(" ")
        );
        let words: Vec<_> = request
            .split_whitespace()
            .filter(|w| w.chars().count() >= 4)
            .take(40)
            .map(str::to_lowercase)
            .collect();
        let root = Path::new(&p.repo);
        let mut stack = vec![root.to_owned()];
        let mut hits = vec![];
        let mut count = 0;
        while let Some(dir) = stack.pop() {
            for f in fs::read_dir(dir)? {
                let f = f?;
                let path = f.path();
                let ty = f.file_type()?;
                if f.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                if ty.is_dir() {
                    if !matches!(
                        f.file_name().to_str(),
                        Some("target" | "node_modules" | "build" | "vendor" | "dist")
                    ) {
                        stack.push(path)
                    }
                    continue;
                }
                if !ty.is_file()
                    || !matches!(
                        path.extension().and_then(|s| s.to_str()),
                        Some(
                            "rs" | "js"
                                | "ts"
                                | "tsx"
                                | "jsx"
                                | "kt"
                                | "java"
                                | "dart"
                                | "py"
                                | "php"
                                | "swift"
                                | "go"
                                | "cs"
                                | "vue"
                                | "html"
                                | "css"
                                | "xml"
                                | "cpp"
                                | "rb"
                        )
                    )
                    || f.metadata()?.len() > 500000
                {
                    continue;
                }
                if let Ok(body) = fs::read_to_string(&path) {
                    count += 1;
                    if count % 200 == 0 {
                        live.files = count;
                        live.matches = hits.len();
                        live.send();
                    }
                    let body = body.to_lowercase();
                    let score = words.iter().filter(|s| body.contains(*s)).count();
                    if score > 0 {
                        hits.push((score, path.strip_prefix(root)?.display().to_string()))
                    }
                }
            }
        }
        live.files = count;
        live.matches = hits.len();
        live.change("Đang đối chiếu các tệp liên quan");
        hits.sort_by(|a, b| b.cmp(a));
        // A new feature may have no keyword matches.
        let ready = !self.desc.trim().is_empty()
            || !self.note.trim().is_empty()
            || !self.comments.is_empty()
            || !blocks.is_empty()
            || self.title.split_whitespace().count() >= 2;
        self.report = format!(
            "### Đã đọc {count} tệp\n\n{}\n\n{}",
            hits.iter()
                .take(6)
                .map(|(_, s)| format!("- `{s}`"))
                .collect::<Vec<_>>()
                .join("\n"),
            if ready {
                "Kiểm tra phạm vi trước khi chạy. Agent sẽ đọc mã và tài liệu trong Git."
            } else {
                "Bạn muốn thay đổi hành vi nào?"
            }
        );
        if ready {
            self.implementation_plan = [
                "1. Đối chiếu yêu cầu với luồng hiện tại và đọc các tệp liên quan đã liệt kê.",
                "2. Chỉnh đúng chức năng và vai trò trong phạm vi task. Nêu phần còn mơ hồ nếu không xác định được từ mã nguồn.",
                "3. Ghi lại tệp và hành vi đã sửa để Review & QA đối chiếu với kịch bản đính kèm.",
            ].join("\n");
            self.report.push_str(&format!("\n\n### Kế hoạch triển khai sơ bộ\n\n{}", self.implementation_plan));
        }
        if !p.roles.is_empty() {
            self.report += &format!("\nVai trò cần kiểm tra • {}", p.roles.join(", "));
        }
        self.finish_analysis(ready);
        self.log.push(format!(
            "Phân tích • {} • {} tệp đã đọc • {} tệp khớp",
            live.elapsed(),
            live.files,
            live.matches
        ));
        Ok(())
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Data {
    pub agents: crate::agents::Settings,
    #[serde(skip)]
    pub choices: Vec<Workspace>,
    pub workspace_name: String,
    pub synced: u64,
    pub team: String,
    pub me: String,
    pub projects: Vec<Project>,
    pub jobs: Vec<Job>,
}

pub fn safe_context(raw: &str) -> Result<()> {
    let lower = raw.to_lowercase();
    ensure!(!["password","passwd","mật khẩu","mat khau","api_key","api key","access_token","secret=","bearer ","private key","pk_"].iter().any(|term|lower.contains(term)),"Tệp .md có dấu hiệu chứa thông tin đăng nhập. Chỉ ghi tên vai trò và tham chiếu kho bí mật.");
    Ok(())
}

pub fn is_clickup_list_id(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|c| c.is_ascii_digit())
}

pub fn valid_key(key: &str) -> bool {
    match key.split(':').collect::<Vec<_>>().as_slice() {
        [n] | ["space" | "folder", n] => is_clickup_list_id(n),
        ["field", k, v] => !k.is_empty() && !v.is_empty(),
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}
impl std::fmt::Display for Workspace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} · {}", self.name, self.id)
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct Workflow {
    pub active: Vec<String>,
    pub done: Vec<String>,
    #[serde(default)]
    pub non_closed_done: Vec<String>,
}
impl Workflow {
    pub(crate) fn apk_delivery_status(&self) -> Option<&str> {
        for name in ["complete", "completed", "hoàn thành", "hoàn tất"] {
            if let Some(status) = self.active.iter().chain(&self.non_closed_done)
                .find(|status| status.trim().eq_ignore_ascii_case(name)) {
                return Some(status);
            }
        }
        self.testing_status().filter(|status| !status.trim().eq_ignore_ascii_case("in review"))
    }


    pub(crate) fn testing_status(&self) -> Option<&str> {
        [
            &["testing", "qa", "đang kiểm thử"][..],
            &["ready for qa", "ready for testing", "chờ kiểm thử"],
            &["in review"],
        ]
        .into_iter()
        .find_map(|aliases| {
            let mut matches = self.active.iter().filter(|status| {
                aliases.contains(&status.trim().to_lowercase().as_str())
            });
            let status = matches.next()?;
            matches.next().is_none().then_some(status.as_str())
        })
    }
}
#[derive(Default, Clone, Debug)]
pub struct TaskOptions {
    pub device: Option<String>,
    pub active: String,
    pub done: String,
    pub tester: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Inquiry {
    pub tag: String,
    pub tester: String,
    pub thread: String,
    pub reply: String,
}
