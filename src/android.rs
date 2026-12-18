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
        self.android() && !self.device_serials().is_empty()
    }

    pub fn device_list(&self) -> &str {
        if self.android_devices.is_empty() {
            &self.android_device
        } else {
            &self.android_devices
        }
    }

    pub fn device_serials(&self) -> Vec<&str> {
        let mut serials = Vec::new();
        for serial in self.device_list().split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()) {
            if !serials.contains(&serial) {
                serials.push(serial);
            }
        }
        serials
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
            ensure!(p.device_serials().iter().all(|serial| valid_serial(serial)),
                "Mã thiết bị ADB không hợp lệ.");
            let path = Path::new(p.adb_path.trim());
            ensure!(p.adb_path.trim().is_empty() || (path.is_absolute() && path.is_file()),
                "Đường dẫn adb phải trỏ đến tệp thực thi trên máy.");
        }
    }
    Ok(())
}

fn valid_serial(serial: &str) -> bool {
    !serial.is_empty() && !serial.starts_with('-')
        && serial.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.:[]".contains(&b))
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
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        let file = home.join("Library/Android/sdk/platform-tools/adb");
        if file.is_file() { return file; }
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

fn command(p: &Project, args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>) -> Result<String> {
    use std::process::Command;
    let mut command = Command::new(adb(p));
    command.args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let result = command.output().context("Không mở được ADB. Kiểm tra đường dẫn và Android SDK.")?;
    ensure!(result.status.success(), "ADB không hoàn thành: {}",
        String::from_utf8_lossy(if result.stderr.is_empty() { &result.stdout } else { &result.stderr }).trim());
    Ok(String::from_utf8_lossy(&result.stdout).trim().to_owned())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub serial: String,
    pub state: String,
    pub model: String,
}

pub fn devices(p: &Project, endpoint: Option<&str>) -> Result<Vec<Device>> {
    let connected = if let Some(endpoint) = endpoint {
        let endpoint: std::net::SocketAddr = endpoint.trim().parse()
            .context("Nhập địa chỉ IP và cổng ADB, ví dụ 192.168.1.20:5555.")?;
        ensure!(endpoint.port() != 0, "Cổng ADB không hợp lệ.");
        let address = endpoint.to_string();
        Some((command(p, ["connect", &address])?, address))
    } else {
        None
    };
    let found = parse_devices(&command(p, ["devices", "-l"])?);
    if let Some((message, address)) = connected {
        ensure!(found.iter().any(|device| device.serial == address && device.state == "device"),
            "Chưa kết nối được {address}. {message}");
    }
    Ok(found)
}

fn parse_devices(output: &str) -> Vec<Device> {
    output.lines().skip_while(|line| line.trim() != "List of devices attached").skip(1)
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let serial = parts.next()?;
            let state = parts.next()?;
            if !valid_serial(serial) {
                return None;
            }
            Some(Device {
                serial: serial.into(),
                state: state.into(),
                model: parts.find_map(|part| part.strip_prefix("model:"))
                    .unwrap_or_default().replace('_', " "),
            })
        }).collect()
}

pub fn select_device(p: &Project, preferred: &str) -> Result<String> {
    let pool = p.device_serials();
    ensure!(!pool.is_empty(), "Thêm thiết bị kiểm thử ADB trong Liên kết dự án.");
    ensure!(preferred.is_empty() || pool.contains(&preferred), "Thiết bị đã chọn không còn trong danh sách dự án.");
    let found = devices(p, None)?;
    let mut blocked = Vec::new();
    for serial in pool.into_iter().filter(|serial| preferred.is_empty() || *serial == preferred) {
        let state = found.iter().find(|device| device.serial == serial)
            .map_or("chưa kết nối", |device| device.state.as_str());
        if state == "device" {
            match command(p, ["-s", serial, "shell", "getprop", "sys.boot_completed"]) {
                Ok(value) if value == "1" => return Ok(serial.into()),
                Ok(_) => blocked.push(format!("{serial}: đang khởi động")),
                Err(error) => blocked.push(format!("{serial}: {error}")),
            }
        } else {
            blocked.push(format!("{serial}: {state}"));
        }
    }
    anyhow::bail!("Thiết bị QA chưa sẵn sàng · {}", blocked.join(" · "))
}

