use super::*;
use iced_tiny_skia::{
    core::{mouse, renderer},
    graphics::Viewport,
};
fn render(a: &App, name: &str, w: u32, h: u32) {
    let pix = raster(view(a), w, h, 1.);
    pix.save_png(format!("target/ui/{name}.png")).unwrap();
}
fn raster(content: Element<'_, Msg>, w: u32, h: u32, scale: f64) -> tiny_skia::Pixmap {
    raster_with_cursor(
        content,
        w,
        h,
        scale,
        &mut Default::default(),
        mouse::Cursor::Unavailable,
        false,
    )
}
fn raster_with_cursor(
    content: Element<'_, Msg>,
    w: u32,
    h: u32,
    scale: f64,
    cache: &mut iced_runtime::user_interface::Cache,
    cursor: mouse::Cursor,
    click: bool,
) -> tiny_skia::Pixmap {
    let mut r = preview_renderer();
    let vp = Viewport::with_physical_size(iced::Size::new(w, h), scale);
    let mut ui = iced_runtime::UserInterface::build(
        content,
        vp.logical_size(),
        std::mem::take(cache),
        &mut r,
    );
    if click {
        let (_, statuses) = ui.update(
            &[iced::Event::Mouse(mouse::Event::ButtonPressed(
                mouse::Button::Left,
            ))],
            cursor,
            &mut r,
            &mut iced_tiny_skia::core::clipboard::Null,
            &mut vec![],
        );
        assert_eq!(statuses, [iced::event::Status::Captured]);
    }
    let _ = ui.draw(&mut r, &style::theme(), &renderer::Style::default(), cursor);
    *cache = ui.into_cache();
    let mut pix = tiny_skia::Pixmap::new(w, h).unwrap();
    r.draw::<String>(
        &mut pix.as_mut(),
        &mut tiny_skia::Mask::new(w, h).unwrap(),
        &vp,
        &[iced::Rectangle::with_size(vp.logical_size())],
        iced::Color::WHITE,
        &[],
    );
    std::fs::create_dir_all("target/ui").unwrap();
    for pixel in pix.data_mut().chunks_exact_mut(4) {
        pixel.swap(0, 2)
    }
    pix
}
#[test]
fn preview() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.busy = false;
    a.status = "Sẵn sàng".into();
    render(&a, "welcome", 840, 600);
    let retina = raster(view(&a), 1680, 1200, 2.);
    retina.save_png("target/ui/retina.png").unwrap();
    // Check the two dark blue pupils on a Retina display.
    for x in [1138, 1232] {
        let eye = retina.pixel(x, 604).unwrap();
        assert!(
            eye.blue() > 60 && eye.red() < 80,
            "misplaced eye at {x}: {eye:?}"
        );
    }
    update(&mut a, Msg::Setup);
    render(&a, "setup", 840, 600);
    update(&mut a, Msg::Set(14, "demo-token".into()));
    a.data.choices = vec![
        Workspace {
            id: "1".into(),
            name: "Mobile".into(),
        },
        Workspace {
            id: "2".into(),
            name: "Backend".into(),
        },
    ];
    render(&a, "workspaces", 840, 600);
    update(&mut a, Msg::Page(false));
    a.data.team = "123456".into();
    a.data.workspace_name = "Mobile".into();
    a.data.synced = now();
    let mut p = blank("32456");
    p.repo = "/Projects/mobile".into();

    p.agent = "/opt/homebrew/bin/claude".into();
    p.kind = "android_app".into();
    p.apk_dir = "app/build/outputs/apk/debug".into();
    p.roles.push("QA".into());
    a.data.projects.push(p.clone());
    p.runner = "/Tools/qa-runner".into();
    a.data.projects[0] = p.clone();
    a.form = p;
    for (i, (title, phase)) in [
        ("Hiển thị sai tổng tiền đơn hàng", Ready),
        ("Kiểm tra quyền xuất hóa đơn", Info),
        ("Cập nhật địa chỉ giao hàng", Wait),
        ("Bổ sung thông báo cho quản lý", Review),
    ]
    .iter()
    .enumerate()
    {
        a.data.jobs.push(Job {
            id: format!("THS-10{i}"),
            list: "32456".into(),
            name: "Ứng dụng bán hàng".into(),
            remote: ["Testing", "", "In Progress", "Waiting for QA approval"][i].into(),
            remote_color: ["#ae7cf9", "", "#4194f6", "#f9a80d"][i].into(),
            created_at: (i != 1).then(|| a.data.synced.saturating_sub((i as u64 + 1) * 86_400_000)),
            title: title.to_string(),
            phase: *phase,
            desc: "Tổng tiền cần phản ánh mã giảm giá khi thay đổi số lượng trong giỏ hàng.".into(),
            report:
                "Đã đọc 215 tệp • Phạm vi liên quan\nsrc/cart/total.dart\nsrc/cart/summary.dart"
                    .into(),
            cfg: Some(a.form.clone()),
            ..Default::default()
        })
    }
    for j in &mut a.data.jobs[2..4] {
        j.name = "Trang quản trị".into();
        j.list = "45129".into();
    }
    a.selected = a.data.jobs[0].id.clone();
    a.data.jobs[0].tester_brief="Nhờ bạn xác nhận cách tính tổng tiền khi đơn hàng có mã giảm giá.\n1. Giảm giá áp dụng trước hay sau thuế?\n2. Phí vận chuyển có được tính vào số tiền được giảm không?".into();
    a.data.jobs[0].report="## Phạm vi thay đổi\n\nKiểm tra **tổng tiền đơn hàng** ở giỏ hàng và bước thanh toán.\n\n### Cần xác nhận\n\n- Thứ tự áp dụng thuế và giảm giá.\n- Cách tính phí vận chuyển.\n\n### Vị trí cần kiểm tra\n\nĐối chiếu `cart/total.dart` với giá trị trả về từ máy chủ.".into();
    a.data.jobs[0].phase = Info;
    refresh_preview(&mut a);
    render(&a, "tasks", 1160, 790);
    a.size = iced::Size::new(1440., 900.);
    render(&a, "tasks-wide", 1440, 900);
    a.dark = true;
    render(&a, "tasks-dark", 1440, 900);
    a.dark = false;
    a.size = iced::Size::new(840., 600.);
    render(&a, "narrow", 840, 600);
    let original = a.data.jobs[0].clone();
    a.data.jobs[0].title =
        "Android – Hiển thị sai tổng tiền đơn hàng sau khi áp dụng mã giảm giá vận chuyển".into();
    a.data.jobs[0].phase = Analyze;
    a.data.jobs[0].deadline = now().saturating_sub(86_400_000);
    a.data.jobs[0].error = "CLI lỗi. Kiểm tra kết nối, hạn mức hoặc tệp đính kèm.".into();
    update(&mut a, Msg::TaskScope("32456".into()));
    render(&a, "claude-retry", 840, 600);
    assert!(matches!(
        click_test_view(&a, 751., 526.).as_slice(),
        [Msg::Go(Action::ScanChat(id))] if id == &a.selected
    ));
    a.data.jobs[0] = original;
    render(&a, "focused", 840, 600);
    update(&mut a, Msg::TaskScope(String::new()));
    update(&mut a, Msg::TaskTab(TaskTab::Analysis));
    render(&a, "markdown", 940, 740);
    update(&mut a, Msg::TaskTab(TaskTab::Overview));
    render(&a, "brief", 840, 600);
    a.data.jobs[0].analysis_scope = analysis::scope(&a.data.jobs[0], &a.data.projects[0]);
    a.data.jobs[0].analysis_session = "demo".into();
    let prior = a.data.jobs[0].tester_brief.clone();
    a.data.jobs[0].tester_brief =
        "Cần xác định thứ tự tính thuế.\n1. Áp dụng giảm giá trước hay sau thuế?".into();
    refresh_preview(&mut a);
    render(&a, "analysis-chat", 840, 600);
    for (x, tab) in [
        (308., TaskTab::Overview),
        (400., TaskTab::Analysis),
        (480., TaskTab::Notes),
        (554., TaskTab::QaScenario),
        (638., TaskTab::ClickUp),
        (708., TaskTab::History),
    ] {
        let result = click_test_view(&a, x, 194.);
        assert!(
            matches!(result.as_slice(),[Msg::TaskTab(actual)] if *actual==tab),
            "{tab:?} {result:?}"
        );
    }
    a.size = iced::Size::new(1160., 790.);
    render(&a, "tester-actions", 1160, 790);
    assert!(matches!(
        click_test_content(view(&a), a.size, 1070., 510.).as_slice(),
        [Msg::Confirm(id)] if id == "ask-tester"
    ));
    a.size = iced::Size::new(840., 600.);
    assert!(
        matches!(click_test_view(&a,750.,280.).as_slice(),[Msg::OpenTerm(id)] if id==&a.selected)
    );
    update(&mut a, Msg::TaskTab(TaskTab::ClickUp));
    render(&a, "clickup", 840, 600);
    update(&mut a, Msg::TaskTab(TaskTab::Notes));
    render(&a, "notes-clean", 840, 600);
    for (x, expected) in [(595., false), (735., true)] {
        let messages = click_test_view(&a, x, 525.);
        assert!(matches!(messages.as_slice(), [Msg::Go(Action::Note(id, _, _, reanalyze))]
            if id == &a.selected && *reanalyze == expected), "{expected}: {messages:?}");
    }
    update(&mut a, Msg::TaskTab(TaskTab::Overview));
    a.data.jobs[0].tester_brief = prior;
    refresh_preview(&mut a);
    a.data.jobs[0].task_tester = "123456".into();
    update(&mut a, Msg::Confirm("ask-tester".into()));
    render(&a, "ask", 840, 740);
    update(&mut a, Msg::Confirm(String::new()));
    a.notes.insert(
        a.selected.clone(),
        text_editor::Content::with_text(
            "1. Áp dụng giảm giá trước thuế.\n2. Không giảm phí vận chuyển.",
        ),
    );
    update(&mut a, Msg::TaskTab(TaskTab::Notes));
    render(&a, "notes", 990, 760);
    update(&mut a, Msg::TaskTab(TaskTab::Overview));
    a.notes.remove(&a.selected);
    refresh_preview(&mut a);
    a.activity = Some(analysis::Activity {
        phase: "Phân tích",
        entry: None,
        partial: String::new(),
        id: a.selected.clone(),
        started: Instant::now() - Duration::from_secs(24),
        files: 0,
        matches: 0,
        detail: "Architect · Opus · Chỉ đọc dự án".into(),
        stage: "Đã gửi yêu cầu · Đang chờ Claude CLI".into(),
        execution: None,
        qa_skip: None,
    });
    a.busy = true;
    render(&a, "progress", 840, 600);
    let h = a.sessions.entry(a.selected.clone()).or_default();
    for line in ["14:25:01  ·  Lập trình\nRead  src/checkout.ts","14:25:03  ·  Lập trình\nClaude\nTôi sẽ tính giảm giá trước thuế và giữ nguyên phí vận chuyển.","14:25:05  ·  Lập trình\nEdit  src/checkout.ts\n− const total = subtotal + tax - discount;\n+ const total = discounted + tax + shipping;","14:25:08  ·  Lập trình\nBash\n$ npm test -- checkout"] {h.push(line.into());}
    let live = a.activity.as_mut().unwrap();
    live.phase = "Lập trình";
    live.stage = "Claude · Lập trình".into();
    live.detail = "Developer".into();
    live.execution = Some((Run, a.data.jobs[0].revision));
    let old = a.data.jobs[0].clone();
    a.data.jobs[0].phase = Run;
    a.data.jobs[0].start = 1;
    a.data.jobs[0].cfg.as_mut().unwrap().agent = "/opt/homebrew/bin/claude".into();
    render(&a, "running", 840, 600);
    update(&mut a, Msg::TaskTab(TaskTab::History));
    render(&a, "session", 1100, 790);
    a.activity = None;
    a.busy = false;
    a.data.jobs[0].session = "dev".into();
    a.data.jobs[0].phase = Review;
    a.data.jobs[0].output="Đã cập nhật cách tính tổng tiền sau giảm giá và kiểm tra phí vận chuyển. 12 bài kiểm thử đạt.".into();
    a.data.jobs[0].cfg.as_mut().unwrap().branch = "main".into();
    let key = a.selected.clone();
    update(&mut a, Msg::Session(key, false));
    render(&a, "git", 840, 650);
    update(&mut a, Msg::TaskTab(TaskTab::Overview));
    render(&a, "review", 840, 600);
    a.data.jobs[0] = old;
    a.sessions.clear();
    a.activity = None;
    a.busy = false;
    update(&mut a, Msg::Page(true));
    a.data.jobs.push(Job {
        id: "THS-200".into(),
        list: "45129".into(),
        name: "Trang quản trị".into(),
        ..Default::default()
    });
    render(&a, "links", 940, 740);
    render(&a, "compact_links", 840, 600);
    update(&mut a, Msg::ProjectSection(ProjectSection::Build));
    render(&a, "android", 990, 850);
    let android_form = a.form.clone();
    project_type::set(&mut a.form, "backend");
    update(&mut a, Msg::ProjectSection(ProjectSection::Environment));
    if let Some(project) = a.data.projects.iter_mut().find(|p| p.id == a.form.id) {
        project.environments.push(environment::Profile {
            id: "staging".into(),
            name: "Staging".into(),
            host: "127.0.0.1".into(),
            server_port: "2222".into(),
            database_host: "127.0.0.1".into(),
            database_port: "5432".into(),
            ..Default::default()
        });
        project.active_environment = "staging".into();
    }
    render(&a, "project-environment", 990, 720);
    a.form = android_form;
    update(&mut a, Msg::ProjectSection(ProjectSection::Qa));
    render(&a, "project-qa", 990, 720);
    update(&mut a, Msg::Accounts);
    render(&a, "roles", 840, 620);
    update(&mut a, Msg::Agents);
    update(&mut a, Msg::AgentPreset);
    render(&a, "agents", 840, 600);
}
#[test]
fn per_task_drafts_and_privacy() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    update(&mut a, Msg::Select("a".into()));

    update(&mut a, Msg::Set(12, "ghi chú".into()));
    update(&mut a, Msg::Select("b".into()));

    assert!(!a.drafts.contains_key("b"));
    update(&mut a, Msg::Set(11, "task".into()));
    update(&mut a, Msg::Edit("9".into()));
    assert_eq!(a.query, "");
    update(&mut a, Msg::Set(17, "dummy".into()));
    update(&mut a, Msg::Set(14, "fake-token".into()));
    update(&mut a, Msg::Page(false));
    assert!(a.token.is_empty() && a.pass.is_empty());
    assert_eq!(a.query, "task");
    assert_eq!(a.drafts["a"], "ghi chú");
}

