use crate::model::*;
use anyhow::{ensure, Result};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
fn entry(project: &str, role: &str) -> Result<keyring::Entry> {
    ensure!(
        !project.is_empty()
            && !role.trim().is_empty()
            && role.len() < 64
            && role
                .chars()
                .all(|c| c.is_alphanumeric() || c == '_' || c == '-'),
        "Tên vai trò chỉ gồm chữ, số, - hoặc _"
    );
    Ok(keyring::Entry::new(
        "TaskBotTHS",
        &format!("role/{project}/{role}"),
    )?)
}
pub fn store(p: &Project, role: &str, user: &str, pass: &str) -> Result<()> {
    ensure!(
        !user.trim().is_empty() && !pass.is_empty(),
        "Cần tài khoản và mật khẩu test"
    );
    entry(&p.id, role)?.set_password(&serde_json::to_string(&(user, pass))?)?;
    Ok(())
}
pub fn forget(p: &Project, role: &str) -> Result<()> {
    match entry(&p.id, role)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}
pub fn fingerprint(path: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path)?;
    let mut sha = Sha256::new();
    std::io::copy(&mut f, &mut sha)?;
    Ok(format!("{:x}", sha.finalize()))
}
pub fn run(j: &mut Job, dir: &Path, persist: &mut dyn FnMut(&Job) -> Result<()>) -> Result<()> {
    run_with(j, dir, persist, |project, role| {
        Ok(entry(project, role)?.get_password()?)
    })
}
fn run_with(
    j: &mut Job,
    dir: &Path,
    persist: &mut dyn FnMut(&Job) -> Result<()>,
    read: impl Fn(&str, &str) -> Result<String>,
) -> Result<()> {
    let p = j.cfg.clone().unwrap();
    for role in &p.roles {
        if j.passed.contains(role) {
            continue;
        }
        ensure!(
            fingerprint(&p.runner)? == p.runner_hash,
            "Bộ test đã bị thay đổi. Khôi phục tệp gốc trước khi thử lại."
        );
        let raw = read(&p.id, role)
            .map_err(|_| anyhow::anyhow!("Thiếu tài khoản test {role} trong kho hệ điều hành"))?;
        let (user, pass): (String, String) = serde_json::from_str(&raw)?;
        invoke(&p.runner, dir, role, &user, &pass)?;
        j.passed.push(role.clone());
        j.log.push(format!("Đạt kiểm thử • {role}"));
        persist(j)?;
    }
    j.step(Phase::Review);
    Ok(())
}
fn invoke(path: &str, dir: &Path, role: &str, user: &str, pass: &str) -> Result<()> {
    let exe = Path::new(path).canonicalize()?;
    ensure!(
        !exe.starts_with(dir.canonicalize()?) && exe.is_file(),
        "Bộ test phải nằm ngoài worktree"
    );
    let mut child = Command::new(exe)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let write = child.stdin.take().unwrap().write_all(&serde_json::to_vec(
        &serde_json::json!({"role":role,"username":user,"password":pass}),
    )?);
    let status = child.wait()?;
    write?;
    ensure!(
        status.success(),
        "Kiểm thử {role} thất bại. Hãy kiểm tra dữ liệu test hoặc yêu cầu sửa mã."
    );
    Ok(())
}
#[cfg(all(test, unix))]
#[test]
fn checkpoint_roles_and_reject_changed_runner() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let root = crate::engine::home().join("roles");
    let dir = root.join("checkout");
    fs::create_dir_all(&dir).unwrap();
    let file = root.join("tester");
    fs::write(
        &file,
        r#"#!/bin/sh
data=$(cat)
case "$data" in
*mock-credential*) exit 0 ;;
*) exit 1 ;;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
    let mut p = crate::blank("21");
    p.runner = file.display().to_string();
    p.runner_hash = fingerprint(&p.runner).unwrap();
    p.roles = vec!["QA".into(), "Manager".into()];
    let mut j = Job {
        cfg: Some(p),
        phase: Phase::Roles,
        ..Default::default()
    };
    let mut saved = String::new();
    let fake = |_: &str, _: &str| Ok(serde_json::to_string(&("user", "mock-credential")).unwrap());
    assert!(run_with(
        &mut j,
        &dir,
        &mut |j| {
            saved = serde_json::to_string(j)?;
            anyhow::bail!("interrupt")
        },
        fake
    )
    .is_err());
    assert!(!saved.contains("mock-credential"));
    let mut j: Job = serde_json::from_str(&saved).unwrap();
    run_with(&mut j, &dir, &mut |_| Ok(()), |p, r| {
        assert_eq!(r, "Manager");
        fake(p, r)
    })
    .unwrap();
    assert_eq!(j.phase, Phase::Review);
    assert_eq!(j.passed.len(), 2);
    j.passed.clear();
    fs::write(&file, "changed").unwrap();
    assert!(run_with(&mut j, &dir, &mut |_| Ok(()), |_, _| panic!()).is_err());
    fs::remove_dir_all(root).unwrap();
}
