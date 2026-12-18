use crate::{
    api::matches_project,
    engine::{git, work},
    model::Job,
};
use anyhow::{bail, ensure, Context, Result};
use reqwest::{
    blocking::{Client, RequestBuilder, Response},
    Url,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Publication {
    #[default]
    None,
    AwaitingClose,
    Pending,
    NoChanges,
    Ready(String),
    Merged(String),
    Failed(String),
}

static BITBUCKET_TOKEN: crate::credentials::SessionSecret =
    crate::credentials::SessionSecret::new();

fn bitbucket_vault() -> keyring::Result<keyring::Entry> {
    keyring::Entry::new("TaskBotTHS", "bitbucket-pullrequests")
}

pub fn save_bitbucket_token(token: &str) -> Result<()> {
    BITBUCKET_TOKEN.store(|| Ok(bitbucket_vault()?.set_password(token)?), token)
}

pub fn retry_bitbucket_credentials() {
    BITBUCKET_TOKEN.retry();
}

pub fn closed(task: &Value) -> bool {
    task["status"]["type"]
        .as_str()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("closed"))
}

pub fn approved(j: &Job, task: &Value) -> bool {
    closed(task)
        && crate::api::id(&task["id"]) == j.id
        && matches_project(task, &j.list)
        && task["description"].as_str().unwrap_or_default() == j.desc
        && (j.uploaded.is_empty()
            || j.verified_delivery_attachment == j.uploaded
            || (!j.cleanup_all_attachments && matches!(
                j.attachment_cleanup,
                crate::model::AttachmentCleanup::Verified | crate::model::AttachmentCleanup::Removed
            ))
            || task["attachments"].as_array().is_some_and(|rows| {
                rows.iter()
                    .any(|row| crate::api::id(&row["id"]) == j.uploaded)
            }))
}

fn checked_worktree(j: &Job) -> Result<PathBuf> {
    let dir = work(j);
    let project = j.cfg.as_ref().context("Thiếu cấu hình dự án")?;
    let branch = format!("ths/{}-{}", j.id, j.start);
    ensure!(
        j.start > 0 && git(&dir, &["branch", "--show-current"])? == branch,
        "Worktree không còn ở đúng nhánh task"
    );
    let common = |path: &Path| -> Result<PathBuf> {
        Ok(path
            .join(git(path, &["rev-parse", "--git-common-dir"])?.as_str())
            .canonicalize()?)
    };
    ensure!(
        common(&dir)? == common(Path::new(&project.repo))?,
        "Worktree không thuộc repo của task"
    );
    ensure!(
        git_command(&dir)
            .args(["ls-files", "-u"])
            .output()?
            .stdout
            .is_empty(),
        "Worktree còn xung đột Git"
    );
    for marker in [
        "MERGE_HEAD",
        "CHERRY_PICK_HEAD",
        "REVERT_HEAD",
        "rebase-apply",
        "rebase-merge",
        "sequencer",
    ] {
        let path = git(&dir, &["rev-parse", "--git-path", marker])?;
        ensure!(
            !dir.join(path).exists(),
            "Hãy hoàn tất thao tác Git đang dở trong worktree"
        );
    }
    Ok(dir)
}

fn git_command(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null());
    command
}

fn checked(output: Output, message: &str) -> Result<Output> {
    ensure!(output.status.success(), "{message}");
    Ok(output)
}