#[test]
#[ignore = "Export the animated mascot and macOS icon"]
fn export_bot() {
    let mut gif = gif::Encoder::new(
        std::fs::File::create("docs/taskbot.gif").unwrap(),
        360,
        230,
        &[],
    )
    .unwrap();
    gif.set_repeat(gif::Repeat::Infinite).unwrap();
    let mut cache = Default::default();
    for i in 0..80 {
        let cursor = if (12..54).contains(&i) {
            mouse::Cursor::Available(iced::Point::new(300. - (i - 12) as f32 * 6., 88.))
        } else {
            mouse::Cursor::Unavailable
        };
        let mut pix = raster_with_cursor(
            container(bot::avatar(i as f32 / 20., true, false, cyan(), 217.))
                .center(Fill)
                .style(|_| container::Style {
                    background: Some(iced::color!(0xe1f6ff).into()),
                    ..Default::default()
                })
                .into(),
            360,
            230,
            1.,
            &mut cache,
            cursor,
            i == 29,
        );
        if i == 32 {
            pix.save_png("target/ui/smile.png").unwrap();
        }
        let mut frame = gif::Frame::from_rgba_speed(360, 230, pix.data_mut(), 15);
        frame.delay = 5;
        gif.write_frame(&frame).unwrap();
    }
    let icon = container(bot::dock_icon()).center(Fill).style(style::hero);
    let mut pix = raster(icon.into(), 1024, 1024, 16.);
    for y in 0..1024i32 {
        for x in 0..1024i32 {
            let dx = ((x - 512).abs() - 235).max(0);
            let dy = ((y - 512).abs() - 235).max(0);
            if dx * dx + dy * dy > 276 * 276 {
                let offset = ((y * 1024 + x) * 4) as usize;
                pix.data_mut()[offset..offset + 4].fill(0);
            }
        }
    }
    pix.save_png("target/ui/icon.png").unwrap();
}

