use crate::{api::apk_digest, model::Project};
use anyhow::{ensure, Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    path::{Component, Path, PathBuf},
    time::SystemTime,
};

pub fn suggested(repo: &str) -> String {
    let root = Path::new(repo);
    if root.join("pubspec.yaml").is_file() {
        "build/app/outputs/flutter-apk"
    } else if root.join("android/app").is_dir() {
        "android/app/build/outputs/apk/debug"
    } else {
        "app/build/outputs/apk/debug"
    }
    .into()
}
pub fn selected(repo: impl AsRef<Path>, path: &Path) -> Result<String> {
    let root = repo.as_ref().canonicalize()?;
    let path = path.canonicalize()?;
    let rel = path
        .strip_prefix(root)
        .context("Chọn thư mục APK bên trong kho Git của dự án.")?;
    ensure!(!rel.as_os_str().is_empty(), "Chọn thư mục con chứa APK.");
    Ok(rel
        .to_str()
        .context("Đường dẫn APK không hợp lệ")?
        .to_owned())
}
impl Project {
    pub fn device_testing(&self) -> bool {
        self.android() && !self.android_device.trim().is_empty()
    }

    pub fn android(&self) -> bool {
        self.kind == "android_app" || !self.apk_dir.is_empty() || !self.apk.is_empty()
    }
    pub fn output_folder(&self) -> String {
        if self.apk_dir.is_empty() && !self.apk.is_empty() {
            let legacy = Path::new(&self.apk).parent().unwrap_or(Path::new(""));
            if legacy.as_os_str().is_empty() {
                return ".".into();
            }
            return legacy.display().to_string();
        }
        self.apk_dir.clone()
    }
}
fn folder(root: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        !name.trim().is_empty() && !name.to_lowercase().ends_with(".apk"),
        "Chọn thư mục chứa APK, không chọn tên tệp."
    );
    let mut out = root.to_owned();
    if name == "." {
        return Ok(out);
    }
    for part in Path::new(name).components() {
        ensure!(
            matches!(part, Component::Normal(_)) && part.as_os_str() != ".git",
            "Thư mục APK phải nằm trong dự án."
        );
        out.push(part);
        match fs::symlink_metadata(&out) {
            Ok(m) => ensure!(
                m.is_dir() && !m.is_symlink(),
                "Đường dẫn APK phải là thư mục thật."
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(out)
}
pub fn validate(p: &Project) -> Result<()> {
    if p.android() {
        folder(Path::new(&p.repo), &p.output_folder())?;
        ensure!(!p.android_auto || (p.ai && p.device_testing()),
            "Để tự chạy Android, hãy bật phân tích Claude và nhập mã thiết bị ADB.");
        if p.device_testing() {
            ensure!(p.android_device.trim().bytes().all(|b|
                b.is_ascii_alphanumeric() || b"-_.:[]".contains(&b)),
                "Mã thiết bị ADB không hợp lệ.");
            let path = Path::new(p.adb_path.trim());
            ensure!(p.adb_path.trim().is_empty() || (path.is_absolute() && path.is_file()),
                "Đường dẫn adb phải trỏ đến tệp thực thi trên máy.");
        }
    }
    Ok(())
}

pub fn adb(p: &Project) -> PathBuf {
    if !p.adb_path.trim().is_empty() {
        return PathBuf::from(p.adb_path.trim());
    }
    for name in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(sdk) = std::env::var_os(name) {
            let file = PathBuf::from(sdk).join("platform-tools")
                .join(if cfg!(windows) { "adb.exe" } else { "adb" });
            if file.is_file() { return file; }
        }
    }
    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let file = PathBuf::from(local).join("Android/Sdk/platform-tools/adb.exe");
        if file.is_file() {
            return file;
        }
    }
    PathBuf::from(if cfg!(windows) { "adb.exe" } else { "adb" })
}