pub fn install_test(p: &Project, apk: &Path) -> Result<()> {
    let result = command(p, ["-s".as_ref(), p.android_device.as_ref(), "install".as_ref(), "-r".as_ref(), apk.as_os_str()])?;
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
pub fn prepare_gradle_wrapper(worktree: &Path, linked_repo: &Path) -> Result<()> {
    for layout in ["", "android"] {
        let root = worktree.join(layout);
        let wrapper = Path::new("gradle/wrapper");
        let properties = wrapper.join("gradle-wrapper.properties");
        let jar = wrapper.join("gradle-wrapper.jar");
        let script = if cfg!(windows) && root.join("gradlew.bat").is_file() {
            "gradlew.bat"
        } else {
            "gradlew"
        };
        if !root.join(script).is_file() || !root.join(&properties).is_file() {
            continue;
        }
        let target = root.join(&jar);
        match target.symlink_metadata() {
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
        let origin = linked_repo.join(layout);
        let repo = linked_repo.canonicalize().context("Không mở được repo đã liên kết để lấy Gradle wrapper.")?;
        let source = origin.join(&jar).canonicalize()
            .context("Worktree và repo đã liên kết đều thiếu gradle-wrapper.jar. Cần khôi phục wrapper trong repo.")?;
        ensure!(source.starts_with(&repo) && source.is_file(), "Gradle wrapper nằm ngoài repo đã liên kết.");
        let worktree_root = worktree.canonicalize()?;
        let destination = root.join(wrapper).canonicalize()?;
        ensure!(destination.starts_with(&worktree_root), "Thư mục Gradle wrapper nằm ngoài worktree.");
        for relative in [&properties, Path::new(script)] {
            ensure!(fs::read(root.join(relative))? == fs::read(origin.join(relative))?,
                "Gradle wrapper ở repo đã liên kết khác phiên bản của task. Cần khôi phục JAR tương ứng.");
        }
        let ignored = std::process::Command::new("git").current_dir(worktree)
            .arg("check-ignore").arg("--quiet").arg("--").arg(Path::new(layout).join(&jar)).status()?;
        ensure!(ignored.success(), "gradle-wrapper.jar chưa được Git bỏ qua. Hãy khôi phục wrapper đúng phiên bản từ repo.");
        let mut input = fs::File::open(&source)?;
        let archive = zip::ZipArchive::new(&mut input).context("gradle-wrapper.jar trong repo không hợp lệ.")?;
        ensure!(archive.index_for_name("org/gradle/wrapper/GradleWrapperMain.class").is_some(),
            "Tệp JAR thiếu GradleWrapperMain.");
        drop(archive);
        let mut copy = tempfile::NamedTempFile::new_in(destination)?;
        use std::io::{Seek, SeekFrom};
        input.seek(SeekFrom::Start(0))?;
        std::io::copy(&mut input, &mut copy)?;
        if let Err(error) = copy.persist_noclobber(&target) {
            if error.error.kind() != std::io::ErrorKind::AlreadyExists || !target.is_file() {
                return Err(error.into());
            }
        }
    }
    Ok(())
}

pub fn prepare_gradle_libraries(worktree: &Path, linked_repo: &Path) -> Result<()> {
    for module in ["app", "android/app"] {
        let build = ["build.gradle", "build.gradle.kts"].into_iter().map(|file| Path::new(module).join(file))
            .find(|file| worktree.join(file).is_file() && linked_repo.join(file).is_file());
        let Some(build) = build else { continue };
        let declarations = |root: &Path| -> Result<(bool, Vec<String>)> {
            let script = fs::read_to_string(root.join(&build))?;
            let mut libs = Vec::new();
            let mut tree = false;
            for line in script.lines().map(str::trim).filter(|line| !line.starts_with("//")) {
                let line = line.split_whitespace().collect::<String>().replace('"', "'");
                tree |= line.contains("fileTree(dir:'libs',include:['*.jar'])")
                    || line.contains("fileTree(include:['*.jar'],dir:'libs')");
                if line.contains("files(") {
                    libs.extend(line.split('\'').filter_map(|value| {
                        let name = value.strip_prefix("libs/")?;
                        (name.ends_with(".jar") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)))
                            .then(|| name.to_owned())
                    }));
                }
            }
            Ok((tree, libs))
        };
        let (tree, mut libraries) = declarations(worktree)?;
        if !tree && libraries.is_empty() { continue; }
        let (linked_tree, declared) = declarations(linked_repo)?;
        let relative_dir = Path::new(module).join("libs");
        let src_dir = linked_repo.join(&relative_dir);
        if tree && linked_tree && src_dir.is_dir() {
            for item in fs::read_dir(&src_dir)? {
                let item = item?;
                if item.file_type()?.is_file() && item.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("jar")) {
                    if let Some(name) = item.file_name().to_str() {
                        libraries.push(name.to_owned());
                    }
                }
            }
        }
        libraries.sort_unstable();
        libraries.dedup();
        for name in libraries {
            let relative = relative_dir.join(&name);
            let target = worktree.join(&relative);
            if target.symlink_metadata().is_ok() { continue; }
            if !(tree && linked_tree || declared.contains(&name)) { continue; }
            let ignored = std::process::Command::new("git").current_dir(worktree)
                .args(["check-ignore", "--quiet", "--"]).arg(&relative).status()?;
            if !ignored.success() { continue; }
            let common = |dir: &Path| crate::engine::git(dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]);
            ensure!(common(worktree)? == common(linked_repo)?, "Worktree không thuộc repo chứa thư viện Gradle.");
            let source = linked_repo.join(&relative).canonicalize()
                .with_context(|| format!("Repo đã liên kết thiếu thư viện Gradle {}.", relative.display()))?;
            ensure!(source.starts_with(linked_repo.canonicalize()?) && source.is_file(),
                "Thư viện Gradle nằm ngoài repo đã liên kết.");
            let dir = worktree.join(&relative_dir);
            let module_root = worktree.join(module).canonicalize()?;
            let worktree_root = worktree.canonicalize()?;
            ensure!(module_root.starts_with(&worktree_root), "Module Gradle nằm ngoài worktree.");
            fs::create_dir_all(&dir)?;
            let destination = dir.canonicalize()?;
            ensure!(destination.starts_with(&worktree_root), "Thư mục thư viện Gradle nằm ngoài worktree.");
            let mut copy = tempfile::NamedTempFile::new_in(destination)?;
            std::io::copy(&mut fs::File::open(&source)?, &mut copy)?;
            if let Err(error) = copy.persist_noclobber(&target) {
                if error.error.kind() != std::io::ErrorKind::AlreadyExists || !target.is_file() {
                    return Err(error.into());
                }
            }
        }
    }
    Ok(())
}

