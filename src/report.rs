use crate::model::{safe_context, Job, Phase};
use iced::widget::markdown;

#[derive(Default)]
pub struct Preview {
    pub items: Vec<markdown::Item>,
    pub brief: String,

    pub copied: bool,
}
impl Preview {
    pub fn new(j: &Job) -> Self {
        Self {
            items: markdown::parse(&j.report).collect(),
            brief: brief(j),
            ..Default::default()
        }
    }
}
fn plain(line: &str) -> String {
    let line = line.trim();
    let line = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("• "))
        .unwrap_or(line);
    let after = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let line = if after.len() < line.len() {
        after
            .strip_prefix(". ")
            .or_else(|| after.strip_prefix(") "))
            .unwrap_or(line)
    } else {
        line
    };
    line.replace("**", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn suitable(s: &str) -> bool {
    !s.is_empty()
        && safe_context(s).is_ok()
        && ![
            "/Users/",
            "/Volumes/",
            ".java",
            ".kt",
            ".dart",
            ".swift",
            ".tsx",
            ".xml",
            "http://",
            "https://",
            "ready=",
            "=",
            "SQLite",
            "View",
            "Controller",
            "Repository",
            "src/",
            "app/",
            "\\",
            "API ",
        ]
        .iter()
        .any(|x| s.contains(x))
}
pub fn format_brief(summary: &str, questions: impl Iterator<Item = String>) -> String {
    let summary = plain(summary);
    let mut lines = Vec::new();
    if suitable(&summary) && summary.chars().count() <= 300 {
        lines.push(summary)
    }
    let mut count = 0;
    for q in questions {
        let q = plain(&q);
        if !suitable(&q)
            || q.chars().count() > 180
            || !q.contains('?')
            || lines.iter().any(|s| s.ends_with(&q))
        {
            continue;
        }
        count += 1;
        lines.push(format!("{count}. {q}"));
        if count == 4 {
            break;
        }
    }
    lines.join("\n")
}
pub fn brief(j: &Job) -> String {
    if !j.tester_brief.is_empty() {
        return j.tester_brief.clone();
    }
    if j.phase != Phase::Info {
        return "Nhờ bạn đối chiếu kết quả với yêu cầu và xác nhận các tiêu chí nghiệm thu của task."
            .into();
    }
    let mut section = false;
    let mut questions = Vec::new();
    for line in j.report.lines() {
        let l = line.trim();
        if l.starts_with('#') {
            let title = l.to_lowercase();
            section = [
                "còn thiếu",
                "cần bổ sung",
                "câu hỏi",
                "cần làm rõ",
                "cần xác nhận",
                "chưa rõ",
            ]
            .iter()
            .any(|s| title.contains(s));
        } else if section && l.contains('?') {
            let q = plain(l);
            if !suitable(&q) {
                continue;
            }
            questions.push(q);
        }
    }
    let mut result = format_brief(
        "Nhờ bạn xác nhận thêm các điểm sau để làm rõ yêu cầu.",
        questions.into_iter(),
    );
    if !result.contains('?') {
        result.push_str("\n1. Thay đổi áp dụng cho màn hình và nhóm người dùng nào?\n2. Kết quả mong đợi và tiêu chí nghiệm thu là gì?");
    }
    result
}

#[test]
fn old_markdown_extracts_business_questions_only() {
    let j=Job{phase:Phase::Info,report:"## Kết luận\n**Nội bộ**\n## 5. Yêu cầu còn thiếu\n1. **Tồn kho nào?** Kho xe hay kho tổng?\n2. Xem src/main.kt?\n3. Có bản thiết kế không?\n## Rủi ro\nCó lỗi?".into(),note:"private".into(),..Default::default()};
    let result = Preview::new(&j);
    assert!(result.items.len() > 2);
    assert!(result
        .brief
        .contains("1. Tồn kho nào? Kho xe hay kho tổng?\n2. Có bản thiết kế không?"));
    for hidden in ["main.kt", "private", "Nội bộ", "Có lỗi", "**"] {
        assert!(!result.brief.contains(hidden));
    }
}
#[test]
fn concise_and_numbered() {
    let brief = format_brief(
        "30 ngày là thời hạn hiện tại.",
        [
            "1. Màn hình nào?",
            "Màn hình nào?",
            "Vai trò nào?",
            "Tiêu chí?",
            "Dữ liệu?",
            "Thời điểm?",
        ]
        .map(String::from)
        .into_iter(),
    );
    assert!(brief.starts_with("30 ngày"));
    assert_eq!(brief.lines().count(), 5);
    assert!(brief.ends_with("4. Dữ liệu?"));
}