#[test]
fn motion_and_pause() {
    let mut app = empty(mpsc::channel().0, mpsc::channel().1);
    let frame = |t| raster(bot::avatar(t, true, true, cyan(), 96.), 158, 96, 1.);
    assert_ne!(frame(0.).data(), frame(1.).data());
    update(&mut app, Msg::Motion);
    let stopped = app.t;
    update(&mut app, Msg::Tick);
    assert_eq!(stopped, app.t);
    update(&mut app, Msg::Motion);
    update(&mut app, Msg::Tick);
    assert!(app.t >= 0.);
}

fn click_test_view(a: &App, x: f32, y: f32) -> Vec<Msg> {
    click_test_content(view(a), iced::Size::new(840., 600.), x, y)
}

fn click_test_content(content: Element<'_, Msg>, size: iced::Size, x: f32, y: f32) -> Vec<Msg> {
    use iced::{
        mouse::{Button, Cursor, Event as Mouse},
        Event,
    };
    let mut r = preview_renderer();
    let mut ui = iced_runtime::UserInterface::build(content, size, Default::default(), &mut r);
    let mut messages = Vec::new();
    let cursor = Cursor::Available(iced::Point::new(x, y));
    let _ = ui.update(
        &[
            Event::Mouse(Mouse::ButtonPressed(Button::Left)),
            Event::Mouse(Mouse::ButtonReleased(Button::Left)),
        ],
        cursor,
        &mut r,
        &mut iced_tiny_skia::core::clipboard::Null,
        &mut messages,
    );
    messages
}
#[test]
fn clickup_link_uses_the_selected_task() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.busy = false;
    a.data.team = "123".into();
    for id in ["abc123", "def456"] {
        a.data.jobs.push(Job {
            id: id.into(),
            title: "Kiểm tra liên kết".into(),
            phase: Analyze,
            ..Default::default()
        });
        update(&mut a, Msg::Select(id.into()));
        let messages = click_test_content(view(&a), a.size, 995., 80.);
        assert!(matches!(messages.as_slice(), [Msg::OpenClickUp(task)] if task == id));
    }
    assert_eq!(clickup_task_url("abc123").as_deref(), Some("https://app.clickup.com/t/abc123"));
    assert!(clickup_task_url("../abc123").is_none());
}

