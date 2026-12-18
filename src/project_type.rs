use crate::model::Project;
use std::{fs, path::Path};

fn manifest(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let metadata = fs::metadata(&path).ok()?;
    if !metadata.is_file() || metadata.len() > 256 * 1024 {
        return None;
    }
    fs::read_to_string(path).ok()
}

pub fn detect(root: &Path) -> Option<&'static str> {
    let android = ["app", "android/app"].into_iter().any(|module| {
        ["build.gradle", "build.gradle.kts"].into_iter().any(|file| {
            manifest(root, &format!("{module}/{file}")).is_some_and(|data|
                data.contains("com.android.application") || data.contains("libs.plugins.android.application")
                    || root.join(module).join("src/main/AndroidManifest.xml").is_file())
        })
    });
    let package = manifest(root, "package.json")
        .and_then(|body| serde_json::from_str::<serde_json::Value>(&body).ok())
        .unwrap_or_default();
    let depends_on = |name: &str| {
        ["dependencies", "devDependencies"].into_iter().any(|key| package[key].get(name).is_some())
    };
    let web = !depends_on("react-native") && ["react", "vue", "next", "nuxt", "@angular/core", "@sveltejs/kit", "astro"]
        .into_iter().any(depends_on)
        || depends_on("vite") && root.join("index.html").is_file();
    let backend = ["express", "fastify", "@nestjs/core", "koa", "@hapi/hapi", "@adonisjs/core"]
        .into_iter().any(depends_on)
        || ["requirements.txt", "pyproject.toml"].into_iter().any(|file| {
            manifest(root, file).is_some_and(|text| text.lines().any(|line| {
                let line = line.trim_start().trim_start_matches(['"', '\'']).to_ascii_lowercase();
                ["django", "fastapi", "flask"].into_iter().any(|name|
                    line.strip_prefix(name).is_some_and(|tail| {
                        tail.is_empty() || tail.starts_with([' ', '[', '=', '<', '>', '~', '"', '\''])
                    }))
            }))
        })
        || ["pom.xml", "build.gradle", "build.gradle.kts"].into_iter().any(|file| {
            manifest(root, file).is_some_and(|text| text.contains("spring-boot-starter-web"))
        })
        || fs::read_dir(root).ok().into_iter().flatten().filter_map(Result::ok).any(|entry| {
            let path = entry.path();
            path.extension().is_some_and(|ext| ext == "csproj")
                && path.file_name().and_then(|name| name.to_str()).and_then(|name| manifest(root, name))
                    .is_some_and(|body| body.contains("Microsoft.NET.Sdk.Web"))
        });
    match (android, web, backend) {
        (true, false, false) => Some("android_app"),
        (false, true, false) => Some("web"),
        (false, false, true) => Some("backend"),
        _ => None,
    }
}

pub fn set(project: &mut Project, kind: &str) {
    if kind != "android_app" {
        project.apk.clear();
        project.apk_dir.clear();
    } else if project.apk_dir.is_empty() {
        project.apk_dir = crate::android::suggested(&project.repo);
    }
    project.kind = kind.to_owned();
}

#[test]
fn project_type_detects_frameworks_and_leaves_mixed_repos_unassigned() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    assert_eq!(detect(root), None);
    fs::write(root.join("package.json"), r#"{"dependencies":{"react":"1"}}"#)?;
    assert_eq!(detect(root), Some("web"));
    fs::write(root.join("package.json"), r#"{"dependencies":{"express":"1","react":"1"}}"#)?;
    assert_eq!(detect(root), None);
    fs::write(root.join("package.json"), r#"{"dependencies":{"express":"1"}}"#)?;
    assert_eq!(detect(root), Some("backend"));
    fs::write(root.join("package.json"), "{}")?;
    fs::create_dir(root.join("app"))?;
    fs::write(root.join("app/build.gradle.kts"), r#"plugins { id("com.android.application") }"#)?;
    assert_eq!(detect(root), Some("android_app"));
    Ok(())
}
