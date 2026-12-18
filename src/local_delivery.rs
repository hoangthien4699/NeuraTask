use crate::model::Project;
use anyhow::{ensure, Context, Result};
use reqwest::Url;
use std::{
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

impl Project {
    pub fn backend(&self) -> bool { self.kind == "backend" }

    pub fn web(&self) -> bool { self.kind == "web" }

    pub fn prepares_qa_environment(&self) -> bool { self.backend() || self.web() }
}

fn script(root: &Path, relative: &str) -> Result<PathBuf> {
    let path = Path::new(relative.trim());
    ensure!(!path.as_os_str().is_empty() && path.components().all(|part|
        matches!(part, Component::Normal(name) if name != ".git")),
        "Chọn đường dẫn script tương đối bên trong kho Git.");
    let root = root.canonicalize()?;
    let path = root.join(path).canonicalize().context("Không tìm thấy script trong dự án.")?;
    ensure!(path.is_file(), "Script phải là tệp.");
    ensure!(matches!(path.extension().and_then(|ext| ext.to_str()), Some("sh" | "ps1")),
        "Dùng script .sh hoặc .ps1.");
    Ok(Path::new(".").join(path.strip_prefix(&root).context("Script phải nằm trong dự án.")?))
}

pub(crate) fn local_url(value: &str) -> Result<Url> {
    let url = Url::parse(value.trim()).context("Nhập URL kiểm tra backend local.")?;
    let loopback = url.host_str().is_some_and(|host| host == "localhost"
        || host.trim_matches(['[', ']']).parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback()));
    ensure!(loopback && matches!(url.scheme(), "http" | "https")
        && url.username().is_empty() && url.password().is_none()
        && url.query().is_none() && url.fragment().is_none(),
        "URL chỉ dùng HTTP(S) trên localhost hoặc địa chỉ loopback, không kèm thông tin đăng nhập.");
    Ok(url)
}

pub fn validate(project: &Project) -> Result<()> {
    if project.prepares_qa_environment() && !project.delivery_script.trim().is_empty() {
        script(Path::new(&project.repo), &project.delivery_script)?;
    }
    if project.backend() && !project.qa_local_url().is_empty() {
        local_url(project.qa_local_url())?;
    }
    Ok(())
}

fn powershell() -> &'static str {
    if cfg!(windows) && !std::env::var_os("PATH").into_iter()
        .flat_map(|path| std::env::split_paths(&path).collect::<Vec<_>>())
        .any(|path| path.join("pwsh.exe").is_file())
    {
        "powershell.exe"
    } else {
        "pwsh"
    }
}

pub fn prepare(project: &Project, worktree: &Path) -> Result<()> {
    let health_url = project.backend().then(|| local_url(project.qa_local_url())).transpose()?;
    let script = script(worktree, &project.delivery_script)?;
    let powershell = script.extension().is_some_and(|ext| ext == "ps1");
    let mut command = if powershell {
        let mut program = Command::new(self::powershell());
        program.args(["-NoProfile", "-NonInteractive", "-File"]);
        program
    } else {
        Command::new("bash")
    };
    command.arg(&script).current_dir(worktree)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(profile) = project.environment() {
        crate::environment::configure(&mut command, &project.id, profile)?;
    }
    if project.backend() {
        command.env("NEURATASK_HEALTH_URL", project.qa_local_url());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let mut child = command.spawn().context("Không mở được script. Kiểm tra PowerShell hoặc Bash.")?;
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "Script {} kết thúc với {status}.", project.delivery_script);
            break;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Script quá 10 phút. Dùng script khởi động nền và trả mã thoát khi hoàn tất.");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if let Some(url) = health_url {
        let client = reqwest::blocking::Client::builder().no_proxy()
            .redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(2)).build()?;
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if client.get(url.clone()).send().is_ok_and(|response| response.status().is_success()) {
                break;
            }
            ensure!(Instant::now() < deadline, "Đã chạy deploy, nhưng URL kiểm tra local chưa trả HTTP 2xx: {url}");
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    Ok(())
}

#[test]
fn backend_health_url_requires_loopback() {
    assert!(local_url("http://127.0.0.1:8080/health").is_ok());
    assert!(local_url("http://localhost:3000/health").is_ok());
    assert!(local_url("http://[::1]:8080/health").is_ok());
    assert!(local_url("https://example.com/health").is_err());
    assert!(local_url("http://secret@localhost/health").is_err());
    assert!(local_url("http://localhost/health?token=secret").is_err());
}

#[cfg(windows)]
#[test]
fn web_build_runs_the_configured_script_in_the_worktree() -> Result<()> {
    if powershell() != "pwsh" {
        // Windows PowerShell may block .ps1 files on this machine.
        return Ok(());
    }
    let root = tempfile::tempdir()?;
    let path = root.path().join("build web.ps1");
    std::fs::write(&path, "Set-Content -LiteralPath 'built.txt' -Value 'ok'\n")?;
    let project = Project {
        kind: "web".into(),
        delivery_script: "build web.ps1".into(),
        ..Default::default()
    };
    prepare(&project, root.path())?;
    assert_eq!(std::fs::read_to_string(root.path().join("built.txt"))?.trim(), "ok");
    Ok(())
}