#[test]
fn onboarding_clicks() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.busy = false;
    let events = click_test_view(&a, 155., 396.);
    assert!(matches!(events.as_slice(), [Msg::Setup]));
    let _ = dispatch(&mut a, Msg::Setup);
    assert!(click_test_view(&a, 720., 408.).is_empty());

    update(&mut a, Msg::Set(14, "test-only".into()));
    assert!(matches!(
        click_test_view(&a, 720., 408.).as_slice(),
        [Msg::Connect]
    ));
    assert!(matches!(
        click_test_view(&a, 500., 408.).as_slice(),
        [Msg::Page(false)]
    ));
    update(&mut a, Msg::Page(false));
    assert!(a.token.is_empty() && !a.setup);
    assert!(matches!(
        click_test_view(&a, 767., 585.).as_slice(),
        [Msg::Motion]
    ));
}
#[test]
fn motion_idle_in_background() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.t = 1.45;
    let main = iced::window::Id::unique();
    a.pet.main = Some(main);
    update(&mut a, Msg::Focus(main, false));
    update(&mut a, Msg::Tick);
    assert_eq!(a.t, 1.45);
    update(&mut a, Msg::Focus(main, true));
    let next = a.last_frame + Duration::from_millis(42);
    animate(&mut a, next);
    assert!((a.t - 1.492).abs() < 0.001);
}

#[test]
fn animation_continues_from_paused_frame() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.t = 2.1;
    let main = iced::window::Id::unique();
    a.pet.main = Some(main);
    update(&mut a, Msg::Focus(main, false));
    let later = a.last_frame + Duration::from_secs(100);
    animate(&mut a, later);
    assert_eq!(a.t, 2.1);
    update(&mut a, Msg::Focus(main, true));
    let next = a.last_frame + Duration::from_millis(42);
    animate(&mut a, next);
    assert!((a.t - 2.142).abs() < 0.001);
    update(&mut a, Msg::Motion);
    let paused = a.t;
    let later = a.last_frame + Duration::from_secs(30);
    animate(&mut a, later);
    update(&mut a, Msg::Motion);
    assert_eq!(paused, a.t);
}
#[test]
fn workspace_change_requires_valid_token() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.busy = false;
    update(&mut a, Msg::Set(14, "test-only".into()));
    assert!(can_connect(&a));
    let w = Workspace {
        name: "Development".into(),
        id: "99".into(),
    };
    a.data.choices = vec![
        w.clone(),
        Workspace {
            name: "QA".into(),
            id: "77".into(),
        },
    ];
    assert!(!can_connect(&a));
    update(&mut a, Msg::Choose(w));
    assert!(can_connect(&a));
    update(&mut a, Msg::Set(14, "new".into()));
    assert!(a.data.choices.is_empty() && a.chosen.is_none());
}

#[test]
fn task_options_do_not_follow_selection() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    update(&mut a, Msg::Option("a".into(), 0, "Coding".into()));
    update(&mut a, Msg::Option("b".into(), 2, "42".into()));
    assert!(a.options["a"].tester.is_empty());
    assert!(a.options["b"].active.is_empty());
    update(&mut a, Msg::Set(1, "c:/test-repo".into()));
    update(&mut a, Msg::ProjectSection(ProjectSection::Build));
    update(&mut a, Msg::ProjectSection(ProjectSection::Environment));
    assert_eq!(a.form.repo, "c:/test-repo");
    update(&mut a, Msg::Edit("123".into()));
    assert_eq!(a.project_section, ProjectSection::Overview);
    assert_eq!(a.form.id, "123");
}

#[test]
fn repo_selection_detects_android_without_showing_server_settings() -> anyhow::Result<()> {
    let temporary = tempfile::tempdir()?;
    let root = temporary.path();
    std::fs::create_dir(root.join(".git"))?;
    std::fs::create_dir(root.join("app"))?;
    std::fs::write(root.join("app/build.gradle.kts"), r#"plugins { id("com.android.application") }"#)?;
    let mut project = Project::default();
    set_project_repo(&mut project, root.display().to_string());
    assert!(project.android());
    assert_eq!(project.apk_dir, android::suggested(&project.repo));
    assert!(!ProjectSection::Environment.available(&project));
    project_type::set(&mut project, "backend");
    assert!(ProjectSection::Environment.available(&project));
    Ok(())
}

#[test]
fn project_badges_follow_saved_links() {
    let mut data = Data::default();
    let job = Job {
        list: "18".into(),
        name: "Mobile".into(),
        ..Default::default()
    };
    data.jobs = vec![job.clone(), job];
    assert_eq!(link_choices(&data).len(), 1);
    assert!(!link_choices(&data)[0].linked);
    data.projects.push(blank("18"));
    assert!(link_choices(&data)[0].linked);
    data.projects.clear();
    assert!(!link_choices(&data)[0].linked);
    data.projects.push(blank("folder:9"));
    for job in &mut data.jobs {
        job.list = "folder:9".into();
        job.keys = vec!["18".into(), "folder:9".into()];
    }
    let choices = link_choices(&data);
    assert_eq!(choices.len(), 2);
    assert!(choices.iter().any(|choice| choice.id == "folder:9" && choice.linked));
    assert!(choices.iter().any(|choice| choice.id == "18" && !choice.linked));
}

#[test]
fn live_scan_reports_real_counts_and_clears_on_result() {
    let (tx, rx) = mpsc::channel();
    let (events, progress) = mpsc::channel();
    let mut a = empty(mpsc::channel().0, rx);
    a.events = progress;
    a.busy = true;
    std::thread::spawn(move || {
        analysis::observe(events);
        let dir = engine::home().join("progress-test");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("one.rs"), "testcart").unwrap();
        std::fs::write(dir.join("two.rs"), "other").unwrap();
        let mut j = Job {
            id: "abc".into(),
            desc: "testcart".into(),
            ..Default::default()
        };
        j.analyze(&Project {
            repo: dir.display().to_string(),
            ..Default::default()
        })
        .unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    })
    .join()
    .unwrap();
    update(&mut a, Msg::Tick);
    let live = a.activity.as_ref().unwrap();
    assert_eq!((live.id.as_str(), live.files, live.matches), ("abc", 2, 1));
    tx.send((Data::default(), "OK".into(), false)).unwrap();
    update(&mut a, Msg::Tick);
    assert!(a.activity.is_none());
}

