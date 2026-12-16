use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command};

pub const STAGES: [&str; 5] = [
    "Phân tích",
    "Lập trình",
    "Review mã",
    "Kiểm thử",
    "Build APK",
];
pub const ROLES: [&str; 5] = [
    "Architect",
    "Developer",
    "Reviewer",
    "QA Engineer",
    "Builder",
];
pub const MODELS: [&str; 4] = ["Mặc định", "Sonnet", "Opus", "Haiku"];
pub const ANALYZE: usize = 0;
pub const CODE: usize = 1;
pub const REVIEW: usize = 2;
pub const QA: usize = 3;
pub const BUILD: usize = 4;
const PROMPTS:[&str;5]=[
"Act as an architect. Identify affected modules, risks and acceptance criteria.",
"Act as a developer. Implement minimal maintainable changes and test them.",
"Act as a code reviewer. Look for correctness, security and regression risks with concrete file references.",
"Act as a QA engineer. Verify acceptance criteria, edge cases and actual test results.",
"Act as an Android build engineer. Verify variant and build output."
];
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Profile {
    pub role: String,
    pub model: String,
    pub custom: Option<(String, String)>,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Settings {
    pub profiles: [Profile; 5],
    pub review: bool,
    pub qa: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            profiles: std::array::from_fn(|i| Profile {
                role: ROLES[i].into(),
                model: MODELS[0].into(),
                custom: None,
            }),
            review: false,
            qa: false,
        }
    }
}
impl Settings {
    pub fn preset() -> Self {
        let mut s = Self::default();
        for (p, m) in s
            .profiles
            .iter_mut()
            .zip(["Opus", "Sonnet", "Opus", "Sonnet", "Haiku"])
        {
            p.model = m.into();
        }
        s.review = true;
        s.qa = true;
        s
    }
}
impl Profile {
    pub fn load(&mut self, path: &Path) -> Result<()> {
        ensure!(path.metadata()?.len() <= 32768, "Tệp Agent tối đa 32 KB");
        let raw = std::fs::read_to_string(path)?.replace("\r\n", "\n");
        let body = if let Some(rest) = raw.trim_start_matches('\u{feff}').strip_prefix("---\n") {
            rest.split_once("\n---\n")
                .ok_or_else(|| anyhow::anyhow!("Thiếu dấu kết thúc phần YAML"))?
                .1
        } else {
            &raw
        }
        .trim();
        ensure!(!body.is_empty(), "Tệp Agent thiếu hướng dẫn");
        crate::model::safe_context(body)?;
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        self.custom = Some((name.clone(), body.into()));
        self.role = name;
        Ok(())
    }
    pub fn prompt(&self) -> Result<&str> {
        if let Some((name, body)) = &self.custom {
            if name == &self.role {
                return Ok(body);
            }
        }
        let i = ROLES
            .iter()
            .position(|r| *r == self.role)
            .ok_or_else(|| anyhow::anyhow!("Agent không hợp lệ"))?;
        Ok(PROMPTS[i])
    }
    pub fn configure(&self, cmd: &mut Command) -> Result<()> {
        ensure!(
            MODELS.contains(&self.model.as_str()),
            "Model Claude không hợp lệ"
        );
        if self.model != MODELS[0] {
            cmd.arg("--model").arg(self.model.to_lowercase());
        }
        Ok(())
    }
}