struct ScratchIndex(PathBuf);
impl Drop for ScratchIndex {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sensitive(path: &Path) -> bool {
    path.components().any(|part| {
        let name = part.as_os_str().to_string_lossy().to_ascii_lowercase();
        matches!(
            name.as_str(),
            "local.properties"
                | ".env"
                | ".netrc"
                | ".npmrc"
                | ".ssh"
                | ".aws"
                | "credentials.json"
                | "secrets.json"
                | "key.properties"
                | "keystore.properties"
        ) || (name.starts_with(".env.") && !matches!(name.as_str(), ".env.example" | ".env.sample"))
            || [".jks", ".keystore", ".p12", ".pfx", ".pem", ".key"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
    })
}

fn safe_untracked(path: &Path) -> bool {
    !sensitive(path)
        && path.components().all(|part| {
            let name = part.as_os_str().to_string_lossy().to_ascii_lowercase();
            !matches!(
                name.as_str(),
                "build" | ".gradle" | ".idea" | ".kotlin" | "node_modules" | "target" | ".ds_store"
            ) && ![".apk", ".aab", ".ipa"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        })
}

// Use an isolated index to compare the delivered source with the worktree, including new files.
fn tree(dir: &Path, output: &Path) -> Result<String> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let index = loop {
        let candidate = std::env::temp_dir().join(format!(
            "neuratask-pr-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::create_dir(&candidate) {
            Ok(()) => break ScratchIndex(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    };
    let command = || {
        let mut cmd = git_command(dir);
        cmd.env("GIT_INDEX_FILE", index.0.join("index"));
        cmd
    };
    let err = "Git không thể ghi nhận phiên bản mã nguồn của task";
    checked(command().args(["read-tree", "HEAD"]).output()?, err)?;
    let listed = checked(
        command()
            .args(["ls-files", "--others", "--exclude-standard", "-z"])
            .output()?,
        err,
    )?;
    checked(command().args(["add", "-u", "--", "."]).output()?, err)?;
    let mut files = Vec::new();
    for path in listed
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let name = std::str::from_utf8(path).context("Tên tệp mới không phải UTF-8")?;
        let path = Path::new(name);
        let generated = output
            .components()
            .any(|part| matches!(part, std::path::Component::Normal(_)))
            && path.starts_with(output);
        if !generated && safe_untracked(path) {
            ensure!(
                !name.ends_with('/'),
                "Kiểm tra repo Git lồng trong worktree trước khi tạo PR"
            );
            files.extend_from_slice(name.as_bytes());
            files.push(0);
        }
    }
    if !files.is_empty() {
        let mut child = command()
            .args([
                "--literal-pathspecs",
                "add",
                "--pathspec-from-file=-",
                "--pathspec-file-nul",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take().context(err)?.write_all(&files);
        checked(child.wait_with_output()?, err)?;
        input?;
    }
    let result = checked(command().args(["write-tree"]).output()?, err)?;
    Ok(String::from_utf8(result.stdout)?.trim().to_owned())
}

pub fn snapshot(j: &Job) -> Result<String> {
    let dir = checked_worktree(j)?;
    let output = j.cfg.as_ref().unwrap().output_folder();
    tree(&dir, Path::new(&output))
}

#[derive(Debug, PartialEq, Eq)]
struct Repository {
    host: String,
    owner: String,
    name: String,
    username: String,
}

impl Repository {
    fn parse(remote: &str) -> Result<Self> {
        let ssh = remote
            .strip_prefix("git@")
            .and_then(|value| value.split_once(':'));
        let url = if let Some((host, path)) = ssh {
            Url::parse(&format!("ssh://git@{host}/{path}"))?
        } else {
            Url::parse(remote)
                .map_err(|_| anyhow::anyhow!("Origin cần trỏ tới Bitbucket Cloud hoặc GitHub"))?
        };
        let host = url.host_str().unwrap_or_default();
        ensure!(
            matches!(host, "bitbucket.org" | "github.com")
                && matches!(url.scheme(), "https" | "ssh")
                && url.port().is_none()
                && url.query().is_none()
                && url.fragment().is_none(),
            "Tạo PR hỗ trợ origin trên Bitbucket Cloud hoặc GitHub"
        );
        let (owner, name) = url
            .path()
            .trim_end_matches('/')
            .trim_start_matches('/')
            .split_once('/')
            .context("Origin thiếu tên repo")?;
        let name = name.strip_suffix(".git").unwrap_or(name);
        ensure!(
            [owner, name].iter().all(|part| !part.is_empty()
                && !matches!(*part, "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))),
            "Tên workspace hoặc repo không hợp lệ"
        );
        Ok(Self {
            host: host.into(),
            owner: owner.into(),
            name: name.into(),
            username: if url.scheme() == "https" {
                url.username().into()
            } else {
                String::new()
            },
        })
    }

    fn bitbucket(&self) -> bool {
        self.host == "bitbucket.org"
    }

    fn credential(&self, dir: &Path) -> Result<String> {
        if self.bitbucket() {
            if let Ok(token) = BITBUCKET_TOKEN.get(|| {
                bitbucket_vault()
                    .and_then(|entry| entry.get_password())
                    .map_err(|_| "Chưa đọc được token Bitbucket từ kho bảo mật")
            }) {
                if !token.is_empty() {
                    return Ok(token);
                }
            }
        }
        let variables: &[&str] = if self.bitbucket() {
            &["NEURATASK_BITBUCKET_TOKEN"]
        } else {
            &["GH_TOKEN", "GITHUB_TOKEN"]
        };
        if let Some(token) = variables
            .iter()
            .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        {
            return Ok(token);
        }
        let mut child = git_command(dir)
            .args(["credential", "fill"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env("GIT_ASKPASS", "")
            .env("GCM_INTERACTIVE", "never")
            .spawn()?;
        let username = if self.username.is_empty() {
            String::new()
        } else {
            format!("{}@", self.username)
        };
        let input = child
            .stdin
            .take()
            .context("Không đọc được thông tin đăng nhập Git")?
            .write_all(
                format!(
                    "url=https://{username}{}/{}/{}.git\n\n",
                    self.host, self.owner, self.name
                )
                .as_bytes(),
            );
        let output = child.wait_with_output()?;
        input?;
        let output = checked(output, &format!("Chưa có token tạo PR cho {}", self.host))?;
        let credentials = String::from_utf8(output.stdout)?;
        Ok(credentials
            .lines()
            .find_map(|line| line.strip_prefix("password=").filter(|v| !v.is_empty()))
            .context("Git chưa lưu token tạo PR")?
            .to_owned())
    }

    fn endpoint(&self) -> String {
        if self.bitbucket() {
            format!(
                "https://api.bitbucket.org/2.0/repositories/{}/{}/pullrequests",
                self.owner, self.name
            )
        } else {
            format!(
                "https://api.github.com/repos/{}/{}/pulls",
                self.owner, self.name
            )
        }
    }

    fn lookup(&self, request: RequestBuilder, branch: &str, base: &str) -> RequestBuilder {
        if self.bitbucket() {
            request.query(&[("q", format!("source.branch.name = {} AND destination.branch.name = {} AND source.repository.full_name = {}",
                json!(branch), json!(base), json!(format!("{}/{}", self.owner, self.name)))), ("pagelen", "10".into())])
                .query(&[("state", "OPEN"), ("state", "MERGED")])
        } else {
            request.query(&[
                ("state", "all".to_owned()),
                ("head", format!("{}:{branch}", self.owner)),
                ("base", base.to_owned()),
                ("per_page", "10".to_owned()),
            ])
        }
    }

    fn body(&self, j: &Job, branch: &str, base: &str) -> Value {
        let title: String = format!(
            "[{}] {}",
            j.id,
            j.title.split_whitespace().collect::<Vec<_>>().join(" ")
        )
        .chars()
        .take(190)
        .collect();
        let description = format!("ClickUp: https://app.clickup.com/t/{}\n\nClickUp đã xác nhận Closed. PR chờ review và merge.", j.id);
        if self.bitbucket() {
            json!({"title": title, "description": description, "draft": true,
                "source": {"branch": {"name": branch}}, "destination": {"branch": {"name": base}}})
        } else {
            json!({"title": title, "body": description, "draft": true, "head": branch, "base": base})
        }
    }

    fn link(&self, value: &Value) -> Option<String> {
        let number = value[if self.bitbucket() { "id" } else { "number" }].as_u64()?;
        let route = if self.bitbucket() {
            "pull-requests"
        } else {
            "pull"
        };
        Some(format!(
            "https://{}/{}/{}/{route}/{number}",
            self.host, self.owner, self.name
        ))
    }
}

fn request(request: RequestBuilder) -> Result<Response> {
    request
        .send()
        .map_err(|_| anyhow::anyhow!("Không kết nối được dịch vụ tạo PR. Hãy thử lại."))
}

fn response(response: Response) -> Result<Value> {
    let status = response.status().as_u16();
    if matches!(status, 401 | 403 | 404) {
        bail!("Dịch vụ Git trả mã {status}. Kiểm tra token và quyền đọc/tạo PR trên repo.");
    }
    ensure!(
        response.status().is_success(),
        "Dịch vụ Git từ chối yêu cầu PR (mã {status})"
    );
    response
        .json()
        .context("Không đọc được phản hồi của dịch vụ tạo PR")
}

fn existing(
    repo: &Repository,
    request: RequestBuilder,
    branch: &str,
    base: &str,
) -> Result<Option<String>> {
    let result = response(self::request(repo.lookup(request, branch, base))?)?;
    let rows = (if repo.bitbucket() {
        &result["values"]
    } else {
        &result
    })
    .as_array()
    .context("Thiếu danh sách PR")?;
    for pr in rows {
        if repo.bitbucket() || pr["state"] == "open" || !pr["merged_at"].is_null() {
            return Ok(Some(repo.link(pr).context("PR thiếu mã định danh")?));
        }
    }
    Ok(None)
}

pub fn publish(j: &Job) -> Result<Publication> {
    ensure!(
        !j.review_tree.is_empty(),
        "Chưa lưu được phiên bản nguồn đã gửi tester. Cần kiểm tra worktree và PR thủ công."
    );
    let dir = checked_worktree(j)?;
    let project = j.cfg.as_ref().unwrap();
    let branch = format!("ths/{}-{}", j.id, j.start);
    let base = format!("refs/heads/{}", project.branch);
    let baseline = git(
        &dir,
        &[
            "rev-parse",
            "--verify",
            &format!("{}^{{tree}}", j.work_base),
        ],
    )?;
    let approved = tree(&dir, Path::new(&project.output_folder()))?;
    ensure!(
        approved == j.review_tree,
        "Mã nguồn đã đổi sau khi bàn giao tester. Khôi phục đúng phiên bản đã bàn giao để thử lại."
    );
    if approved == baseline {
        return Ok(Publication::NoChanges);
    }
    checked(
        git_command(&dir)
            .args(["check-ref-format", &base])
            .output()?,
        "Nhánh đích không hợp lệ",
    )?;
    let origin = git(&dir, &["remote", "get-url", "--all", "origin"])?;
    let push_url = git(&dir, &["remote", "get-url", "--push", "--all", "origin"])?;
    ensure!(
        origin.lines().count() == 1 && push_url.lines().count() == 1,
        "Origin cần có một URL fetch và một URL push"
    );
    let repo = Repository::parse(&origin)?;
    let push_repo = Repository::parse(&push_url)?;
    ensure!(
        (&repo.host, &repo.owner, &repo.name)
            == (&push_repo.host, &push_repo.owner, &push_repo.name),
        "Origin fetch và push trỏ đến hai repo khác nhau"
    );
    let token = repo.credential(&dir)?;
    let client = Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let endpoint = repo.endpoint();
    let get = || {
        client
            .get(&endpoint)
            .bearer_auth(&token)
            .header("User-Agent", "NeuraTask")
    };
    if let Some(url) = existing(&repo, get(), &branch, &project.branch)? {
        // If creation succeeded on an earlier attempt, reuse the PR for the published commit.
        if git(&dir, &["rev-parse", "HEAD^{tree}"])? == approved {
            let head = git(&dir, &["rev-parse", "HEAD"])?;
            let remote = git(
                &dir,
                &["ls-remote", "origin", &format!("refs/heads/{branch}")],
            )?;
            if remote.split_whitespace().next() == Some(head.as_str()) {
                return Ok(Publication::Ready(url));
            }
        }
    }
    if !push_reviewed_tree(j, &dir, &approved, &branch, &base)? {
        return Ok(Publication::NoChanges);
    }
    if let Some(url) = existing(&repo, get(), &branch, &project.branch)? {
        return Ok(Publication::Ready(url));
    }
    let created = request(
        client
            .post(&endpoint)
            .bearer_auth(&token)
            .header("User-Agent", "NeuraTask")
            .json(&repo.body(j, &branch, &project.branch)),
    )?;
    if !created.status().is_success() {
        if let Some(url) = existing(&repo, get(), &branch, &project.branch)? {
            return Ok(Publication::Ready(url));
        }
    }
    Ok(Publication::Ready(
        repo.link(&response(created)?)
            .context("PR thiếu mã định danh")?,
    ))
}

fn push_reviewed_tree(
    j: &Job,
    dir: &Path,
    approved: &str,
    branch: &str,
    base: &str,
) -> Result<bool> {
    checked(
        git_command(dir)
            .args(["fetch", "--no-tags", "origin", base])
            .output()?,
        "Không đọc được nhánh đích trên origin. Kiểm tra kết nối và quyền Git.",
    )?;
    let base_head = git(dir, &["rev-parse", "--verify", "FETCH_HEAD"])?;
    for head in [base_head.as_str(), "HEAD"] {
        checked(
            git_command(dir)
                .args(["merge-base", "--is-ancestor", &j.work_base, head])
                .output()?,
            "Nhánh task hoặc nhánh đích không còn chứa mốc lúc bắt đầu task",
        )?;
    }
    let ancestor = git(dir, &["merge-base", &base_head, "HEAD"])?;
    if approved == git(dir, &["rev-parse", &format!("{ancestor}^{{tree}}")])?
        || approved == git(dir, &["rev-parse", &format!("{base_head}^{{tree}}")])?
    {
        return Ok(false);
    }
    let output = j
        .cfg
        .as_ref()
        .context("Thiếu cấu hình dự án")?
        .output_folder();
    let changed = checked(
        git_command(dir)
            .args([
                "diff",
                "--name-only",
                "--diff-filter=AMRCT",
                "--no-renames",
                "-z",
                &j.work_base,
                approved,
            ])
            .output()?,
        "Không đọc được danh sách thay đổi trước khi push",
    )?;
    for path in changed
        .stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
    {
        let name = std::str::from_utf8(path).context("Tên tệp thay đổi không phải UTF-8")?;
        ensure!(
            !sensitive(Path::new(name)),
            "Nhánh task có thay đổi tệp cấu hình riêng hoặc khóa. Hãy kiểm tra trước khi push."
        );
    }
    let index = git(dir, &["write-tree"])?;
    let head_tree = git(dir, &["rev-parse", "HEAD^{tree}"])?;
    ensure!(
        index == head_tree || index == approved,
        "Git index có thay đổi được stage riêng. Kiểm tra trước khi thử lại."
    );
    ensure!(
        tree(dir, Path::new(&output))? == approved,
        "Mã nguồn đổi trong lúc chuẩn bị commit"
    );
    if head_tree != approved {
        git(dir, &["read-tree", &approved])?;
        checked(
            git_command(dir)
                .args(["commit", "-m", &format!("Complete ClickUp task {}", j.id)])
                .output()?,
            "Git không commit được. Kiểm tra user.name, user.email, chữ ký hoặc commit hook.",
        )?;
    }
    ensure!(
        git(dir, &["rev-parse", "HEAD^{tree}"])? == approved
            && tree(dir, Path::new(&output))? == approved,
        "Mã nguồn thay đổi trong lúc commit. Kiểm tra trước khi push."
    );
    let head = git(dir, &["rev-parse", "HEAD"])?;
    checked(
        git_command(dir)
            .args([
                "push",
                "--no-follow-tags",
                "--recurse-submodules=no",
                "origin",
                &format!("{head}:refs/heads/{branch}"),
            ])
            .output()?,
        "Không push được nhánh task. Kiểm tra quyền ghi hoặc cập nhật trên origin.",
    )?;
    Ok(true)
}

pub fn link_number(value: &str) -> Option<u64> {
    let url = Url::parse(value).ok()?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    let route = match url.host_str() {
        Some("github.com") => "pull",
        Some("bitbucket.org") => "pull-requests",
        _ => return None,
    };
    let path: Vec<_> = url.path_segments().into_iter().flatten().collect();
    match path.as_slice() {
        [owner, repo, kind, number] if !owner.is_empty() && !repo.is_empty() && *kind == route =>
            number.parse::<u64>().ok(),
        _ => None,
    }
}

pub fn valid_link(value: &str) -> bool {
    link_number(value).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{engine::home, model::Project};

    #[test]
    fn publishes_only_the_reviewed_tree_and_reuses_the_commit() -> Result<()> {
        let root = home().join("fixture-pr");
        fs::create_dir_all(&root)?;
        let _cleanup = ScratchIndex(root.clone());
        let repo = root.join("source");
        fs::create_dir(&repo)?;
        git(&repo, &["init", "-b", "develop"])?;
        git(&repo, &["config", "user.name", "Fixture"])?;
        git(&repo, &["config", "user.email", "fixture@example.invalid"])?;
        git(&repo, &["config", "commit.gpgsign", "false"])?;
        fs::write(repo.join("app.rs"), "original")?;
        git(&repo, &["add", "app.rs"])?;
        git(&repo, &["commit", "-m", "Initial source"])?;
        git(&root, &["init", "--bare", "origin.git"])?;
        let origin = root.join("origin.git");
        git(
            &repo,
            &["remote", "add", "origin", origin.to_str().unwrap()],
        )?;
        git(&repo, &["push", "origin", "develop"])?;
        let initial = git(&repo, &["rev-parse", "HEAD"])?;
        let mut job = Job {
            id: "fixturepr".into(),
            start: 1,
            work_base: initial.clone(),
            cfg: Some(Project {
                repo: repo.display().to_string(),
                branch: "develop".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        let dir = work(&job);
        fs::create_dir_all(dir.parent().unwrap())?;
        let branch = "ths/fixturepr-1";
        git(
            &repo,
            &["worktree", "add", "-b", branch, dir.to_str().unwrap()],
        )?;
        let _cleanup_work = ScratchIndex(dir.clone());
        fs::create_dir(dir.join("build"))?;
        fs::write(dir.join("build/tmp.class"), "build output")?;
        fs::write(dir.join(".env"), "fixture placeholder")?;
        job.review_tree = snapshot(&job)?;
        assert_eq!(publish(&job)?, Publication::NoChanges);
        assert!(git(&origin, &["branch", "--list", branch])?.is_empty());
        fs::write(dir.join("app.rs"), "modified after prior snapshot")?;
        assert!(publish(&job).unwrap_err().to_string().contains("bàn giao"));
        fs::write(dir.join("new file.rs"), "new source")?;
        job.review_tree = snapshot(&job)?;
        let base = "refs/heads/develop";
        assert!(push_reviewed_tree(
            &job,
            &dir,
            &job.review_tree,
            branch,
            base
        )?);
        let head = git(&dir, &["rev-parse", "HEAD"])?;
        assert_eq!(git(&origin, &["rev-parse", branch])?, head);
        assert_eq!(git(&origin, &["rev-parse", base])?, initial);
        assert_eq!(
            git(&origin, &["ls-tree", "-r", "--name-only", branch])?,
            "app.rs\nnew file.rs"
        );
        assert!(push_reviewed_tree(
            &job,
            &dir,
            &job.review_tree,
            branch,
            base
        )?);
        assert_eq!(git(&dir, &["rev-parse", "HEAD"])?, head);
        git(&dir, &["switch", "--detach"])?;
        assert!(snapshot(&job).is_err());
        Ok(())
    }

    #[test]
    fn bitbucket_request_uses_task_head_and_project_base() -> Result<()> {
        let repo = Repository::parse("https://fixture@bitbucket.org/team/mobile.git")?;
        let job = Job {
            id: "abc".into(),
            title: "Kiểm tra APK".into(),
            ..Default::default()
        };
        let body = repo.body(&job, "ths/abc-1", "develop");
        assert_eq!(body["source"]["branch"]["name"], "ths/abc-1");
        assert_eq!(body["destination"]["branch"]["name"], "develop");
        assert_eq!(body["draft"], true);
        assert_eq!(
            repo.endpoint(),
            "https://api.bitbucket.org/2.0/repositories/team/mobile/pullrequests"
        );
        let query = repo
            .lookup(Client::new().get(repo.endpoint()), "ths/abc-1", "develop")
            .build()?;
        assert!(query.url().query_pairs().any(|(key, value)| key == "q"
            && value.contains("ths/abc-1")
            && value.contains("develop")));
        assert_eq!(
            query
                .url()
                .query_pairs()
                .filter(|(key, _)| key == "state")
                .count(),
            2
        );
        assert!(valid_link(&repo.link(&json!({"id":33})).unwrap()));
        assert!(!valid_link(
            "https://bitbucket.org@outside.example/team/mobile/pull-requests/33"
        ));
        Ok(())
    }
}