pub fn name_delivery_apk(
    root: &Path, file: &str, title: &str, task_id: &str, digest: &str,
) -> Result<(String, String)> {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

    let title = title.split_once(" - ").filter(|(prefix, _)| prefix.trim().eq_ignore_ascii_case("android"))
        .map_or(title, |(_, short)| short);
    let mut slug = String::new();
    let mut separator = false;
    for ch in title.nfkd().filter(|ch| !is_combining_mark(*ch)) {
        let ch = match ch { 'đ' | 'Đ' => 'd', _ => ch };
        if ch.is_ascii_alphanumeric() {
            if separator && !slug.is_empty() {
                if slug.len() >= 47 { break; }
                slug.push('-');
            }
            slug.push(ch.to_ascii_lowercase());
            separator = false;
            if slug.len() == 48 { break; }
        } else {
            separator = true;
        }
    }
    let slug = if slug.is_empty() { "apk" } else { &slug };
    ensure!(!task_id.is_empty() && task_id.bytes().all(|b| b.is_ascii_alphanumeric()), "Mã task không hợp lệ.");
    ensure!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()), "Thiếu mã kiểm tra APK.");
    let stem = format!("{slug}-{task_id}-{}", &digest[..12]);
    let source = Path::new(file);
    let destination = source.with_file_name(format!("{stem}.apk"));
    let relative = destination.to_str().context("Tên APK không hợp lệ.")?.to_owned();
    if source != destination {
        let source = root.join(source);
        let destination = root.join(destination);
        match destination.symlink_metadata() {
            Ok(metadata) => {
                ensure!(metadata.is_file() && apk_digest(&destination)? == digest,
                    "Đã có APK khác dùng cùng tên trong thư mục build.");
                fs::remove_file(source)?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::rename(source, destination)?,
            Err(error) => return Err(error.into()),
        }
    }
    Ok((relative, stem))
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
    fn names_the_apk_from_the_vietnamese_task_title() -> Result<()> {
        let root = tempfile::tempdir()?;
        let source = root.path().join("generic.apk");
        fs::write(&source, b"PK\x03\x04apk")?;
        let digest = apk_digest(&source)?;
        let (file, stem) = name_delivery_apk(root.path(), "generic.apk",
            "ANDROID - Điều chỉnh nút quay video GS", "z8abc", &digest)?;
        assert_eq!(stem, format!("dieu-chinh-nut-quay-video-gs-z8abc-{}", &digest[..12]));
        assert_eq!(file, format!("{stem}.apk"));
        assert_eq!(apk_digest(&root.path().join(file))?, digest);
        Ok(())
    }

    #[test]
    fn restores_ignored_gradle_libraries_into_the_linked_worktree() -> Result<()> {
        let fixture = tempfile::tempdir()?;
        let repo = fixture.path().join("source");
        let work = fixture.path().join("task");
        fs::create_dir_all(repo.join("app/libs"))?;
        fs::write(repo.join(".gitignore"), "*.jar\napp/libs/readme.txt\n")?;
        fs::write(repo.join("app/build.gradle"), "dependencies {\n implementation fileTree(dir: 'libs', include: ['*.jar'])\n implementation files('libs/detail.jar')\n}\n")?;
        fs::write(repo.join("app/libs/detail.jar"), b"local fixture")?;
        fs::write(repo.join("app/libs/readme.txt"), b"not a dependency")?;
        let git = |args: &[&str]| crate::engine::git(&repo, args);
        git(&["init", "--quiet"])?;
        git(&["add", "."])?;
        git(&["-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-qm", "fixture"])?;
        git(&["worktree", "add", "--detach", work.to_str().unwrap()])?;
        prepare_gradle_libraries(&work, &repo)?;
        assert_eq!(fs::read(work.join("app/libs/detail.jar"))?, b"local fixture");
        assert!(!work.join("app/libs/readme.txt").exists());
        assert!(crate::engine::git(&work, &["status", "--porcelain"])?.is_empty());
        Ok(())
    }

    #[test]
    fn recovers_an_ignored_wrapper_only_for_matching_project_files() -> Result<()> {
        use std::io::Write;
        let fixture = tempfile::tempdir()?;
        let work = fixture.path().join("task");
        let repo = fixture.path().join("source");
        let wrapper = Path::new("gradle/wrapper");
        for dir in [&work, &repo] {
            fs::create_dir_all(dir.join(wrapper))?;
            fs::write(dir.join("gradlew"), "fixture script")?;
            fs::write(dir.join(wrapper).join("gradle-wrapper.properties"), "fixture version")?;
        }
        ensure!(std::process::Command::new("git").arg("init").arg("--quiet")
            .arg(&work).status()?.success(), "Git fixture init failed");
        fs::write(work.join(".gitignore"), "*.jar\n")?;
        let jar = wrapper.join("gradle-wrapper.jar");
        let mut zip = zip::ZipWriter::new(fs::File::create(repo.join(&jar))?);
        zip.start_file("org/gradle/wrapper/GradleWrapperMain.class", zip::write::SimpleFileOptions::default())?;
        zip.write_all(b"fixture")?;
        zip.finish()?;
        fs::write(work.join(wrapper).join("gradle-wrapper.properties"), "other version")?;
        assert!(prepare_gradle_wrapper(&work, &repo).is_err());
        assert!(!work.join(&jar).exists());
        fs::write(work.join(wrapper).join("gradle-wrapper.properties"), "fixture version")?;
        prepare_gradle_wrapper(&work, &repo)?;
        assert_eq!(fs::read(work.join(&jar))?, fs::read(repo.join(&jar))?);
        prepare_gradle_wrapper(&work, &repo)?;
        Ok(())
    }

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