fn device_command(p: &Project, args: &[&std::ffi::OsStr]) -> Result<String> {
    use std::process::Command;
    let mut command = Command::new(adb(p));
    command.args(["-s", p.android_device.trim()]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let result = command.output().context("Không mở được ADB. Kiểm tra đường dẫn và Android SDK.")?;
    ensure!(result.status.success(), "ADB không hoàn thành: {}", String::from_utf8_lossy(&result.stderr).trim());
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

pub fn check_device(p: &Project) -> Result<()> {
    ensure!(p.device_testing(), "Chưa chọn thiết bị kiểm thử Android.");
    ensure!(device_command(p, &["get-state".as_ref()])? == "device",
        "Thiết bị ADB chưa sẵn sàng. Hãy kiểm tra kết nối và bật gỡ lỗi USB.");
    Ok(())
}

pub fn install_test(p: &Project, apk: &Path) -> Result<()> {
    let result = device_command(p, &["install".as_ref(), "-r".as_ref(), apk.as_os_str()])?;
    ensure!(result.lines().any(|line| line.trim() == "Success"), "ADB chưa xác nhận đã cài bản test.");
    Ok(())
}
type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;
fn scan(root: &Path, name: &str) -> Result<Snapshot> {
    let base = folder(root, name)?;
    let mut files = Snapshot::new();
    if !base.try_exists()? {
        return Ok(files);
    }
    let mut dirs = vec![base];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let ty = entry.file_type()?;
            if ty.is_dir() && name != "." && entry.file_name() != ".git" {
                dirs.push(path)
            } else if ty.is_file()
                && path
                    .extension()
                    .is_some_and(|s| s.eq_ignore_ascii_case("apk"))
            {
                let m = entry.metadata()?;
                files.insert(path, (m.modified()?, m.len()));
            }
        }
    }
    Ok(files)
}
pub fn build(
    root: &Path,
    name: &str,
    run: impl FnOnce() -> Result<()>,
) -> Result<(String, String)> {
    let before = scan(root, name)?;
    run()?;
    let after = scan(root, name)?;
    let mut fresh = after
        .iter()
        .filter(|(path, stamp)| before.get(*path) != Some(*stamp));
    let (file, _) = fresh
        .next()
        .context("Không có APK mới. Kiểm tra thư mục đầu ra hoặc yêu cầu Agent build lại.")?;
    ensure!(
        fresh.next().is_none(),
        "Có nhiều APK mới. Cần build duy nhất một bản trong thư mục đã chọn."
    );
    ensure!(
        file.canonicalize()?.starts_with(root.canonicalize()?),
        "APK ngoài worktree"
    );
    let mut zip = zip::ZipArchive::new(fs::File::open(file)?)
        .context("APK không đọc được hoặc chưa build xong")?;
    let index = zip
        .index_for_name("AndroidManifest.xml")
        .context("APK thiếu AndroidManifest.xml")?;
    ensure!(zip.by_index_raw(index)?.size() > 0, "Manifest trống");
    Ok((
        file.strip_prefix(root)?
            .to_str()
            .context("Sai đường dẫn APK")?
            .into(),
        apk_digest(file)?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_stale_ambiguous_and_invalid_apks() -> Result<()> {
        let root = crate::engine::home().join("apk tests");
        fs::create_dir_all(root.join("out"))?;
        fs::write(root.join("out/old.apk"), "old")?;
        assert!(build(&root, "out", || Ok(()))
            .unwrap_err()
            .to_string()
            .contains("Không có APK mới"));
        assert!(build(&root, "out", || {
            for n in ["a.apk", "b.apk"] {
                fs::write(root.join("out").join(n), "data")?;
            }
            Ok(())
        })
        .unwrap_err()
        .to_string()
        .contains("nhiều APK"));
        assert!(build(&root, "out", || {
            fs::write(root.join("out/bad.apk"), "bad")?;
            Ok(())
        })
        .is_err());
        assert!(folder(&root, "../out").is_err());
        assert!(selected(&root, &crate::engine::home()).is_err());
        assert_eq!(selected(&root, &root.join("out"))?, "out");
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(crate::engine::home(), root.join("redirect"))?;
            assert!(folder(&root, "redirect").is_err());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
    #[test]
    #[ignore = "Requires THS_SAMPLE_APK generated with Android SDK"]
    fn android_sdk_file() -> Result<()> {
        let root = crate::engine::home().join("android-sdk-test");
        let (file, hash) = build(&root, "output", || {
            fs::create_dir_all(root.join("output/v1"))?;
            fs::copy(
                std::env::var("THS_SAMPLE_APK")?,
                root.join("output/v1/THS Debug.apk"),
            )?;
            Ok(())
        })?;
        assert_eq!(file, "output/v1/THS Debug.apk");
        assert_eq!(hash.len(), 64);
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