#[test]
fn switching_tasks_refreshes_report() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    for key in ["one", "two"] {
        a.data.jobs.push(Job {
            id: key.into(),
            report: format!("## {key}"),
            tester_brief: key.into(),
            ..Default::default()
        });
        update(&mut a, Msg::Select(key.into()));
        assert_eq!(a.preview.brief, key);
        assert!(a.tab == TaskTab::Overview && !a.preview.copied);
        update(&mut a, Msg::TaskTab(TaskTab::Analysis));
        a.preview.copied = true;
    }
}

#[test]
fn multiline_notes_follow_selected_task() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    for id in ["a", "b"] {
        a.data.jobs.push(Job {
            id: id.into(),
            note: format!("task {id}"),
            phase: Info,
            ..Default::default()
        })
    }
    update(&mut a, Msg::Select("a".into()));
    update(
        &mut a,
        Msg::NoteEdit(
            "a".into(),
            text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
                "line 1\nline 2".into(),
            ))),
        ),
    );
    update(&mut a, Msg::Select("b".into()));
    assert_eq!(a.notes["b"].text().trim(), "task b");
    update(&mut a, Msg::Select("a".into()));
    assert!(a.notes["a"].text().contains("line 1\nline 2"));
}

#[test]
#[cfg(target_os = "macos")]
fn vietnamese_ime_in_note() {
    use iced_tiny_skia::core::{
        mouse::{Button, Cursor, Event as Mouse},
        Event,
    };
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.notes.insert("task".into(), text_editor::Content::new());
    let mut events = vec![
        Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        Event::Mouse(Mouse::ButtonReleased(Button::Left)),
    ];
    let mut ime = crate::ime_test::Composition::default();
    use crate::vietnamese_test::commit_text;
    let source = "com.apple.inputmethod.VietnameseSimpleTelex";
    let first = commit_text("Tie\u{302}\u{301}ng".into(), source, true);
    let second = commit_text("Việt ".into(), source, true);
    assert_eq!(commit_text("dấu".into(), source, false), "dấu");
    assert_eq!(commit_text("字".into(), "other", true), "字");
    for (text, commit) in [
        ("Ti", false),
        ("Tiê", false),
        ("Tiế", false),
        ("Tiếng", false),
        ("", false),
        (first.as_str(), true),
        ("Việt", false),
        ("", false),
        (second.as_str(), true),
        ("có dấu", true),
    ] {
        ime.change(text, commit, |e| events.push(e));
    }
    let mut r = preview_renderer();
    let mut ui: iced_runtime::UserInterface<Msg, iced::Theme, iced::Renderer> =
        iced_runtime::UserInterface::build(
            text_editor(&a.notes["task"])
                .height(100)
                .on_action(|event| Msg::NoteEdit("task".into(), event)),
            iced::Size::new(360., 120.),
            Default::default(),
            &mut r,
        );
    let mut msgs = vec![];
    let _ = ui.update(
        &events,
        Cursor::Available(iced::Point::new(12., 14.)),
        &mut r,
        &mut iced_tiny_skia::core::clipboard::Null,
        &mut msgs,
    );
    drop(ui);
    for m in msgs {
        update(&mut a, m);
    }
    assert_eq!(a.notes["task"].text().trim(), "Tiếng Việt có dấu");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn terminal_preview() {
    std::fs::create_dir_all("target/ui").unwrap();
    let mut parser = vt100::Parser::default();
    parser.process(
        concat!(
            "\x1b[38;5;209m  Claude Code\x1b[0m    THS-100\r\n\r\n",
            "  › Giải thích thay đổi ở màn hình thanh toán.\r\n\r\n",
            "  \x1b[32m●\x1b[0m Read(src/checkout.ts)\r\n\r\n",
            "  Tôi đã tách phần giảm giá khỏi phí vận chuyển. Thuế được tính trên\r\n",
            "  giá trị hàng sau khi giảm.\r\n\r\n",
            "  \x1b[32m●\x1b[0m Update(src/checkout.ts)\r\n",
            "    \x1b[31m− const total = subtotal + tax - discount;\x1b[0m\r\n",
            "    \x1b[32m+ const total = discounted + tax + shipping;\x1b[0m\r\n\r\n",
            "  \x1b[32m●\x1b[0m Bash(npm test -- checkout)\r\n",
            "    12 tests passed\r\n\r\n",
            "  › Thêm test khi đơn hàng được miễn phí vận chuyển"
        )
        .as_bytes(),
    );
    let ui = terminal::screen_view(
        parser.screen(),
        "THS-100",
        "Hiển thị sai tổng tiền đơn hàng",
        false,
        false,
    );
    raster(ui, 840, 600, 1.)
        .save_png("target/ui/terminal.png")
        .unwrap();
}

#[test]
fn terminal_waits_for_execution() {
    let (tx, actions) = mpsc::channel();
    let (out, rx) = mpsc::channel();
    let mut a = empty(tx, rx);
    a.selected = "test".into();
    a.busy = true;
    update(&mut a, Msg::OpenTerm("test".into()));
    assert!(actions.try_recv().is_err());
    update(&mut a, Msg::OpenTerm("test".into()));
    assert!(a.queued.is_none());
    update(&mut a, Msg::OpenTerm("test".into()));
    let job = Job {
        id: "test".into(),
        start: 1,
        session: "cli".into(),
        phase: Review,
        revision: 5,
        cfg: Some(Project {
            agent: "/opt/homebrew/bin/claude".into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    out.send((
        Data {
            jobs: vec![job],
            ..Default::default()
        },
        "OK".into(),
        false,
    ))
    .unwrap();
    update(&mut a, Msg::Tick);
    assert!(matches!(actions.try_recv(),Ok(Action::Terminal(id,5,_)) if id=="test"));
}

#[test]
fn project_list_order_and_fold() {
    let make = |id: &str, phase, deadline| Job {
        id: id.into(),
        phase,
        deadline,
        ..Default::default()
    };
    let jobs = [
        make("T10", Info, 12),
        make("T2", Info, 12),
        make("T4", Done, 1),
        make("T5", Ready, 0),
        make("T3", Info, 5),
    ];
    let mut rows = jobs.iter().collect::<Vec<_>>();
    sort_tasks(&mut rows, "Ưu tiên", Some("T5"));
    assert_eq!(
        rows.iter().map(|j| j.id.as_str()).collect::<Vec<_>>(),
        ["T5", "T3", "T2", "T10", "T4"]
    );
    sort_tasks(&mut rows, "Hạn gần", None);
    assert_eq!(rows.last().unwrap().id, "T5");
    sort_tasks(&mut rows, "ID", None);
    assert_eq!(rows.last().unwrap().id, "T10");
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    update(&mut a, Msg::Fold("123".into()));
    assert!(a.collapsed.contains("123"));
    update(&mut a, Msg::Fold("123".into()));
    assert!(a.collapsed.is_empty());
}

#[test]
fn pet_notifications() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    a.data = Data {
        team: "demo".into(),
        synced: 1,
        jobs: vec![Job {
            id: "one".into(),
            title: "Kiểm tra đơn hàng".into(),
            name: "Bán hàng".into(),
            remote: "Open".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(a.pet.sync(&Data::default(), &a.data), 0);
    for status in ["Testing", "Review", "Closed"] {
        let previous = a.data.clone();
        a.data.synced += 1;
        a.data.jobs[0].remote = status.into();
        assert_eq!(a.pet.sync(&previous, &a.data), 1);
        assert_eq!(
            a.pet.alerts[0].message(),
            format!("Đã chuyển sang {status}")
        );
    }
    assert_eq!(a.pet.alerts.len(), 3);
    assert!(a
        .pet
        .alerts
        .windows(2)
        .all(|pair| pair[0].key > pair[1].key));
    let mut unchanged = a.data.clone();
    unchanged.synced += 1;
    assert_eq!(a.pet.sync(&a.data, &unchanged), 0);
    assert_eq!(a.pet.alerts.len(), 3);

    let appeared = Instant::now();
    a.pet.show_bubble(appeared);
    std::fs::create_dir_all("target/ui").unwrap();
    raster(pet::compact(&a), 496, 384, 2.)
        .save_png("target/ui/pet.png")
        .unwrap();
    let size = iced::Size::new(248., 192.);
    let key = a.pet.alerts[0].key;
    a.pet.expire_bubble(appeared + Duration::from_secs(5));
    assert!(matches!(
        click_test_content(pet::compact(&a), size, 226., 70.).as_slice(),
        [Msg::DismissPetNotice(id)] if *id == key
    ));
    update(&mut a, Msg::DismissPetNotice(key));
    assert!(click_test_content(pet::compact(&a), size, 120., 70.).is_empty());
    assert_eq!(a.pet.alerts.len(), 3);

    a.pet.show_bubble(appeared);
    a.pet.expire_bubble(appeared + Duration::from_secs(6));
    assert!(click_test_content(pet::compact(&a), size, 120., 70.).is_empty());
    assert_eq!(a.pet.alerts.len(), 3);
    assert!(matches!(
        click_test_content(pet::compact(&a), size, 201., 145.).as_slice(),
        [Msg::PetInbox]
    ));
    let _ = dispatch(&mut a, Msg::PetInbox);
    assert!(a.pet.expanded);

    let _ = dispatch(&mut a, Msg::PetRead("one".into(), Some(key)));
    assert_eq!(a.selected, "one");
    assert_eq!(a.pet.alerts.len(), 2);
    update(&mut a, Msg::ClearInbox);
    assert!(a.pet.alerts.is_empty());
}

#[test]
fn scope_matches_project_id_and_keeps_notes() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    for (id, list, phase) in [("a", "10", Ready), ("b", "20", Wait), ("c", "20", Info)] {
        a.data.jobs.push(Job {
            id: id.into(),
            list: list.into(),
            name: "Mobile".into(),
            phase,
            ..Default::default()
        });
    }
    update(&mut a, Msg::Select("a".into()));
    a.notes
        .insert("a".into(), text_editor::Content::with_text("bản nháp"));
    update(&mut a, Msg::Fold("20".into()));
    update(&mut a, Msg::TaskScope("20".into()));
    assert_eq!(a.selected, "c");
    assert!(a.collapsed.is_empty());
    let _ = dispatch(&mut a, Msg::PetRead("a".into(), None));
    assert!(a.scope_key.is_empty());
    assert_eq!(a.selected, "a");
    assert_eq!(a.notes["a"].text().trim(), "bản nháp");
}

fn preview_renderer() -> iced::Renderer {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let mut fonts = iced_tiny_skia::graphics::text::font_system()
            .write()
            .unwrap();
        for font in style::FONTS {
            fonts.load_font(font.into());
        }
    });
    iced::Renderer::new(style::BODY, iced::Pixels(16.))
}

#[cfg(windows)]
#[test]
fn pet_body_press_and_motion() {
    let mut a = empty(mpsc::channel().0, mpsc::channel().1);
    let size = iced::Size::new(248., 192.);
    let first = raster(pet::compact(&a), 248, 192, 1.);
    a.t = 1.;
    assert_ne!(first.data(), raster(pet::compact(&a), 248, 192, 1.).data());
    for enabled in [true, false] {
        a.motion = enabled;
        assert!(matches!(
            click_test_content(pet::compact(&a), size, 100., 145.).as_slice(),
            [Msg::PetPress(true)]
        ));
    }
}

#[cfg(windows)]
#[test]
#[ignore = "Render one full cycle of the Windows pet"]
fn export_windows_pet() {
    std::fs::create_dir_all("target/ui").unwrap();
    let file = std::fs::File::create("target/ui/NeuraTask-Pet.gif").unwrap();
    let mut gif = gif::Encoder::new(file, 306, 188, &[]).unwrap();
    gif.set_repeat(gif::Repeat::Infinite).unwrap();
    for i in 0..100 {
        let pet = container(bot::floating(i as f32 / 25., true, false, cyan(), 94.))
            .center(Fill)
            .style(|_| container::Style {
                background: Some(iced::color!(0xeaf7ff).into()),
                ..Default::default()
            });
        let mut pix = raster(pet.into(), 306, 188, 2.);
        if i % 12 == 0 {
            pix.save_png(format!("target/ui/pet-{i}.png")).unwrap();
        }
        let mut frame = gif::Frame::from_rgba_speed(306, 188, pix.data_mut(), 10);
        frame.delay = 4;
        gif.write_frame(&frame).unwrap();
    }
}

#[test]
fn pet_canvas_damage_tracks_window_position() {
    let layers = |t| {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        a.t = t;
        let mut r = preview_renderer();
        let mut ui = iced_runtime::UserInterface::build(
            pet::compact(&a), iced::Size::new(248., 192.), Default::default(), &mut r,
        );
        let _ = ui.draw(&mut r, &style::theme(), &renderer::Style::default(), mouse::Cursor::Unavailable);
        r.layers().to_vec()
    };
    let before = layers(0.);
    let after = layers(1.);
    let changed = before.iter().zip(&after)
        .flat_map(|(old, new)| iced_tiny_skia::Layer::damage(old, new));
    assert!(changed.into_iter().any(|rect| rect.contains(iced::Point::new(100., 145.))),
        "incremental repaint skipped the floating cat");
}

#[test]
fn pet_close_cannot_pause_restored_window() {
    let mut app = empty(mpsc::channel().0, mpsc::channel().1);
    let main = iced::window::Id::unique();
    let pet = iced::window::Id::unique();
    app.pet.main = Some(main);
    app.pet.floating = Some(pet);
    update(&mut app, Msg::Focus(main, false));
    let _ = pet::restore(&mut app);
    update(&mut app, Msg::Focus(main, true));
    update(&mut app, Msg::Focus(pet, false));
    assert!(app.focused);
    let next = app.last_frame + Duration::from_millis(16);
    animate(&mut app, next);
    assert!(app.t > 0.);
}

#[test]
fn account_without_runner() {
    let (tx, commands) = mpsc::channel();
    let (_worker, rx) = mpsc::channel();
    let mut a = empty(tx, rx);
    a.data.team = "demo".into();
    a.data.synced = now();
    a.data.projects.push(blank("123"));
    update(&mut a, Msg::Edit("123".into()));
    update(&mut a, Msg::Accounts);
    for (field, value) in [(15, " QA "), (16, " demo "), (17, "example")] {
        update(&mut a, Msg::Set(field, value.into()));
    }
    update(&mut a, Msg::Account);
    assert!(!a.pass.is_empty());
    a.busy = false;
    a.status.clear();
    a.size = iced::Size::new(840., 620.);
    render(&a, "account-save", 840, 620);
    assert!(matches!(click_test_content(view(&a), a.size, 726., 544.).as_slice(), [Msg::Account]));
    update(&mut a, Msg::Account);
    assert!(a.pass.is_empty());
    assert!(matches!(commands.try_recv(), Ok(Action::Account(id, role, user, _))
        if id == "123" && role == "QA" && user == "demo"));
    let p = &mut a.data.projects[0];
    p.register_role("QA".into());
    p.register_role("QA".into());
    let restored: Project = serde_json::from_str(&serde_json::to_string(p).unwrap()).unwrap();
    assert_eq!(restored.pending_roles, ["QA"]);
    assert!(restored.roles.is_empty());
}

#[test]
fn analysis_notifications_and_quick_run() {
    let (tx, commands) = mpsc::channel();
    let (worker, rx) = mpsc::channel();
    let mut a = empty(tx, rx);
    a.data.team = "demo".into();
    a.data.synced = now();
    a.data.projects.push(blank("123"));
    let mut data = a.data.clone();
    for (id, title, phase) in [
        ("A", "Sửa lỗi hiển thị tổng tiền đơn hàng", Ready),
        ("B", "Điều chỉnh cách tính phí giao hàng", Info),
    ] {
        data.jobs.push(Job {
            id: id.into(), title: title.into(), phase, list: "123".into(),
            name: "Bán hàng".into(), revision: 3, analysis_revision: Some(3),
            report: "Kiểm tra cách tính tổng tiền.".into(),
            tester_brief: "Cần xác nhận phạm vi.\n1. Đơn nội thành có được miễn phí giao hàng?".into(),
            ..Default::default()
        });
    }
    worker.send((data.clone(), "Đã đồng bộ".into(), false)).unwrap();
    poll_background(&mut a);
    let results = |a: &App| a.pet.alerts.iter().filter(|alert|
        matches!(alert.change, pet::Change::Analyzed { .. })).count();
    assert_eq!(results(&a), 2);
    assert!(commands.try_recv().is_err());
    let ready = a.pet.alerts[0].key;
    let info = a.pet.alerts[1].key;
    let existing = Job {
        id: "C".into(), title: "Quy tắc phí đã có".into(), phase: Ready, list: "123".into(),
        analysis_revision: Some(1), revision: 1, analysis_already_implemented: true,
        ..Default::default()
    };
    let mut with_existing = data.clone();
    with_existing.jobs.push(existing);
    let mut existing_app = empty(mpsc::channel().0, mpsc::channel().1);
    existing_app.data = with_existing.clone();
    assert_eq!(existing_app.pet.analysis_results(&data, &with_existing, false), 1);
    let alert = &existing_app.pet.alerts[0];
    assert!(alert.message().contains("Không cần sửa mã"));
    assert!(pet::quick_action(&existing_app, alert).is_none());
    existing_app.pet.announce(1);
    raster(pet::compact(&existing_app), 496, 384, 2.)
        .save_png("target/ui/pet-already-implemented.png").unwrap();
    assert!(a.pet.alerts[1].message().contains("miễn phí giao hàng?"));
    worker.send((data.clone(), "Đã đồng bộ".into(), false)).unwrap();
    poll_background(&mut a);
    assert_eq!(results(&a), 2);
    assert!(matches!(click_test_content(pet::compact(&a), iced::Size::new(248., 192.), 180., 78.).as_slice(),
        [Msg::QuickRun(k)] if *k == ready));
    assert!(matches!(click_test_content(view(&a), iced::Size::new(1160., 790.), 1070., 710.).as_slice(),
        [Msg::QuickRun(k)] if *k == ready));
    render(&a, "analysis-ready", 1160, 790);
    raster(pet::compact(&a), 496, 384, 2.).save_png("target/ui/pet-ready.png").unwrap();
    a.pet.expanded = true;
    a.motion = false;
    a.size = iced::Size::new(980., 690.);
    render(&a, "analysis-inbox", 980, 690);
    assert!(matches!(click_test_content(view(&a), a.size, 892., 214.).as_slice(),
        [Msg::QuickRun(k)] if *k == ready));
    a.pet.expanded = false;
    a.size = iced::Size::new(1160., 790.);
    a.pet.expire_bubble(Instant::now() + Duration::from_secs(13));
    render(&a, "analysis-info", 1160, 790);
    raster(pet::compact(&a), 496, 384, 2.).save_png("target/ui/pet-info.png").unwrap();
    let _ = dispatch(&mut a, Msg::QuickRun(info));
    a.busy = true;
    let _ = dispatch(&mut a, Msg::QuickRun(ready));
    a.busy = false;
    a.notes.insert("A".into(), text_editor::Content::with_text("Chưa lưu"));
    let _ = dispatch(&mut a, Msg::QuickRun(ready));
    a.notes.clear();
    a.data.jobs[0].revision += 1;
    let _ = dispatch(&mut a, Msg::QuickRun(ready));
    assert!(commands.try_recv().is_err());
    a.data = data.clone();
    a.selected = "B".into();
    a.options.entry("A".into()).or_default().active = "Testing".into();
    let _ = dispatch(&mut a, Msg::QuickRun(ready));
    assert!(matches!(commands.try_recv(), Ok(Action::Act(id, 3, _, at, opts))
        if id == "A" && at > 0 && opts.active == "Testing"));
    assert!(a.busy && a.selected == "A");
    a.busy = false;
    let _ = dispatch(&mut a, Msg::QuickRun(ready));
    assert!(commands.try_recv().is_err());
    data.jobs[1].step(Analyze);
    worker.send((data, "Đang phân tích".into(), false)).unwrap();
    poll_background(&mut a);
    assert_eq!(results(&a), 0);
}

#[test]
fn task_progress_follows_the_worker_handoff_to_review_and_qa() {
    let (worker, states) = mpsc::channel();
    let (events, progress) = mpsc::channel();
    let (commands, work) = mpsc::channel();
    let mut app = empty(commands, states);
    app.events = progress;
    app.benchmark = true;
    let mut job = Job {
        id: "stage".into(), title: "Kiểm thử luồng thanh toán".into(), start: 1,
        phase: Run, cfg: Some(Project { apk_dir: "apk".into(), ..Default::default() }),
        ..Default::default()
    };
    app.data.jobs.push(job.clone());

    let coding = analysis::Activity::for_execution(&job, agents::STAGES[agents::CODE]);
    events.send(coding.clone()).unwrap();
    poll_background(&mut app);
    assert_eq!(task_step(&app.data.jobs[0]), 2);
    assert!(app.activity.as_ref().unwrap().applies_to(&app.data.jobs[0]));

    job.step(AwaitChecks);
    worker.send((Data { jobs: vec![job.clone()], ..Default::default() }, String::new(), false)).unwrap();
    poll_background(&mut app);
    assert_eq!(task_step(&app.data.jobs[0]), 3);
    assert!(app.activity.is_none() && !app.busy);
    assert!(work.try_recv().is_err());
    app.benchmark = false;
    let messages = click_test_content(view(&app), app.size, 1035., 718.);
    assert!(matches!(messages.as_slice(), [Msg::Go(Action::Act(id, revision, ..))]
        if id == &job.id && *revision == job.revision), "{messages:?}");
    for message in messages {
        let _ = dispatch(&mut app, message);
    }
    assert!(matches!(work.try_recv(), Ok(Action::Act(id, revision, ..))
        if id == job.id && revision == job.revision));
    app.benchmark = true;

    job.step(Audit);
    worker.send((Data { jobs: vec![job.clone()], ..Default::default() }, String::new(), true)).unwrap();
    events.send(coding).unwrap();
    poll_background(&mut app);
    assert_eq!(task_step(&app.data.jobs[0]), 3);
    assert!(!app.activity.as_ref().unwrap().applies_to(&app.data.jobs[0]));

    job.step(Check);
    let mut qa = analysis::Activity::for_execution(&job, agents::STAGES[agents::QA]);
    qa.stage = "Đang build APK dùng cho QA".into();
    events.send(qa.clone()).unwrap();
    worker.send((Data { jobs: vec![job.clone()], ..Default::default() }, String::new(), true)).unwrap();
    poll_background(&mut app);
    assert_eq!(task_step(&app.data.jobs[0]), 3);
    assert!(app.activity.as_ref().unwrap().applies_to(&app.data.jobs[0]));

    job.step(Tech);
    job.blocked_stage = Some(Audit);
    assert_eq!(task_step(&job), 3);
    job.qa_blocked = true;
    assert_eq!(task_step(&job), 3);
    assert!(!qa.applies_to(&job));
    job.step(Build);
    assert_eq!(task_step(&job), 4);
    assert!(!qa.applies_to(&job));
}

#[test]
fn analysis_notifications_only_for_fresh_results() {
    let mut p = blank("123");
    p.repo = std::env::current_dir().unwrap().join("src").display().to_string();
    let mut job = Job { list: "123".into(), title: "Tính phí".into(), id: "A".into(), ..Default::default() };
    job.analyze(&p).unwrap();
    let mut data = Data { projects: vec![p], jobs: vec![job], ..Default::default() };
    let mut pet = pet::Pet::default();
    assert_eq!(pet.analysis_results(&Data::default(), &data, false), 1);
    let saved: Data = serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
    assert_eq!(pet.analysis_results(&Data::default(), &saved, false), 0);
    data.jobs[0].inactive = true;
    assert_eq!(pet.analysis_results(&Data::default(), &data, false), 0);
    data.jobs[0].inactive = false;
    data.jobs[0].error = "Lỗi".into();
    assert_eq!(pet.analysis_results(&Data::default(), &data, false), 0);
}

#[test]
fn ready_pull_request_alert_opens_the_right_task_link() {
    use crate::pull_requests::Publication;
    let old = Data {
        team: "1".into(),
        me: "2".into(),
        jobs: vec![Job { id: "abc".into(), title: "Kiểm tra APK".into(),
            publication: Publication::Pending, phase: Done, ..Job::default() }],
        ..Data::default()
    };
    let mut new = old.clone();
    new.jobs[0].publication = Publication::Ready("https://bitbucket.org/team/mobile/pull-requests/33".into());
    let mut pet = pet::Pet::default();
    assert_eq!(pet.pull_request_results(&old, &new), 1);
    assert_eq!(pet.pull_request_results(&new, &new), 0);
    let alert = &pet.alerts[0];
    assert_eq!(alert.message(), "PR sẵn sàng để review");
    for compact in [true, false] {
        let opens_pr = [12., 20., 28., 36., 44.].into_iter().any(|y| {
            [240., 260., 280.].into_iter().any(|x| {
                let messages = click_test_content(pet::notice(alert, compact), iced::Size::new(300., 100.), x, y);
                matches!(messages.as_slice(), [Msg::OpenPullRequest(id)] if id == "abc")
            })
        });
        assert!(opens_pr, "No clickable PR button in the compact={compact} alert");
    }
}
