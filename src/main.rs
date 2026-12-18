#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]

mod android;
mod local_delivery;
mod environment;
mod project_type;
mod android_permissions;
mod bot;
mod claude;
mod clickup_watch;
mod credentials;
mod pet;
mod style;
use style::{BOLD, cyan, fg, rose, steel, sub};
mod agents;
mod analysis;
#[cfg(any(windows, target_os = "macos"))]
mod native_terminal;
mod report;
mod roles;
mod session;
mod terminal;
use iced::widget::column;
mod api;
mod engine;
mod evidence;
mod model;
mod pull_requests;
use engine::*;
use iced::{
    widget::*,
    Element,
    Length::{Fill, FillPortion},
    Subscription, Theme,
};
use model::{Phase::*, *};
use std::{
    collections::HashMap,
    sync::mpsc,
    time::{Duration, Instant},
};
fn main() -> iced::Result {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--android-permission-hook") {
        if let Some(scope) = args.next() {
            android_permissions::run_hook(&scope);
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    pet::prepare(false);
    iced::daemon("NeuraTask", dispatch, pet::draw)
        .font(style::FONTS[0])
        .font(style::FONTS[1])
        .font(style::FONTS[2])
        .default_font(style::BODY)
        .theme(|app, _| {
            style::use_dark_mode(app.dark);
            style::theme()
        })
        .style(|app, _| {
            style::use_dark_mode(app.dark);
            iced::daemon::Appearance { background_color: iced::Color::TRANSPARENT, text_color: fg() }
        })
        .subscription(|a| {
            Subscription::batch([tick(a), iced::window::close_events().map(Msg::Closed)])
        })
        .antialiasing(true)
        .run_with(pet::start)
}
#[cfg(windows)]
fn windows_frames(a: &App) -> Subscription<Msg> {
    use iced::futures::stream;
    use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};

    if !a.motion || (!a.focused && a.pet.floating.is_none() && !a.benchmark_scroll) {
        return Subscription::none();
    }

    let drawer_sliding = a.pet.expanded
        && a.drawer_opened.elapsed() < Duration::from_millis(220);
    let frame_rate = if a.pet.floating.is_some() || drawer_sliding { 60 } else { 30 };

    // Request millisecond timer resolution only while an animation is active.
    struct FrameClock(bool);
    impl Drop for FrameClock {
        fn drop(&mut self) {
            if self.0 {
                unsafe { timeEndPeriod(1); }
            }
        }
    }

    let frames = stream::unfold(None, move |clock| async move {
        let (guard, mut interval) = clock.unwrap_or_else(|| {
            let guard = FrameClock(unsafe { timeBeginPeriod(1) } == 0);
            let mut interval = tokio::time::interval(Duration::from_nanos(1_000_000_000 / frame_rate));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            (guard, interval)
        });
        interval.tick().await;
        Some((Msg::Frame, Some((guard, interval))))
    });
    Subscription::run_with_id((std::any::TypeId::of::<FrameClock>(), frame_rate), frames)
}

fn tick(a: &App) -> Subscription<Msg> {
    #[cfg(any(windows, target_os = "macos"))]
    if a.terminal.is_some() {
        return iced::time::every(Duration::from_millis(16)).map(|_| Msg::Tick);
    }
    #[cfg(not(target_os = "macos"))]
    if a.terminal.is_some() {
        return Subscription::batch([
            iced::time::every(Duration::from_millis(33)).map(|_| Msg::Tick),
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key,
                    modifiers,
                    text,
                    ..
                }) => terminal::key(key, modifiers, text.map(|s| s.to_string())),
                iced::Event::Window(iced::window::Event::Resized(s)) => Some(Msg::Size(s)),
                iced::Event::Mouse(iced::mouse::Event::WheelScrolled { delta }) => {
                    Some(Msg::ScrollTerm(match delta {
                        iced::mouse::ScrollDelta::Lines { y, .. } => (y * 3.) as i32,
                        iced::mouse::ScrollDelta::Pixels { y, .. } => (y / 12.).round() as i32,
                    }))
                }
                _ => None,
            }),
        ]);
    }
    #[cfg(not(windows))]
    let frame = if a.motion && a.pet.floating.is_some() {
        Some(
            if a.pet
                .activity
                .is_some_and(|at| at.elapsed() < Duration::from_secs(4))
            {
                33
            } else {
                42
            },
        )
    } else if a.motion && a.focused {
        Some(16)
    } else {
        None
    };
    let update_interval = if !a.parked.is_empty() {
        80
    } else if a.busy {
        160
    } else {
        250
    };

    Subscription::batch([
        if a.pet.floating.is_some() {
            iced::event::listen_with(|event, _, _| match event {
                iced::Event::Mouse(iced::mouse::Event::CursorMoved { .. }) => Some(Msg::PetActive),
                #[cfg(windows)]
                iced::Event::Mouse(iced::mouse::Event::ButtonReleased(iced::mouse::Button::Left)) => Some(Msg::PetRelease),
                _ => None,
            })
        } else {
            Subscription::none()
        },
        #[cfg(windows)]
        windows_frames(a),
        #[cfg(not(windows))]
        frame.map_or_else(Subscription::none, |interval| {
            iced::time::every(Duration::from_millis(interval)).map(|_| Msg::Frame)
        }),
        iced::time::every(Duration::from_millis(update_interval)).map(|_| Msg::Tick),
        iced::event::listen_with(|event, status, id| match event {
            iced::Event::Window(iced::window::Event::Resized(s)) => Some(Msg::Size(s)),
            iced::Event::Window(iced::window::Event::Focused) => Some(Msg::Focus(id, true)),
            iced::Event::Window(iced::window::Event::Unfocused) => Some(Msg::Focus(id, false)),
            iced::Event::Keyboard(iced::keyboard::Event::KeyPressed {
                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
                modifiers,
                ..
            }) if status == iced::event::Status::Ignored => Some(Msg::Tab(modifiers.shift())),
            _ => None,
        }),
    ])
}
fn dispatch(a: &mut App, msg: Msg) -> iced::Task<Msg> {
    let benchmark_scroll_frame = a.benchmark_scroll && matches!(msg, Msg::Frame);
    if let Msg::CheckEnvironment(project, id) = msg {
        let Some(profile) = a.data.projects.iter().find(|item| item.id == project)
            .and_then(|item| item.environments.iter().find(|profile| profile.id == id))
        else { return iced::Task::none(); };
        let key = (project, id);
        let targets = environment::Targets::from(profile);
        if a.environment_checks.get(&key).is_some_and(|(saved, result)| saved == &targets && result.is_none()) {
            return iced::Task::none();
        }
        a.environment_checks.insert(key.clone(), (targets.clone(), None));
        let running = targets.clone();
        let (sender, receiver) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = sender.send(environment::check_connections(running));
        });
        return iced::Task::perform(receiver, move |result| {
            let checked = result.unwrap_or_else(|_| environment::ConnectionReport {
                server: environment::Connection::Failed("Không nhận được kết quả.".into()),
                database: environment::Connection::Failed("Không nhận được kết quả.".into()),
            });
            Msg::EnvironmentChecked(key.clone(), targets.clone(), checked)
        });
    }
    if matches!(msg, Msg::CheckDevice | Msg::ConnectDevice) {
        let project = a.form.clone();
        if !project.android()
            || a.device_check.as_ref().is_some_and(|check| check.result.is_none())
        {
            return iced::Task::none();
        }
        a.device_check = Some(DeviceCheck {
            project: project.id.clone(),
            adb_path: project.adb_path.trim().into(),
            result: None,
        });
        let endpoint = matches!(msg, Msg::ConnectDevice).then(|| a.adb_address.trim().to_owned());
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let result = android::devices(&project, endpoint.as_deref()).map_err(|error| format!("{error:#}"));
            let _ = tx.send(result);
        });
        return iced::Task::perform(rx, |result| {
            Msg::DeviceChecked(result.unwrap_or_else(|_| Err("Không nhận được kết quả từ ADB.".into())))
        });
    }
    #[cfg(target_os = "macos")]
    if a.terminal.is_some() && matches!(msg, Msg::Tick) {
        if let Some(slot) = native_terminal::take_zoom_request() {
            return dispatch(a, Msg::Grid(slot));
        }
    }
    #[cfg(all(windows, debug_assertions))]
    if matches!(msg, Msg::Tick) && native_terminal::checking() {
        assert!(a.epoch.elapsed().as_secs() < 30, "WebView2 timeout: {}", a.status);
        if a.terminal.as_ref().is_some_and(|t| t.mounted && t.ended) && native_terminal::verified() {
            if a.parked.len() < 3 {
                return dispatch(a, Msg::PowerShell);
            }
            eprintln!("PASS: 4 xterm.js / ConPTY round trips");
            return iced::exit();
        }
    }
    #[cfg(target_os = "macos")]
    if matches!(msg, Msg::Tick) && a.status == "notification-check" {
        a.status = "Đang kiểm tra banner macOS".into();
        pet::prepare(true);
        a.pet.announce(1);
    }
    if matches!(msg, Msg::Tick) && a.terminal.is_none() {
        if let Some(id) = a
            .pending_notice
            .as_ref()
            .filter(|id| a.data.jobs.iter().any(|job| &job.id == *id))
        {
            return dispatch(a, Msg::PetRead(id.clone(), None));
        }
    }
    #[cfg(target_os = "macos")]
    if matches!(msg, Msg::Tick)
        && !a.data.team.is_empty()
        && a.terminal.as_ref().is_none_or(|terminal| terminal.mounted)
    {
        if let Some(selection) = pet::take_selection() {
            update(a, Msg::TermList);
            a.watching = None;
            if selection != "*" {
                let (id, key) = selection
                    .split_once('#')
                    .map_or((selection.as_str(), None), |(id, key)| {
                        (id, key.parse().ok())
                    });
                return dispatch(a, Msg::PetRead(id.to_owned(), key));
            }
            a.pet.expanded = true;
            a.drawer_opened = Instant::now();
            return focus_task_window(a);
        }
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(term) = a.terminal.as_ref() {
        if matches!(msg, Msg::Paste) {
            return iced::clipboard::read().map(|s| Msg::Pasted(s.unwrap_or_default()));
        }
        if matches!(msg, Msg::CopyScreen) {
            return iced::clipboard::write(term.contents());
        }
    }
    #[cfg(debug_assertions)]
    if a.status == "pet-test" && matches!(msg, Msg::Tick) {
        let t = a.epoch.elapsed().as_millis();
        if t > 12600 {
            assert_eq!(a.selected, "demo");
            assert!(a.pet.floating.is_none() && a.pet.alerts.is_empty());
            eprintln!("pet restored");
            return iced::exit();
        }
        if let Some(id) = a.pet.floating.filter(|_| (8000..11000).contains(&t)) {
            let phase = a.t;
            return iced::window::screenshot(id).map(move |shot| {
                use std::hash::{Hash, Hasher};
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                shot.bytes.hash(&mut hash);
                static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let pixels = hash.finish();
                let previous = LAST.swap(pixels, std::sync::atomic::Ordering::Relaxed);
                assert_ne!(previous, pixels, "Pet image stalled at {phase:.2}");
                eprintln!("Pet phase {phase:.2}, pixels {pixels:x}");
                Msg::Stay
            });
        }
        if t > 11400 && a.pet.floating.is_some() {
            let frames = bot::FRAMES.load(std::sync::atomic::Ordering::Relaxed);
            eprintln!("Floating pet: {frames} draws");
            assert!(frames > 10, "floating pet stopped drawing");
            let key = a.pet.alerts[0].key;
            return dispatch(a, Msg::PetRead("demo".into(), Some(key)));
        }
        if t > 650 && a.pet.floating.is_none() && !a.pet.alerts.is_empty() {
            bot::MEASURE.store(true, std::sync::atomic::Ordering::Relaxed);
            let open = pet::shrink(a);
            a.pet.show_bubble(Instant::now());
            return open;
        }
    }
    match &msg {
        #[cfg(target_os = "macos")]
        Msg::ToggleAppearance => {
            update(a, Msg::ToggleAppearance);
            return a.pet.main.map_or_else(iced::Task::none, |id|
                native_terminal::set_window_appearance(id, a.dark));
        }
        Msg::GlassBackdrop(installed, open_pet) => {
            a.native_glass = *installed;
            return if *open_pet { pet::shrink(a) } else { iced::Task::done(Msg::Tick) };
        }
        Msg::Shrink => {
            if a.terminal.is_some() {
                update(a, Msg::TermList);
            }
            return pet::shrink(a);
        }

        Msg::Restore => return pet::restore(a),
        #[cfg(windows)]
        Msg::PetPress(body) => {
            a.pet.activity = Some(Instant::now());
            a.pet.drag = pet::drag::Drag::start(*body);
            return iced::Task::none();
        }
        #[cfg(windows)]
        Msg::PetActive | Msg::PetRelease if a.pet.drag.is_some() => {
            a.pet.activity = Some(Instant::now());
            return pet::drag::pointer(a, matches!(msg, Msg::PetRelease));
        }
        Msg::PetOpened(id) if a.pet.floating == Some(*id) => return pet::opened(a, *id),
        #[cfg(not(target_os = "macos"))]
        Msg::DragPet => {
            if let Some(id) = a.pet.floating {
                return iced::window::drag(id);
            }
        }
        Msg::Closed(id) if Some(*id) == a.pet.main => return iced::exit(),
        Msg::Closed(id) if Some(*id) == a.pet.floating => return pet::restore(a),
        Msg::PetInbox => {
            a.watching = None;
            a.pet.expanded = true;
            return focus_task_window(a);
        }
        Msg::QuickRun(key) => {
            let Some(alert) = a.pet.alerts.iter().find(|item| item.key == *key) else {
                return iced::Task::none();
            };
            let Some(action) = pet::quick_action(a, alert) else {
                return iced::Task::none();
            };
            let id = alert.id.clone();
            let focus = dispatch(a, Msg::PetRead(id, Some(*key)));
            update(a, Msg::Go(action));
            return focus;
        }
        Msg::PetRead(id, key) => {
            if a.terminal.is_some() {
                update(a, Msg::TermList);
            }
            if let Some(key) = key {
                a.pet.read_alert(id, *key);
            }
            a.watching = None;
            if !a.data.jobs.iter().any(|job| job.id == *id) && a.watch.is_some() {
                a.pending_notice = Some(id.clone());
                a.pet.expanded = true;
                if let Some(watch) = a.watch.as_mut() {
                    watch.needs_import = true;
                }
                return focus_task_window(a);
            }
            a.pending_notice = None;
            a.pet.expanded = false;
            a.links = false;
            a.setup = false;
            a.editing_agents = None;
            a.show_accounts = false;
            a.filter = "Tất cả".into();
            a.scope_key.clear();
            a.query.clear();
            a.collapsed.clear();
            update(a, Msg::Select(id.clone()));
            return iced::Task::batch([
                focus_task_window(a),
                scrollable::snap_to(
                    scrollable::Id::new("details"),
                    scrollable::RelativeOffset::START,
                ),
            ]);
        }
        _ => (),
    }
    if matches!(msg, Msg::CopyTemplate) {
        a.status = "Đã sao chép mẫu. Dán vào mô tả task trên ClickUp.".into();
        a.failure = false;
        return iced::clipboard::write(include_str!("../docs/mau-task-clickup.md").to_owned());
    }
    if matches!(msg, Msg::CopyQaTemplate) {
        a.status = "Đã sao chép gợi ý kịch bản QA.".into();
        a.failure = false;
        return iced::clipboard::write(include_str!("../docs/mau-kich-ban-qa.md").to_owned());
    }
    if let Msg::CopyReference(reference) = msg {
        a.status = "Đã sao chép vào clipboard".into();
        return iced::clipboard::write(reference);
    }
    if matches!(&msg, Msg::OpenClickUp(_) | Msg::OpenPullRequest(_)) {
        let (url, failed) = match msg {
            Msg::OpenClickUp(id) => (clickup_task_url(&id), Msg::ClickUpOpenFailed),
            Msg::OpenPullRequest(id) => (
                a.data.jobs.iter().find(|job| job.id == id).and_then(|job| match &job.publication {
                    pull_requests::Publication::Ready(url) | pull_requests::Publication::Merged(url)
                        if pull_requests::valid_link(url) => Some(url.clone()),
                    _ => None,
                }), Msg::PullRequestOpenFailed),
            _ => unreachable!(),
        };
        let Some(url) = url else {
            update(a, failed);
            return iced::Task::none();
        };
        let (tx, rx) = iced::futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(open_in_browser(&url));
        });
        return iced::Task::perform(rx, move |result| {
            if result.unwrap_or(false) { Msg::Stay } else { failed.clone() }
        });
    }
    if let Msg::CopyCliCommand(command) = msg {
        return iced::clipboard::write(command.to_owned());
    }
    if matches!(msg, Msg::CopyBrief) {
        if let Some(job) = a.data.jobs.iter().find(|j| j.id == a.selected) {
            let body = format!("{}\n\n{}", job.title, a.preview.brief);
            a.preview.copied = true;
            return iced::clipboard::write(body);
        }
    }
    if matches!(msg, Msg::Setup) {
        update(a, msg);
        return text_input::focus(text_input::Id::new("token"));
    }
    if let Msg::Tab(reverse) = msg {
        return if reverse {
            focus_previous()
        } else {
            focus_next()
        };
    }
    let project_changed = matches!(&msg, Msg::TaskScope(_));
    let reset = matches!(
        msg,
        Msg::Go(Action::Scan(_) | Action::Note(_, _, _, true))
            | Msg::Go(Action::ScanChat(_))
            | Msg::Page(_)
            | Msg::Select(_)
            | Msg::TaskTab(_)
            | Msg::ProjectSection(_)
            | Msg::Edit(_)
            | Msg::Accounts
    );
    let links = a.links;
    #[cfg(windows)]
    if a.status == "terminal-grid" && matches!(msg, Msg::Mounted(true)) {
        update(a, msg);
        if a.parked.len() < 3 {
            return iced::Task::done(Msg::PowerShell);
        }
        a.status = "Terminal độc lập".into();
        return iced::Task::none();
    }
    let previous_slot = a.terminal.as_ref().map(|t| t.slot);
    update(a, msg);
    #[cfg(any(windows, target_os = "macos"))]
    if a.terminal
        .as_ref()
        .is_some_and(|t| Some(t.slot) != previous_slot)
    {
        let term = a.terminal.as_ref().unwrap();
        if !term.mounted {
            let context = if term.id.is_empty() { &term.title } else { &term.id };
            let caption = if term.branch.is_empty() { context.clone() }
                else { format!("{context} · {}", term.branch) };
            let mount = native_terminal::mount(term.slot, caption);
            return pet::restore(a).chain(mount);
        }
    }
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if std::env::args().any(|v| v == "--check-embedded-terminal" || v == "--check-embedded-claude")
    {
        if a.terminal.as_ref().is_some_and(|t| t.mounted) && native_terminal::smoke() {
            if std::env::args().any(|v| v == "--check-embedded-terminal") {
                if a.parked.len() < 3 {
                    update(a, Msg::TermList);
                    let mut cmd = portable_pty::CommandBuilder::new("/bin/sh");
                    cmd.args(["-c",r#"printf 'READY\n'; read -r line; printf 'Confirmed: %s\n' "$line"; read -r line"#]);
                    let (tx, rx) = mpsc::channel();
                    tx.send(
                        terminal::Terminal::spawn(
                            cmd,
                            &format!("T{}", a.parked.len()),
                            "SwiftTerm",
                        )
                        .unwrap(),
                    )
                    .unwrap();
                    a.terminal_rx = rx;
                    return iced::Task::none();
                }
                update(a, Msg::TermList);
                assert_eq!(a.parked.len(), 4);
                update(a, Msg::OpenTerm("T2".into()));
                assert!(a.zoom && a.terminal.as_ref().unwrap().slot == 2);
                update(a, Msg::EndTerm(true));
                assert!(!a.zoom && a.parked.len() == 2);
                eprintln!("4 PTYs: layout, zoom, restore and close passed");
            }
            eprintln!("SwiftTerm native round trip passed");
            return iced::exit();
        }
        if a.epoch.elapsed() > Duration::from_secs(8) {
            panic!("Native terminal check failed: {}", a.status)
        }
    }
    if a.benchmark && a.epoch.elapsed() >= a.benchmark_duration {
        eprintln!(
            "NeuraTask UI check: {} pet draws in {:.2}s",
            bot::FRAMES.load(std::sync::atomic::Ordering::Relaxed),
            a.epoch.elapsed().as_secs_f64()
        );
        eprintln!(
            "Focused animation: {} ticks over {:.2}s",
            a.active_ticks,
            a.active_time.as_secs_f64()
        );
        return iced::exit();
    }
    if benchmark_scroll_frame {
        let cycle = a.active_ticks % 160;
        let y = (80 - (cycle as i32 - 80).abs()) as f32 * 32.;
        return scrollable::scroll_to(
            scrollable::Id::new("task-list"),
            scrollable::AbsoluteOffset { x: 0., y },
        );
    }
    if project_changed {
        return iced::Task::batch(["details", "task-list"].map(|id| {
            scrollable::snap_to(scrollable::Id::new(id), scrollable::RelativeOffset::START)
        }));
    }
    if reset || links != a.links {
        return scrollable::snap_to(
            scrollable::Id::new("details"),
            scrollable::RelativeOffset::START,
        );
    }
    iced::Task::none()
}

fn focus_task_window(a: &mut App) -> iced::Task<Msg> {
    if a.pet.floating.is_some() {
        pet::restore(a)
    } else {
        a.pet
            .main
            .map_or_else(iced::Task::none, iced::window::gain_focus)
    }
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum TaskTab {
    #[default]
    Overview,
    Analysis,
    Notes,
    QaScenario,
    ClickUp,
    History,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
enum ProjectSection {
    #[default]
    Overview,
    Build,
    Environment,
    Qa,
    Integrations,
}

impl ProjectSection {
    const ALL: [Self; 5] = [Self::Overview, Self::Build, Self::Environment, Self::Qa, Self::Integrations];

    fn label(self) -> &'static str {
        match self {
            Self::Overview => "Tổng quan",
            Self::Build => "Build & Deploy",
            Self::Environment => "Môi trường",
            Self::Qa => "Review & QA",
            Self::Integrations => "Tích hợp",
        }
    }

    fn available(self, project: &Project) -> bool {
        self != Self::Environment || project.prepares_qa_environment()
    }
}
struct App {
    pet: pet::Pet,
    watch: Option<clickup_watch::Watch>,
    pending_notice: Option<String>,
    tab: TaskTab,
    preview: report::Preview,
    parked: Vec<terminal::Terminal>,
    zoom: bool,
    terminal: Option<terminal::Terminal>,
    terminal_rx: mpsc::Receiver<terminal::Terminal>,
    watching: Option<String>,
    queued: Option<String>,
    size: iced::Size,
    activity: Option<analysis::Activity>,
    qa_skip: Option<(String, u64, std::sync::Arc<analysis::QaSkip>)>,
    sessions: HashMap<String, session::History>,
    events: mpsc::Receiver<analysis::Activity>,
    focused: bool,
    benchmark: bool,
    benchmark_scroll: bool,
    benchmark_duration: Duration,
    setup: bool,
    connecting: bool,
    motion: bool,
    dark: bool,
    native_glass: bool,
    drawer_opened: Instant,
    t: f32,
    epoch: Instant,
    last_frame: Instant,
    active_time: Duration,
    active_ticks: u32,
    failure: bool,
    data: Data,
    tx: mpsc::Sender<Action>,
    rx: mpsc::Receiver<(Data, String, bool)>,
    busy: bool,
    status: String,
    last: Instant,
    selected: String,
    form: Project,
    device_check: Option<DeviceCheck>,
    adb_address: String,
    adb_connected_only: bool,
    links: bool,
    scope_key: String,
    filter: String,
    order: &'static str,
    collapsed: std::collections::HashSet<String>,
    query: String,
    drafts: HashMap<String, String>,
    notes: HashMap<String, text_editor::Content>,
    qa_scenarios: HashMap<String, text_editor::Content>,
    chosen: Option<Workspace>,
    token: String,
    role: String,
    username: String,
    pass: String,
    project_filter: String,
    confirm: String,
    editing_agents: Option<agents::Settings>,
    options: HashMap<String, TaskOptions>,
    show_accounts: bool,
    project_section: ProjectSection,
    editing_project_kind: bool,
    environment_draft: Option<(environment::Profile, environment::DraftSecrets)>,
    environment_checks: HashMap<(String, String), (environment::Targets, Option<environment::ConnectionReport>)>,
    edit_token: bool,
    bitbucket_token: String,
    other_query: String,
}
struct DeviceCheck {
    project: String,
    adb_path: String,
    result: Option<Result<Vec<android::Device>, String>>,
}

impl DeviceCheck {
    fn matches(&self, project: &Project) -> bool {
        self.project == project.id
            && self.adb_path == project.adb_path.trim()
    }
}

fn init() -> (App, iced::Task<Msg>) {
    #[cfg(windows)]
    if native_terminal::standalone() {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        a.busy = false;
        a.status = "Terminal độc lập".into();
        if std::env::args().any(|v| v == "--terminal-grid") {
            a.status = "terminal-grid".into();
        }
        return (a, iced::Task::done(Msg::PowerShell));
    }
    #[cfg(target_os = "macos")]
    if std::env::args().any(|arg| arg == "--check-desktop-notification") {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        a.busy = false;
        a.status = "notification-check".into();
        a.pet.add_alerts(vec![pet::Alert::new(
            "demo".into(),
            pet::Change::Status("Testing".into()),
            "Task thử thông báo macOS".into(),
            "Kiểm tra cục bộ".into(),
        )]);
        return (a, iced::Task::none());
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|v| v == "--check-pet") {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        a.busy = false;
        a.data.team = "demo".into();
        a.data.jobs.push(Job {
            id: "demo".into(),
            title: "Kiểm tra giao diện thông báo".into(),
            name: "NeuraTask".into(),
            ..Default::default()
        });
        a.pet.add_alerts(vec![pet::Alert::new(
            "demo".into(),
            pet::Change::Status("Testing".into()),
            "Kiểm tra giao diện thông báo".into(),
            "NeuraTask".into(),
        )]);
        bot::MEASURE.store(true, std::sync::atomic::Ordering::Relaxed);
        a.status = "pet-test".into();
        return (a, iced::Task::none());
    }
    #[cfg(all(debug_assertions, target_os = "macos"))]
    if std::env::args().any(|v| v == "--check-embedded-terminal" || v == "--check-embedded-claude")
    {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        let (tx, rx) = mpsc::channel();
        let cmd = if std::env::args().any(|v| v == "--check-embedded-claude") {
            let mut cmd = portable_pty::CommandBuilder::new(default_cli());
            let dir = std::env::temp_dir().join(format!("ths-native-test-{}", std::process::id()));
            std::fs::create_dir(&dir).unwrap();
            cmd.cwd(dir);
            cmd.env_remove("CLAUDECODE");
            cmd.args(["--safe-mode", "--tools", ""]);
            cmd
        } else {
            let mut cmd = portable_pty::CommandBuilder::new("/bin/sh");
            cmd.args(["-c","printf '\\033[32mREADY\\033[0m\\n'; read -r line; printf 'Confirmed: %s\\n' \"$line\"; read -r line"]);
            cmd
        };
        tx.send(terminal::Terminal::spawn(cmd, "THS-TEST", "SwiftTerm").unwrap())
            .unwrap();
        a.terminal_rx = rx;
        a.busy = false;
        return (a, iced::Task::none());
    }
    let benchmark_scroll = std::env::args().any(|v| v == "--ui-benchmark-scroll");
    if benchmark_scroll || std::env::args().any(|v| v == "--ui-benchmark") {
        let mut a = empty(mpsc::channel().0, mpsc::channel().1);
        a.benchmark = true;
        a.benchmark_scroll = benchmark_scroll;
        if benchmark_scroll {
            a.benchmark_duration = Duration::from_secs(
                std::env::var("NEURATASK_SCROLL_BENCHMARK_SECONDS").ok()
                    .and_then(|value| value.parse::<u64>().ok())
                    .unwrap_or(30).clamp(5, 600),
            );
            a.data.jobs = (1..=240).map(|index| Job {
                id: format!("sample{index:03}"),
                list: "benchmark".into(),
                name: "Dự án mẫu".into(),
                title: format!("Task {index:03} · Kiểm tra danh sách khi cuộn liên tục"),
                remote: "In Progress".into(),
                ..Default::default()
            }).collect();
            a.selected = a.data.jobs[0].id.clone();
        }
        a.busy = false;
        a.status = "Kiểm tra chuyển động • dữ liệu tạm".into();
        bot::MEASURE.store(true, std::sync::atomic::Ordering::Relaxed);
        return (a, iced::Task::none());
    }
    let (tx, actions) = mpsc::channel();
    let (out, rx) = mpsc::channel();
    let (events, progress) = mpsc::channel();
    std::thread::spawn(move || {
        analysis::observe(events);
        let c = match db() {
            Ok(c) => c,
            Err(e) => {
                let _ = out.send((Data::default(), format!("Không mở được SQLite • {e}"), true));
                return;
            }
        };
        let mut d = match load(&c) {
            Ok(d) => d,
            Err(e) => {
                let _ = out.send((Data::default(), e.to_string(), true));
                return;
            }
        };
        let count = d
            .jobs
            .iter()
            .filter(|j| {
                matches!(
                    j.phase,
                    Start | Run | Audit | Check | Build | Roles | Upload | Close
                )
            })
            .count();
        let _ = out.send((
            d.clone(),
            if count > 0 {
                format!("Có {count} bước đang dở. Kiểm tra tiến trình trước khi tiếp tục.")
            } else {
                "Sẵn sàng".into()
            },
            false,
        ));
        for a in actions {
            let result = handle(&c, &mut d, a, &mut |d| {
                let _ = out.send((d.clone(), "Đang xử lý…".into(), true));
            });
            let status = match result {
                Ok(()) if !d.choices.is_empty() => "Chọn Workspace để đồng bộ công việc.".into(),
                Ok(()) => format!("Đã cập nhật  •  {}", chrono::Local::now().format("%H:%M")),
                Err(e) => {
                    if let Ok(old) = load(&c) {
                        d = old
                    }
                    format!("Lỗi • {e}")
                }
            };
            let _ = out.send((d.clone(), status, false));
            d.choices.clear();
        }
    });
    let mut app = empty(tx, rx);
    app.watch = Some(clickup_watch::Watch::start());
    app.events = progress;
    app.dark = match std::fs::read_to_string(home().join("appearance")).as_deref() {
        Ok("dark") => true,
        Ok("light") => false,
        _ => {
            #[cfg(target_os = "macos")]
            { native_terminal::system_dark() }
            #[cfg(not(target_os = "macos"))]
            { false }
        }
    };
    app.motion = std::fs::read_to_string(home().join("motion")).as_deref().ok() != Some("off");
    #[cfg(target_os = "macos")]
    { app.motion &= !native_terminal::reduce_motion(); }
    (app, iced::Task::none())
}
fn empty(tx: mpsc::Sender<Action>, rx: mpsc::Receiver<(Data, String, bool)>) -> App {
    App {
        pet: Default::default(),
        watch: None,
        pending_notice: None,
        tab: TaskTab::Overview,
        preview: Default::default(),
        parked: vec![],
        zoom: false,
        terminal: None,
        terminal_rx: mpsc::channel().1,
        watching: None,
        queued: None,
        size: iced::Size::new(1160., 790.),
        activity: None,
        qa_skip: None,
        sessions: HashMap::new(),
        events: mpsc::channel().1,
        focused: true,
        benchmark: false,
        benchmark_scroll: false,
        benchmark_duration: Duration::from_secs(9),
        setup: false,
        connecting: false,
        motion: true,
        dark: false,
        native_glass: false,
        drawer_opened: Instant::now(),
        t: 0.,
        epoch: Instant::now(),
        last_frame: Instant::now(),
        active_time: Duration::ZERO,
        active_ticks: 0,
        failure: false,
        data: Data::default(),
        tx,
        rx,
        busy: true,
        status: "Đang mở…".into(),
        last: Instant::now(),
        selected: String::new(),
        form: blank(""),
        device_check: None,
        adb_address: String::new(),
        adb_connected_only: false,
        links: false,
        scope_key: String::new(),
        filter: "Tất cả".into(),
        order: "Ưu tiên",
        collapsed: Default::default(),
        query: String::new(),
        drafts: HashMap::new(),
        notes: HashMap::new(),
        qa_scenarios: HashMap::new(),
        chosen: None,
        token: String::new(),
        role: String::new(),
        username: String::new(),
        pass: String::new(),
        project_filter: "Tất cả".into(),
        confirm: String::new(),
        editing_agents: None,
        options: HashMap::new(),
        show_accounts: false,
        project_section: ProjectSection::Overview,
        editing_project_kind: false,
        environment_draft: None,
        environment_checks: HashMap::new(),
        edit_token: false,
        bitbucket_token: String::new(),
        other_query: String::new(),
    }
}
fn blank(id: &str) -> Project {
    Project {
        id: id.into(),
        ..Default::default()
    }
}
#[derive(Debug, Clone)]
enum Msg {
    Shrink,
    Restore,
    PetActive,
    #[cfg(windows)]
    PetPress(bool),
    #[cfg(windows)]
    PetRelease,
    DismissPetNotice(u64),
    #[cfg(not(target_os = "macos"))]
    DragPet,
    PetOpened(iced::window::Id),
    Closed(iced::window::Id),
    PetRead(String, Option<u64>),
    QuickRun(u64),
    PetInbox,
    Inbox,
    ClearInbox,
    Watch(Option<String>),
    AnalyzeChat(String),
    CopyCliCommand(&'static str),
    CopyReference(String),
    OpenClickUp(String),
    OpenPullRequest(String),
    PullRequestOpenFailed,
    ClickUpOpenFailed,
    CopyTemplate,
    CopyQaTemplate,
    TermList,
    Grid(Option<usize>),
    Standalone,
    #[cfg(windows)]
    PowerShell,
    OpenTerm(String),
    #[cfg(any(windows, target_os = "macos"))]
    Mounted(bool),
    #[cfg(not(target_os = "macos"))]
    Keys(String),
    #[cfg(not(target_os = "macos"))]
    ScrollTerm(i32),
    #[cfg(not(target_os = "macos"))]
    Paste,
    #[cfg(not(target_os = "macos"))]
    Pasted(String),
    #[cfg(not(target_os = "macos"))]
    CopyScreen,
    EndTerm(bool),
    Stay,
    Size(iced::Size),
    Tick,
    Frame,
    TaskTab(TaskTab),
    Session(String, bool),
    CopyBrief,
    IgnoreLink,
    Motion,
    ToggleAppearance,
    GlassBackdrop(bool, bool),
    Setup,
    Focus(iced::window::Id, bool),
    Tab(bool),
    Page(bool),
    Select(String),
    Edit(String),
    Set(usize, String),
    Pick(usize),
    PickOutput(String),
    Go(Action),
    TaskScope(String),
    Filter(String),
    Sort(&'static str),
    Fold(String),
    NoteEdit(String, text_editor::Action),
    QaScenarioEdit(String, text_editor::Action),
    Connect,
    Choose(Workspace),
    Account,
    Kind(String),
    EditProjectKind,
    Ai(bool),
    QaFromDev(bool),
    AutoReply(bool),
    AndroidAuto(bool),
    CheckDevice,
    ConnectDevice,
    DeviceChecked(Result<Vec<android::Device>, String>),
    AdbAddress(String),
    AdbConnectedOnly(bool),
    AddQaDevice(String),
    QaDevice(String, String),
    SkipQa(String, u64),
    ProjectFilter(String),
    Confirm(String),
    Agents,
    AgentPreset,
    AgentPick(usize),
    AgentEdit(usize, bool, String),
    Option(String, usize, String),
    Accounts,
    ProjectSection(ProjectSection),
    EditEnvironment(String),
    EnvironmentField(usize, String),
    EnvironmentSecret(usize, environment::SecretText),
    SaveEnvironment,
    CheckEnvironment(String, String),
    EnvironmentChecked((String, String), environment::Targets, environment::ConnectionReport),
    EditToken,
    BitbucketToken(String),
    SaveBitbucketToken,
}
fn field(p: &mut Project, i: usize) -> &mut String {
    match i {
        1 => &mut p.repo,
        4 => &mut p.agent,
        9 => &mut p.apk_dir,
        19 => &mut p.test_guide,
        20 => &mut p.android_devices,
        21 => &mut p.adb_path,
        22 => &mut p.delivery_script,
        23 => &mut p.local_api_url,
        _ => &mut p.runner,
    }
}

fn set_project_repo(project: &mut Project, repo: String) {
    let repo_changed = project.repo.trim() != repo.trim();
    if !repo_changed {
        project.repo = repo;
        return;
    }
    let root = std::path::Path::new(repo.trim());
    if root.join(".git").exists() {
        project.repo = repo.trim().to_owned();
        let detected = project_type::detect(std::path::Path::new(&project.repo));
        project.apk_dir.clear();
        project.apk.clear();
        if let Some(kind) = detected {
            project_type::set(project, kind);
        } else {
            project_type::set(project, "");
        }
    } else {
        project.repo = repo;
    }
}
fn animate(a: &mut App, now: Instant) {
    let elapsed = now.saturating_duration_since(a.last_frame);
    a.last_frame = now;
    if a.motion && (a.focused || a.pet.floating.is_some() || a.benchmark_scroll) {
        if a.benchmark {
            a.active_time += elapsed;
            a.active_ticks += 1;
        }
        a.t = (a.t + elapsed.as_secs_f32().min(0.08)) % 4.;
    }
}
fn can_connect(a: &App) -> bool {
    !a.busy && !a.token.trim().is_empty() && (a.data.choices.is_empty() || a.chosen.is_some())
}
fn credentials(a: &App) -> Element<'_, Msg> {
    let mut form = column![
        text("Token cá nhân").size(14).color(sub()),
        text_input(
            if a.data.team.is_empty() {
                "Nhập token API ClickUp"
            } else {
                "Nhập token mới nếu cần thay đổi"
            },
            &a.token
        )
        .id(text_input::Id::new("token"))
        .style(style::field)
        .secure(true)
        .padding(11)
        .on_input_maybe((!a.busy).then_some(|s| Msg::Set(14, s)))
        .on_submit_maybe(can_connect(a).then_some(Msg::Connect))
    ]
    .spacing(9);
    if !a.data.choices.is_empty() && !a.token.is_empty() {
        form = form.push(
            pick_list(a.data.choices.clone(), a.chosen.clone(), Msg::Choose)
                .placeholder("Chọn Workspace")
                .width(Fill)
                .style(style::select)
                .padding(10),
        );
    } else if !a.data.team.is_empty() {
        form = form.push(
            text(format!(
                "Workspace hiện tại • {}",
                if a.data.workspace_name.is_empty() {
                    &a.data.team
                } else {
                    &a.data.workspace_name
                }
            ))
            .size(14)
            .color(cyan()),
        );
    }
    form.into()
}
fn refresh_preview(a: &mut App) {
    if let Some(j) = a.data.jobs.iter().find(|j| j.id == a.selected) {
        a.notes
            .entry(j.id.clone())
            .or_insert_with(|| text_editor::Content::with_text(j.note.trim()));
    }
    a.preview = a
        .data
        .jobs
        .iter()
        .find(|j| j.id == a.selected)
        .map(report::Preview::new)
        .unwrap_or_default();
}
fn update(a: &mut App, m: Msg) {
    if matches!(m, Msg::Tick) {
        a.pet.expire_bubble(Instant::now());
        if let Some(watch) = a.watch.as_mut() {
            watch.tick(&a.data, &mut a.pet);
        }
    }
    #[cfg(windows)]
    if matches!(m, Msg::PowerShell) {
        if a.busy || a.parked.len() + usize::from(a.terminal.is_some()) >= 4 {
            return;
        }
        match native_terminal::shell() {
            Ok(term) => {
                let (tx, rx) = mpsc::channel();
                tx.send(term).unwrap();
                a.terminal_rx = rx;
                poll_background(a);
            }
            Err(e) => {
                a.failure = true;
                a.status = format!("Không mở được PowerShell · {e:#}");
            }
        }
        return;
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        if matches!(m, Msg::Tick) {
            for t in &mut a.parked {
                t.tick();
            }
        }
        if a.terminal.as_ref().is_some_and(|t| !t.mounted)
            && matches!(
                m,
                Msg::Grid(_) | Msg::TermList | Msg::Standalone | Msg::EndTerm(_)
            )
        {
            return;
        }
        if let Msg::Grid(slot) = &m {
            a.pet.expanded = false;
            native_terminal::reserve_drawer(0.);
            if let Some(t) = a.terminal.take() {
                a.parked.push(t)
            }
            if let Some(i) = a
                .parked
                .iter()
                .position(|t| slot.is_none_or(|n| t.slot == n))
            {
                let mut t = a.parked.remove(i);
                t.confirm = false;
                a.zoom = slot.is_some();
                native_terminal::layout(if a.zoom { t.slot as isize } else { -1 }, t.slot);
                a.terminal = Some(t);
            }
            return;
        }
        if matches!(m, Msg::TermList | Msg::Standalone | Msg::Page(_) | Msg::Agents) && a.terminal.is_some() {
            let t = a.terminal.take().unwrap();
            #[cfg(any(windows, target_os = "macos"))]
            native_terminal::reserve_drawer(0.);
            native_terminal::layout(-2, t.slot);
            a.parked.push(t);
            a.last_frame = Instant::now();
        }
        if let Msg::OpenTerm(id) = &m {
            if let Some(t) = a.parked.iter().find(|t| t.id == *id) {
                return update(a, Msg::Grid(Some(t.slot)));
            }
        }
        if matches!(m, Msg::OpenTerm(_) | Msg::AnalyzeChat(_) | Msg::Standalone)
            && a.parked.len() >= 4
        {
            a.status = "Đã đủ 4 phiên. Chọn Terminal rồi đóng một ô để mở thêm.".into();
            a.failure = true;
            return;
        }
        if let Msg::Go(act) = &m {
            let key = match act {
                Action::Act(k, ..)
                | Action::SkipQa(k, ..)
                | Action::Scan(k)
                | Action::ScanChat(k)
                | Action::ScanRun(k, ..)
                | Action::Note(k, ..)
                | Action::QaScenario(k, ..)
                | Action::QaFile(k, ..)
                | Action::AskBrief(k, ..)
                | Action::Revise(k, ..)
                | Action::Rebuild(k, ..)
                | Action::Reconcile(k, ..)
                | Action::RetryPullRequest(k, ..)
                | Action::Output(k, ..) => Some(k),
                _ => None,
            };
            if a.parked.iter().any(|t| !t.ended && Some(&t.id) == key) {
                a.watching = None;
                a.queued = None;
                a.failure = true;
                a.status = "Task này đang mở trong Terminal. Dừng phiên trước khi chạy lại.".into();
                return;
            }
        }
    }
    if let Some(term) = a.terminal.as_mut() {
        let poll_worker = cfg!(any(windows, target_os = "macos")) && matches!(m, Msg::Tick) && a.busy;
        match m {
            #[cfg(any(windows, target_os = "macos"))]
            Msg::Mounted(success) => {
                if success {
                    term.mounted = true;
                } else {
                    a.terminal = None;
                    #[cfg(any(windows, target_os = "macos"))]
                    native_terminal::layout(-2, 0);
                    a.failure = true;
                    a.status = "Không gắn được terminal vào cửa sổ NeuraTask.".into();
                }
            }
            Msg::Tick if term.mounted || !cfg!(windows) => term.tick(),
            #[cfg(not(target_os = "macos"))]
            Msg::Keys(s) => term.send(s),
            #[cfg(not(target_os = "macos"))]
            Msg::Pasted(s) => term.paste(s),
            #[cfg(not(target_os = "macos"))]
            Msg::ScrollTerm(by) => term.scroll(by),
            #[cfg(not(target_os = "macos"))]
            Msg::Size(s) => {
                a.size = s;
                term.resize(s.width, s.height)
            }
            Msg::Stay => term.confirm = false,
            Msg::EndTerm(false) => term.confirm = true,
            Msg::EndTerm(true) => {
                let standalone = term.id.is_empty();
                let analysis = term.analysis;
                let id = term.id.clone();
                a.terminal = None;
                if !standalone {
                    a.selected = id;
                    refresh_preview(a);
                }
                #[cfg(any(windows, target_os = "macos"))]
                if !a.parked.is_empty() {
                    update(a, Msg::Grid(None));
                }
                if analysis {
                    a.tab = TaskTab::Analysis;
                }
                a.last = Instant::now();
                a.status = if standalone {
                    "Đã đóng terminal độc lập."
                } else if analysis {
                    "Chọn Cập nhật từ chat để đưa trao đổi vào báo cáo."
                } else {
                    "Đã đóng terminal · Tiếp tục task để kiểm tra lại"
                }
                .into();
            }
            _ => (),
        }
        if !poll_worker {
            return;
        }
        return poll_background(a);
    }
    match m {
        #[cfg(any(windows, target_os = "macos"))]
        Msg::Mounted(_) => (),
        #[cfg(not(target_os = "macos"))]
        Msg::Keys(_) | Msg::ScrollTerm(_) | Msg::Paste | Msg::CopyScreen | Msg::Pasted(_) => (),
        Msg::TermList | Msg::Grid(_) | Msg::EndTerm(_) | Msg::Stay | Msg::CopyCliCommand(_) => (),
        Msg::Size(s) => {
            if a.pet.floating.is_none() {
                a.size = s
            }
        }
        #[cfg(windows)]
        Msg::PetPress(_) | Msg::PetRelease => (),
        Msg::PetActive => a.pet.activity = Some(Instant::now()),
        Msg::DismissPetNotice(key) => a.pet.dismiss_bubble(key),
        #[cfg(not(target_os = "macos"))]
        Msg::DragPet => (),
        Msg::Shrink
        | Msg::GlassBackdrop(..)
        | Msg::Restore
        | Msg::PetOpened(_)
        | Msg::Closed(_)
        | Msg::QuickRun(_)
        | Msg::PetRead(..)
        | Msg::PetInbox => (),
        Msg::Inbox => {
            a.pet.expanded = !a.pet.expanded;
            a.drawer_opened = Instant::now();
            #[cfg(any(windows, target_os = "macos"))]
            native_terminal::reserve_drawer(if a.pet.expanded && a.terminal.is_some() { 480. } else { 0. });
            if !a.pet.expanded {
                a.pending_notice = None;
            }
        }
        Msg::ClearInbox => {
            a.pet.clear_alerts();
            a.pending_notice = None;
        }
        Msg::Watch(id) => {
            a.watching = id;
            if a.watching.is_none() {
                a.queued = None;
            }
        }
        Msg::AnalyzeChat(id) => {
            if !a.busy {
                a.queued = Some(id.clone());
                a.watching = Some(id.clone());
                update(a, Msg::Go(Action::ScanChat(id)));
            }
        }
        #[cfg(windows)]
        Msg::PowerShell => unreachable!(),
        Msg::Standalone => {
            if a.busy || a.benchmark {
                return;
            }
            let mut dialog = rfd::FileDialog::new()
                .set_title("Chọn thư mục làm việc cho Claude Code · Phiên riêng");
            if let Some(p) = a
                .data
                .jobs
                .iter()
                .find(|j| j.id == a.selected)
                .and_then(|j| a.data.projects.iter().find(|p| p.id == j.list))
            {
                dialog = dialog.set_directory(&p.repo);
            }
            if let Some(path) = dialog.pick_folder() {
                let (tx, rx) = mpsc::channel();
                a.terminal_rx = rx;
                update(a, Msg::Go(Action::Standalone(path, tx)));
            }
        }
        Msg::OpenTerm(id) => {
            if a.busy {
                a.queued = if a.queued.as_ref() == Some(&id) {
                    None
                } else {
                    Some(id)
                };
            } else if let Some(j) = a.data.jobs.iter().find(|j| {
                j.id == id
                    && ((terminal::allowed(j) && !j.session.is_empty())
                        || (j.start == 0
                            && !j.inactive
                            && a.data
                                .projects
                                .iter()
                                .any(|p| p.id == j.list && analysis::session(j, p).is_some())))
            }) {
                let (tx, rx) = mpsc::channel();
                a.terminal_rx = rx;
                update(a, Msg::Go(Action::Terminal(id, j.revision, tx)));
            } else {
                a.status = "Chưa có phiên lập trình để tiếp tục.".into();
            }
        }
        Msg::Focus(id, focused) => {
            // A closing pet can lose focus after the main window has already regained it.
            #[cfg(windows)]
            if !focused && a.pet.floating == Some(id) {
                a.pet.drag = None;
            }
            if a.pet.main == Some(id) && a.focused != focused {
                a.focused = focused;
                a.last_frame = Instant::now();
            }
        }
        Msg::Tab(_) | Msg::CopyBrief | Msg::CopyTemplate | Msg::CopyQaTemplate | Msg::CopyReference(_)
        | Msg::OpenClickUp(_) | Msg::OpenPullRequest(_) | Msg::IgnoreLink => {}
        Msg::PullRequestOpenFailed => {
            a.status = "Không mở được PR trong trình duyệt.".into();
            a.failure = true;
        }
        Msg::ClickUpOpenFailed => {
            a.status = "Không mở được task ClickUp trong trình duyệt.".into();
            a.failure = true;
        }
        Msg::Session(id, open) => a.sessions.entry(id).or_default().toggle = Some(open),
        Msg::TaskTab(tab) => {
            if tab == TaskTab::QaScenario {
                if let Some(job) = a.data.jobs.iter().find(|job| job.id == a.selected) {
                    a.qa_scenarios.entry(job.id.clone()).or_insert_with(||
                        text_editor::Content::with_text(&job.qa_scenario));
                }
            }
            a.tab = tab;
            a.confirm.clear();
        }
        Msg::ToggleAppearance => {
            a.dark = !a.dark;
            if !cfg!(test) && !a.benchmark {
                let _ = std::fs::write(home().join("appearance"), if a.dark { "dark" } else { "light" });
            }
        }
        Msg::Motion => {
            a.motion = !a.motion;
            a.last_frame = Instant::now();
            if !a.benchmark
                && !cfg!(test)
                && std::fs::write(home().join("motion"), if a.motion { "on" } else { "off" })
                    .is_err()
            {
                a.status = "Không lưu được tùy chọn chuyển động.".into();
                a.failure = true;
            }
        }
        Msg::Tick => {
            poll_background(a);
        }
        Msg::Frame => animate(a, Instant::now()),
        Msg::Setup => {
            a.setup = true;
        }
        Msg::Agents => {
            a.watching = None;
            a.pet.expanded = false;
            a.editing_agents = Some(a.data.agents.clone());
        }
        Msg::AgentPreset => a.editing_agents = Some(agents::Settings::preset()),
        Msg::AgentEdit(i, model, value) => {
            if let Some(draft) = &mut a.editing_agents {
                let p = &mut draft.profiles[i];
                if model {
                    p.model = value;
                } else {
                    p.role = value;
                    p.custom = None;
                }
            }
        }
        Msg::AgentPick(i) => {
            if let Some(draft) = &mut a.editing_agents {
                let mut dlg = rfd::FileDialog::new().add_filter("Claude Agent", &["md"]);
                if let Some(folder) = dirs::home_dir()
                    .map(|d| d.join(".claude/agents"))
                    .filter(|d| d.is_dir())
                {
                    dlg = dlg.set_directory(folder);
                }
                if let Some(file) = dlg.pick_file() {
                    match draft.profiles[i].load(&file) {
                        Err(e) => {
                            a.failure = true;
                            a.status = e.to_string();
                        }
                        Ok(()) => {
                            a.failure = false;
                            a.status = "Đã nhập hướng dẫn. Bấm Lưu để áp dụng.".into();
                        }
                    }
                }
            }
        }
        Msg::Page(v) => {
            a.watching = None;
            a.pending_notice = None;
            a.pet.expanded = false;
            a.editing_agents = None;
            a.edit_token = false;
            a.setup = false;
            if a.links != v {
                std::mem::swap(&mut a.query, &mut a.other_query)
            }
            a.links = v;
            a.confirm.clear();
            a.pass.clear();
            a.token.clear();
            a.chosen = None;
            a.data.choices.clear();
        }
        Msg::Account => {
            if a.busy || a.benchmark {
                return;
            }
            let pass = std::mem::take(&mut a.pass);
            update(
                a,
                Msg::Go(Action::Account(
                    a.form.id.clone(),
                    a.role.trim().into(),
                    a.username.trim().into(),
                    pass,
                )),
            )
        }
        Msg::Kind(k) => {
            project_type::set(&mut a.form, &k);
            a.editing_project_kind = false;
        }
        Msg::EditProjectKind => a.editing_project_kind = !a.editing_project_kind,
        Msg::AutoReply(v) => a.form.auto_reply = v,
        Msg::AndroidAuto(v) => a.form.android_auto = v,
        Msg::CheckDevice | Msg::ConnectDevice => {}
        Msg::AdbAddress(address) => a.adb_address = address,
        Msg::AdbConnectedOnly(only) => a.adb_connected_only = only,
        Msg::AddQaDevice(serial) => {
            let mut serials = a.form.device_serials();
            if !serials.contains(&serial.as_str()) {
                serials.push(&serial);
                a.form.android_devices = serials.join(", ");
                a.form.android_device.clear();
            }
        }
        Msg::QaDevice(key, serial) => {
            a.options.entry(key).or_default().device = Some(serial);
        }
        Msg::DeviceChecked(result) => {
            if let Some(check) = a.device_check.as_mut() {
                check.result = Some(result);
            }
        }
        Msg::SkipQa(key, revision) => {
            if a.busy {
                if let Some((_, _, control)) = a.qa_skip.as_ref()
                    .filter(|(id, rev, _)| id == &key && *rev == revision)
                {
                    control.request();
                }
            } else {
                update(a, Msg::Go(Action::SkipQa(key, revision)));
            }
        }
        Msg::Ai(b) => a.form.ai = b,
        Msg::QaFromDev(b) => a.form.qa_from_dev = b,
        Msg::ProjectFilter(f) => a.project_filter = f,
        Msg::Confirm(x) => a.confirm = x,
        Msg::EditToken => {
            a.edit_token = !a.edit_token;
            a.token.clear();
        }
        Msg::BitbucketToken(token) => a.bitbucket_token = token,
        Msg::SaveBitbucketToken => {
            if !a.busy && !a.bitbucket_token.trim().is_empty() {
                let token = std::mem::take(&mut a.bitbucket_token);
                update(a, Msg::Go(Action::BitbucketToken(token.trim().to_owned())));
            }
        }
        Msg::Option(key, i, v) => {
            let opts = a.options.entry(key).or_default();
            match i {
                0 => opts.active = v,
                1 => opts.done = v,
                _ => opts.tester = v,
            }
        }
        Msg::Accounts => {
            a.edit_token = false;
            a.token.clear();
            a.show_accounts = !a.show_accounts;
            a.pass.clear()
        }
        Msg::ProjectSection(section) => {
            if a.project_section == section && !a.show_accounts {
                return;
            }
            a.project_section = section;
            a.show_accounts = false;
            a.edit_token = false;
            a.token.clear();
            a.bitbucket_token.clear();
            a.pass.clear();
            a.role.clear();
            a.username.clear();
            a.confirm.clear();
        }
        Msg::EditEnvironment(id) => {
            let profile = if id.is_empty() {
                Some(environment::Profile::default())
            } else {
                a.data.projects.iter().find(|project| project.id == a.form.id)
                    .and_then(|project| project.environments.iter().find(|profile| profile.id == id))
                    .cloned()
            };
            a.environment_draft = profile.map(|profile| (profile, Default::default()));
            a.confirm.clear();
        }
        Msg::EnvironmentField(index, value) => {
            if let Some((profile, _)) = &mut a.environment_draft {
                *match index {
                    0 => &mut profile.name,
                    1 => &mut profile.host,
                    2 => &mut profile.user,
                    3 => &mut profile.database_host,
                    4 => &mut profile.database,
                    5 => &mut profile.database_user,
                    6 => &mut profile.environment,
                    7 => &mut profile.service,
                    9 => &mut profile.server_port,
                    10 => &mut profile.database_port,
                    _ => &mut profile.health_url,
                } = value;
            }
        }
        Msg::EnvironmentSecret(index, value) => {
            if let Some((_, secrets)) = &mut a.environment_draft {
                *match index {
                    0 => &mut secrets.server,
                    1 => &mut secrets.database,
                    _ => &mut secrets.env,
                } = value;
            }
        }
        Msg::SaveEnvironment => {
            if !a.busy {
                if let Some((profile, secrets)) = a.environment_draft.take() {
                    update(a, Msg::Go(Action::SaveEnvironment(a.form.id.clone(), profile, secrets)));
                }
            }
        }
        Msg::CheckEnvironment(_, _) => {}
        Msg::EnvironmentChecked(key, targets, checked) => {
            if let Some((pending, result)) = a.environment_checks.get_mut(&key) {
                if *pending == targets {
                    *result = Some(checked);
                }
            }
        }
        Msg::Select(k) => {
            a.pending_notice = None;
            a.tab = TaskTab::Overview;
            a.selected = k;
            refresh_preview(a);
            a.confirm.clear();
        }
        Msg::Edit(k) => {
            a.project_section = ProjectSection::Overview;
            a.editing_project_kind = false;
            a.environment_draft = None;
            a.adb_address.clear();
            a.form = a
                .data
                .projects
                .iter()
                .find(|p| p.id == k)
                .cloned()
                .unwrap_or_else(|| blank(&k));
            if a.form.kind.is_empty() && !a.form.android() && !a.form.repo.is_empty() {
                if let Some(kind) = project_type::detect(std::path::Path::new(&a.form.repo)) {
                    project_type::set(&mut a.form, kind);
                }
            }
            a.show_accounts = false;
            if a.form.agent.is_empty() {
                a.form.agent = default_cli();
            }
            a.role.clear();
            a.username.clear();
            update(a, Msg::Page(true))
        }
        Msg::Set(i, v) => {
            match i {
                1 => set_project_repo(&mut a.form, v),
                11 => a.query = v,
                12 => {
                    a.drafts.insert(a.selected.clone(), v);
                }
                14 => {
                    a.token = v;
                    a.data.choices.clear();
                    a.chosen = None;
                }
                15 => a.role = v,
                16 => a.username = v,
                17 => a.pass = v,
                20 => {
                    a.form.android_device.clear();
                    a.form.android_devices = v;
                }
                _ => *field(&mut a.form, i) = v,
            }
        }
        Msg::PickOutput(key) => {
            if let Some(job) = a.data.jobs.iter().find(|j| j.id == key && j.phase == Build) {
                let root = work(job);
                if let Some(path) = rfd::FileDialog::new().set_directory(&root).pick_folder() {
                    match android::selected(&root, &path) {
                        Ok(name) => update(a, Msg::Go(Action::Output(key, job.revision, name))),
                        Err(e) => {
                            a.failure = true;
                            a.status = e.to_string();
                        }
                    }
                }
            }
        }
        Msg::Pick(i) => {
            let mut dlg = rfd::FileDialog::new();
            if i == 9 {
                dlg = dlg.set_directory(&a.form.repo);
            }
            if let Some(path) = if matches!(i, 1 | 9) {
                dlg.pick_folder()
            } else {
                dlg.pick_file()
            } {
                if i == 9 {
                    match android::selected(&a.form.repo, &path) {
                        Ok(folder) => {
                            a.form.apk_dir = folder;
                            a.failure = false;
                            a.status = "Đã chọn thư mục APK".into();
                        }
                        Err(e) => {
                            a.failure = true;
                            a.status = e.to_string();
                        }
                    }
                } else if i == 1 {
                    set_project_repo(&mut a.form, path.display().to_string());
                } else {
                    *field(&mut a.form, i) = path.display().to_string();
                }
            }
        }
        Msg::TaskScope(key) => {
            a.collapsed.clear();
            if !key.is_empty()
                && !a
                    .data
                    .jobs
                    .iter()
                    .any(|j| j.id == a.selected && project_key(j) == key)
            {
                let mut candidates = a
                    .data
                    .jobs
                    .iter()
                    .filter(|j| {
                        project_key(j) == key
                            && task_matches(a, j, &group_title(j, &a.data), &a.query.to_lowercase())
                    })
                    .collect::<Vec<_>>();
                sort_tasks(
                    &mut candidates,
                    a.order,
                    a.activity.as_ref().map(|x| x.id.as_str()),
                );
                if let Some(task) = candidates.first() {
                    update(a, Msg::Select(task.id.clone()));
                }
            }
            a.scope_key = key;
        }
        Msg::Filter(f) => {
            a.filter = f;
            a.collapsed.clear();
        }
        Msg::Sort(s) => a.order = s,
        Msg::Fold(key) => {
            if !a.collapsed.remove(&key) {
                a.collapsed.insert(key);
            }
        }
        Msg::QaScenarioEdit(key, action) => {
            if let Some(content) = a.qa_scenarios.get_mut(&key) {
                content.perform(action);
            }
        }
        Msg::NoteEdit(key, action) => {
            if let Some(content) = a.notes.get_mut(&key) {
                content.perform(action);
            }
        }
        Msg::Choose(w) => a.chosen = Some(w),
        Msg::Connect => {
            if !can_connect(a) || a.benchmark {
                return;
            }
            let key = a.chosen.as_ref().map(|w| w.id.clone()).unwrap_or_default();
            a.connecting = true;
            update(a, Msg::Go(Action::Connect(key, a.token.trim().into())))
        }
        Msg::Go(mut act) => {
            if a.busy || a.benchmark {
                return;
            }
            if let Action::Sync(ref mut protected) | Action::SyncNow(ref mut protected) = act {
                protected.extend(
                    a.parked
                        .iter().chain(a.terminal.iter())
                        .filter(|t| !t.ended && !t.id.is_empty())
                        .map(|t| t.id.clone()),
                );
            }
            if let Action::Act(_, _, _, ref mut at, _) = act {
                *at = now();
            }
            a.confirm.clear();
            a.activity = if let Action::Scan(ref key)
            | Action::ScanChat(ref key)
            | Action::ScanRun(ref key, _, _)
            | Action::Note(ref key, _, _, true) = act
            {
                Some(analysis::Activity::new(key))
            } else {
                None
            };
            if matches!(act, Action::Note(_, _, _, true) | Action::ScanChat(_)) {
                a.tab = TaskTab::Overview;
            }
            let syncing = matches!(&act, Action::Sync(_) | Action::SyncNow(_));
            if a.tx.send(act).is_ok() {
                if syncing {
                    if let Some(watch) = a.watch.as_mut() {
                        watch.needs_import = false;
                    }
                }
                a.failure = false;
                a.status = "Đang xử lý…".into();
                a.busy = true;
                a.last = Instant::now()
            }
        }
    }
}
fn local_date(ms: u64) -> Option<chrono::DateTime<chrono::Local>> {
    i64::try_from(ms)
        .ok()
        .and_then(chrono::DateTime::from_timestamp_millis)
        .map(|time| time.with_timezone(&chrono::Local))
}
fn date(ms: u64) -> String {
    local_date(ms)
        .map(|time| time.format("%d/%m/%Y  %H:%M  %:z").to_string())
        .unwrap_or_else(|| "Chưa có dữ liệu".into())
}
fn clickup_task_url(id: &str) -> Option<String> {
    (!id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .then(|| format!("https://app.clickup.com/t/{id}"))
}

fn open_in_browser(url: &str) -> bool {
    use std::process::Command;
    #[cfg(target_os = "macos")]
    let mut command = Command::new("/usr/bin/open");
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler").creation_flags(0x08000000);
        command
    };
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut command = Command::new("xdg-open");

    command.arg(url).status().is_ok_and(|status| status.success())
}

fn clickup_task_metadata(j: &Job) -> Element<'_, Msg> {
    let status = j.remote.trim();
    let color = style::clickup_status_color(status, &j.remote_color);
    let status = if status.is_empty() { "Chưa có dữ liệu" } else { status };
    let created = j.created_at.map_or_else(|| "Chưa có dữ liệu".into(), date);
    row![
        column![
            text("Ngày tạo").size(12).color(sub()),
            text(created).size(14).font(style::MEDIUM).color(fg())
        ]
        .spacing(4)
        .width(FillPortion(1)),
        column![
            text("Trạng thái trên ClickUp").size(12).color(sub()),
            style::badge(status, color)
        ]
        .spacing(4)
        .width(FillPortion(1))
    ]
    .spacing(16)
    .align_y(iced::Alignment::Start)
    .into()
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct LinkChoice {
    id: String,
    name: String,
    linked: bool,
}
impl LinkChoice {
    fn label(&self) -> &'static str {
        if self.linked {
            "Đã liên kết"
        } else {
            "Chưa liên kết"
        }
    }
    fn color(&self) -> iced::Color {
        if self.linked {
            style::accent(Done)
        } else {
            style::amber()
        }
    }
}
impl std::fmt::Display for LinkChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}  ·  {}  ·  {}", self.label(), self.name, self.id)
    }
}
fn link_choices(data: &Data) -> Vec<LinkChoice> {
    let mut rows = std::collections::BTreeMap::new();
    for p in &data.projects {
        rows.insert(
            p.id.clone(),
            LinkChoice {
                id: p.id.clone(),
                name: "Dự án ClickUp".into(),
                linked: true,
            },
        );
    }
    for j in &data.jobs {
        let list = j.keys.first().unwrap_or(&j.list);
        if !is_clickup_list_id(list) {
            continue;
        }
        let row = rows.entry(list.clone()).or_insert_with(|| LinkChoice {
            id: list.clone(),
            name: "Danh sách ClickUp".into(),
            linked: false,
        });
        if !j.name.trim().is_empty() {
            row.name = j.name.clone();
        }
    }
    rows.into_values().collect()
}
fn project_key(j: &Job) -> String {
    if j.list.is_empty() {
        format!("unknown:{}", j.name)
    } else {
        j.list.clone()
    }
}
#[derive(Debug, Clone, PartialEq)]
struct Scope(String, String);
impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}
fn task_matches(a: &App, j: &Job, name: &str, q: &str) -> bool {
    (q.is_empty()
        || format!("{} {} {} {} {}", j.title, j.name, j.id, j.list, name)
            .to_lowercase()
            .contains(q))
        && match a.filter.as_str() {
            "Tất cả" => true,
            "Cần tôi xử lý" => {
                matches!(j.publication, pull_requests::Publication::Ready(_) | pull_requests::Publication::Failed(_))
                    || matches!(
                    j.phase,
                    Link | Analyze
                        | Info
                        | Ready
                        | Tech
                        | Question
                        | Review
                        | Start
                        | Run
                        | AwaitChecks
                        | AwaitEnvironment
                        | CheckFailed
                        | Audit
                        | Check
                        | Build
                        | Roles
                        | Upload
                        | Close
                ) || !j.error.is_empty()
            }
            "Lỗi" => !j.error.is_empty(),
            s => j.phase.label() == s,
        }
}
fn task_step(job: &Job) -> usize {
    match job.phase {
        Link => 0,
        Analyze | Info | Ready | Question | Wait if job.start == 0 => 1,
        Build | Upload | Tester | Close | Done => 4,
        AwaitChecks | Audit | AwaitEnvironment | Check | CheckFailed | Roles | Review => 3,
        Tech if job.qa_blocked || matches!(job.blocked_stage, Some(Audit | Check)) => 3,
        _ => 2,
    }
}

fn group_title(j: &Job, d: &Data) -> String {
    if !j.list.contains(':') && !j.name.trim().is_empty() {
        return j.name.trim().to_owned();
    }
    if !j.group_name.trim().is_empty() {
        return j.group_name.clone();
    }
    d.projects
        .iter()
        .find(|p| p.id == j.list)
        .or(j.cfg.as_ref())
        .and_then(|p| std::path::Path::new(&p.repo).file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| {
            if j.list.is_empty() {
                "Chưa rõ dự án".into()
            } else {
                format!("ClickUp {}", j.list)
            }
        })
}
fn sort_tasks(tasks: &mut Vec<&Job>, order: &str, active: Option<&str>) {
    let priority = |j: &Job| {
        if active == Some(j.id.as_str()) {
            0
        } else if j.inactive || j.phase == Done {
            5
        } else if !j.error.is_empty() {
            1
        } else if matches!(j.phase, Info | Tech | Question | Review) {
            2
        } else if j.phase == Wait {
            4
        } else {
            3
        }
    };
    let due = |j: &Job| {
        if j.deadline == 0 {
            u64::MAX
        } else {
            j.deadline
        }
    };
    tasks.sort_by(|x, y| {
        match order {
            "Tên A–Z" => x.title.to_lowercase().cmp(&y.title.to_lowercase()),
            "Hạn gần" => due(x).cmp(&due(y)),
            "ID" => std::cmp::Ordering::Equal,
            _ => (priority(x), due(x)).cmp(&(priority(y), due(y))),
        }
        .then_with(|| {
            let key = |j: &Job| {
                let pre = j.id.trim_end_matches(|c: char| c.is_ascii_digit());
                (
                    pre.to_lowercase(),
                    j.id[pre.len()..].parse::<u64>().unwrap_or_default(),
                )
            };
            key(x).cmp(&key(y)).then(x.id.cmp(&y.id))
        })
    });
}
fn excerpt(raw: &str, limit: usize) -> String {
    let mut chars = raw
        .split_whitespace()
        .flat_map(|w| w.chars().chain(std::iter::once(' ')));
    let mut out: String = chars.by_ref().take(limit).collect();
    if chars.any(|c| !c.is_whitespace()) {
        out.push('…')
    }
    out.trim_end().to_string()
}

fn task_error_panel<'a>(
    a: &App,
    job: &'a Job,
    project: Option<&Project>,
    failure: Option<&claude::Failure>,
) -> Element<'a, Msg> {
    use claude::Failure;

    let (title, hint, command) = match failure {
        Some(Failure::Launch) => (
            "Không mở được Claude CLI",
            "Kiểm tra đường dẫn Claude CLI trong Dự án → Review & QA.",
            None,
        ),
        Some(Failure::Auth) => (
            "Cần đăng nhập lại Claude",
            "Chạy lệnh này trong Terminal của macOS, rồi thử lại bước vừa dừng.",
            Some("claude auth login"),
        ),
        Some(Failure::Limit) => (
            "Claude đã chạm giới hạn sử dụng",
            "Kiểm tra thời điểm hạn mức được đặt lại trong Claude, rồi thử lại bước vừa dừng.",
            None,
        ),
        Some(Failure::Network) => (
            "Claude gặp lỗi kết nối",
            "Kiểm tra mạng, rồi thử lại bước vừa dừng.",
            None,
        ),
        Some(Failure::Attachment) => (
            "Claude không đọc được tệp đính kèm",
            "Mở tab ClickUp để xem tệp đính kèm. Kiểm tra lại định dạng và dung lượng tệp trước khi thử lại.",
            None,
        ),
        Some(Failure::Unknown) => (
            "Claude CLI đã dừng",
            "Chưa xác định được nguyên nhân. Chạy lệnh dưới đây trong Terminal của macOS để kiểm tra đăng nhập, rồi thử lại.",
            Some("claude auth status"),
        ),
        None => ("Task đang bị gián đoạn", job.error.as_str(), None),
    };
    let mut actions = row![].spacing(8).align_y(iced::Center);
    if let Some(command) = command {
        actions = actions.push(
            button("Sao chép lệnh")
                .style(style::ghost)
                .on_press(Msg::CopyCliCommand(command)),
        );
    }
    if failure == Some(&Failure::Launch) && project.is_some() {
        actions = actions.push(
            button("Mở cài đặt dự án")
                .style(style::ghost)
                .on_press(Msg::Edit(job.list.clone())),
        );
    }
    if failure == Some(&Failure::Attachment)
        || (job.phase == Ready && job.error.contains("trạng thái"))
    {
        actions = actions.push(
            button("Mở tab ClickUp")
                .style(style::ghost)
                .on_press(Msg::TaskTab(TaskTab::ClickUp)),
        );
    }
    actions = actions.push(
        button("Xem nhật ký")
            .style(style::ghost)
            .on_press(Msg::TaskTab(TaskTab::History)),
    );
    let mut explanation = column![
        text(title).font(BOLD).size(16).color(rose()),
        text(hint)
            .size(14)
            .color(fg())
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
    ]
    .spacing(5)
    .width(Fill);
    if let Some(command) = command {
        explanation = explanation.push(
            container(text(command).font(iced::Font::MONOSPACE).size(13))
                .style(style::tint(cyan()))
                .padding([4, 8]),
        );
    }
    container(
        column![
            row![
                bot::avatar(a.t, a.motion && a.focused, false, rose(), 50.),
                explanation
            ]
            .spacing(8)
            .align_y(iced::Center),
            actions
        ]
        .spacing(10),
    )
    .padding(12)
    .width(Fill)
    .style(style::tint(rose()))
    .into()
}

fn toolbar(a: &App) -> Element<'_, Msg> {
    let control = |label: String, selected, message| {
        button(text(label).font(style::MEDIUM).size(13))
            .style(style::glass_nav(selected))
            .padding([6, 9])
            .on_press_maybe(message)
    };
    let terminal = a.terminal.is_some();
    let count = a.parked.len() + usize::from(terminal);
    let nav = row![
        control("Công việc".into(), !terminal && !a.links && a.editing_agents.is_none(), Some(Msg::Page(false))),
        control("Dự án".into(), !terminal && a.links && a.editing_agents.is_none(), Some(Msg::Page(true))),
        control("Agent".into(), !terminal && a.editing_agents.is_some(), a.editing_agents.is_none().then_some(Msg::Agents)),
        control(if count == 0 { "Terminal".into() } else { format!("Terminal · {count}") }, terminal,
            if terminal { None } else if count > 0 { Some(Msg::Grid(None)) } else { (!a.busy).then_some(Msg::Standalone) })
    ].spacing(3).align_y(iced::Center);
    let mut brand = row![
        bot::avatar(0., false, false, cyan(), 30.),
        text("NeuraTask").font(BOLD).size(16).color(fg())
    ].spacing(7).align_y(iced::Center);
    let workspace = excerpt(&a.data.workspace_name, if a.size.width < 1010. { 13 } else { 24 });
    if !workspace.is_empty() {
        brand = brand.push(tooltip(
            container(text(workspace).size(12).font(style::MEDIUM).color(sub()))
                .padding([3, 8]).style(style::pill_group),
            text(&a.data.workspace_name).size(12), tooltip::Position::Bottom
        ).style(style::panel));
    }
    container(row![
        brand,
        horizontal_space(),
        container(nav).padding(4).style(style::pill_group),
        horizontal_space(),
        control(
            if a.pet.alerts.is_empty() { "Thông báo".into() } else { format!("Thông báo · {}", a.pet.alerts.len()) },
            a.pet.expanded, Some(Msg::Inbox)),
        control("Pet nổi".into(), false, Some(Msg::Shrink)),
        button(text(if a.busy { "Đang xử lý" } else { "Đồng bộ" }).font(BOLD).size(13))
            .padding([7, 12]).style(style::main_button)
            .on_press_maybe((!a.busy && !a.data.team.is_empty()).then_some(Msg::Go(Action::SyncNow(vec![]))))
    ].spacing(5).align_y(iced::Center))
    .padding([0, 14]).height(52).center_y(52).width(Fill).style(style::chrome).into()
}

fn environment_settings<'a>(a: &'a App, project: &'a Project) -> Element<'a, Msg> {
    let none = environment::Profile { name: "Không chọn profile".into(), ..Default::default() };
    let choices = std::iter::once(none.clone()).chain(project.environments.iter().cloned()).collect::<Vec<_>>();
    let selection = project.environment().cloned().unwrap_or(none);
    let key = project.id.clone();
    let mut panel = column![
        style::title("Môi trường dự án"),
        text("Profile đã chọn áp dụng cho task mới. Script build hoặc deploy nhận các biến của profile.").size(14).color(sub()),
        row![
            pick_list(choices, Some(selection), move |profile| Msg::Go(Action::UseEnvironment(key.clone(), profile.id)))
                .style(style::select).padding([7, 12]).width(Fill),
            button("Thêm profile").style(style::ghost).padding([7, 12])
                .on_press_maybe((!a.busy).then(|| Msg::EditEnvironment(String::new())))
        ].spacing(8)
    ].spacing(9);
    for profile in &project.environments {
        let targets = environment::Targets::from(profile);
        let check = a.environment_checks.get(&(project.id.clone(), profile.id.clone()))
            .filter(|(pending, _)| pending == &targets);
        let checking = check.is_some_and(|(_, report)| report.is_none());
        let confirm = format!("delete-environment/{}/{}", project.id, profile.id);
        let details = [&profile.host, &profile.environment, &profile.service].into_iter()
            .filter(|value| !value.trim().is_empty()).map(String::as_str).collect::<Vec<_>>().join(" · ");
        panel = panel.push(row![
            column![
                text(&profile.name).font(BOLD),
                text(details).size(13).color(sub())
            ].width(Fill),
            button(if checking { "Đang kiểm tra…" } else { "Kiểm tra kết nối" })
                .style(style::ghost).padding([5, 9])
                .on_press_maybe((!checking).then(|| Msg::CheckEnvironment(project.id.clone(), profile.id.clone()))),
            button("Sửa").style(style::ghost).padding([5, 9])
                .on_press_maybe((!a.busy).then(|| Msg::EditEnvironment(profile.id.clone()))),
            if a.confirm == confirm {
                button("Xác nhận xóa").style(button::danger)
                    .on_press_maybe((!a.busy).then(|| Msg::Go(Action::DeleteEnvironment(project.id.clone(), profile.id.clone()))))
            } else {
                button("Xóa").style(button::text)
                    .on_press_maybe((!a.busy).then_some(Msg::Confirm(confirm)))
            }
        ].spacing(8).align_y(iced::Center));
        if let Some((_, Some(report))) = check {
            let line = |name: &str, result: &environment::Connection| {
                let (message, color) = match result {
                    environment::Connection::Open(address) => (format!("Kết nối TCP được tới {address}"), cyan()),
                    environment::Connection::NotConfigured => ("Chưa cấu hình đủ host và cổng.".into(), sub()),
                    environment::Connection::Failed(error) => (error.clone(), rose()),
                };
                text(format!("{name} · {message}")).size(13).color(color)
            };
            panel = panel.push(column![
                line("Server", &report.server),
                line("DB", &report.database),
                text("Kiểm tra TCP chưa xác thực tài khoản hoặc quyền truy cập database.").size(12).color(sub()),
            ].spacing(4));
        }
    }
    if let Some((profile, secrets)) = &a.environment_draft {
        let field = |label: &'static str, value: &'a str, index| {
            column![text(label).size(13),
                text_input("", value).padding(8).style(style::field)
                    .on_input_maybe((!a.busy).then_some(move |input| Msg::EnvironmentField(index, input)))
            ].spacing(4).width(Fill)
        };
        let secret = |label: &'static str, value: &'a str, index| {
            column![text(label).size(13),
                text_input("Để trống để giữ giá trị đã lưu", value).secure(true).padding(8).style(style::field)
                    .on_input_maybe((!a.busy).then_some(move |input| Msg::EnvironmentSecret(index, environment::SecretText(input))))
            ].spacing(4).width(Fill)
        };
        panel = panel.push(column![
            field("Tên profile", &profile.name, 0),
            text("Máy chủ").font(BOLD).size(14),
            row![field("IP hoặc tên máy chủ", &profile.host, 1),
                field("Cổng server (ví dụ 22)", &profile.server_port, 9)].spacing(8),
            field("User máy chủ", &profile.user, 2),
            secret("Mật khẩu máy chủ", &secrets.server.0, 0),
            text("Database").font(BOLD).size(14),
            row![field("Máy chủ DB", &profile.database_host, 3),
                field("Cổng DB (ví dụ 5432)", &profile.database_port, 10),
                field("Tên database", &profile.database, 4)].spacing(8),
            row![field("User DB", &profile.database_user, 5),
                secret("Mật khẩu DB", &secrets.database.0, 1)].spacing(8),
            text("Cấu hình chạy").font(BOLD).size(14),
            row![field("Môi trường", &profile.environment, 6),
                field("Service", &profile.service, 7)].spacing(8),
            field("URL health check local (tùy chọn)", &profile.health_url, 8),
            secret("Biến môi trường bổ sung dạng JSON", &secrets.env.0, 2),
            text(r#"Ví dụ {"NODE_ENV":"test","PORT":"8080"}. Mật khẩu và biến bổ sung lưu trong kho bảo mật của hệ điều hành."#)
                .size(13).color(sub()),
            button("Lưu profile").style(style::main_button).padding([7, 12])
                .on_press_maybe((!a.busy && !profile.name.trim().is_empty()).then_some(Msg::SaveEnvironment)),
        ].spacing(8));
    }
    container(panel).width(Fill).padding(12).style(style::panel).into()
}

fn view<'a>(a: &'a App) -> Element<'a, Msg> {
    style::use_dark_mode(a.dark);
    #[cfg(windows)]
    if native_terminal::standalone() && a.terminal.is_none() {
        return container(column![
            text("Terminal độc lập").font(BOLD).size(24),
            text(a.status.clone()),
            button("Mở PowerShell").on_press(Msg::PowerShell)
        ].spacing(16)).center(Fill).into();
    }
    let watching: Option<Element<'a, Msg>> = if let Some(id) = &a.watching {
        let live = a.activity.as_ref().filter(|run| {
            a.data.jobs.iter().any(|job| job.id == *id && run.applies_to(job))
        });
        let mut log = column![].spacing(12).width(Fill);
        if let Some(h) = a.sessions.get(id) {
            for line in &h.entries {
                log = log.push(
                    text(line)
                        .font(iced::Font::MONOSPACE)
                        .color(iced::color!(0xd3e3f5))
                        .size(14),
                );
            }
        }
        if let Some(run) = live {
            log = log.push(
                text(if run.files > 0 {
                    format!("{}  ·  {}  ·  {} tệp đã đọc", run.elapsed(), run.stage, run.files)
                } else {
                    format!("{}  ·  {}", run.elapsed(), run.stage)
                })
                .color(iced::color!(0x78e3dc)),
            );
            if !run.partial.is_empty() {
                log = log.push(text(&run.partial).color(iced::Color::WHITE).size(15));
            }
        }
        let pending = a.queued.as_ref() == Some(id);
        Some(column![
            row![
                text(format!("Claude CLI   /   {id}   ·   Phân tích trực tiếp"))
                    .size(19)
                    .font(BOLD)
                    .color(steel())
                    .width(Fill),
                button("Về task")
                    .style(style::ghost)
                    .on_press(Msg::Watch(None))
            ]
            .align_y(iced::Center),
            container(
                scrollable(log.padding(iced::Padding::new(0.).right(15)))
                    .height(Fill)
                    .anchor_bottom()
            )
            .padding(16)
            .width(Fill)
            .height(Fill)
            .style(|_| container::Style::default()
                .background(iced::color!(0x101829))
                .border(iced::border::rounded(12))),
            row![
                text(if pending {
                    "Terminal sẽ mở khi Claude trả kết quả."
                } else {
                    "Đang xem đầu ra CLI. Có thể chat sau khi phân tích xong."
                })
                .width(Fill)
                .color(sub())
                .size(14),
                button(if pending {
                    "Hủy chờ"
                } else {
                    "Chat khi xong"
                })
                .style(style::main_button)
                .on_press(Msg::OpenTerm(id.clone()))
            ]
            .align_y(iced::Center)
        ]
        .spacing(12)
        .padding(16)
        .into())
    } else { None };
    let task_action_button = |s: &'static str| {
        button(text(s).font(style::MEDIUM).size(13))
            .style(style::main_button)
            .padding([8, 13])
    };
    let go = |s: &'static str, act| {
        task_action_button(s).on_press_maybe((!a.busy).then_some(Msg::Go(act)))
    };
    let footer = row![
        container(Space::new(7, 7)).style(|_| container::Style {
            background: Some(
                if a.failure {
                    rose()
                } else if a.busy {
                    steel()
                } else {
                    style::accent(Done)
                }
                .into()
            ),
            border: iced::Border {
                radius: 4.into(),
                ..Default::default()
            },
            ..Default::default()
        }),
        button(text(if let Some(live) = &a.activity {
            format!("{} · {} · {}", live.id, live.stage, live.elapsed())
        } else {
            a.status.clone()
        }).size(12).color(if a.failure { rose() } else { sub() }))
            .padding(0).width(Fill).style(button::text)
            .on_press_maybe(a.activity.as_ref().map(|live| Msg::PetRead(live.id.clone(), None))),
        text(if a.data.synced == 0 {
            "Chưa đồng bộ".into()
        } else {
            format!("Đồng bộ gần nhất · {}", date(a.data.synced))
        })
        .size(12)
        .color(sub()),
        button(text(if a.dark { "Sáng" } else { "Tối" }).size(12))
            .style(style::ghost).padding([4, 8]).on_press(Msg::ToggleAppearance),
        button(
            text(if a.motion {
                "Tắt chuyển động"
            } else {
                "Bật chuyển động"
            })
            .size(12)
        )
        .style(style::tab(false))
        .padding([4, 8])
        .on_press(Msg::Motion)
    ]
    .align_y(iced::Center)
    .spacing(8);
    let workspace = a.terminal.is_some() || (a.editing_agents.is_none()
        && (a.links || !a.data.team.is_empty() || !a.data.jobs.is_empty()));
    let layout = |body: Element<'a, Msg>| {
        let content = if workspace {
            body
        } else {
            container(body)
                .padding([16, 22])
                .width(Fill)
                .height(Fill)
                .into()
        };
        let page: Element<'a, Msg> = container(column![
            toolbar(a),
            content,
            container(Space::new(Fill, 1)).style(style::divider),
            container(footer).padding([3, 14]).height(33).center_y(33).width(Fill).style(style::chrome)
        ])
        .width(Fill)
        .height(Fill)
        .style(move |theme| style::stage(theme, a.native_glass))
        .into();
    if a.pet.expanded {
        let mut items = column![row![
            text("Thông báo").size(25).font(BOLD),
            horizontal_space(),
            button("Đã đọc tất cả")
                .style(style::ghost)
                .on_press(Msg::ClearInbox),
            button("Quay lại")
                .style(style::main_button)
                .on_press(Msg::Inbox)
        ]
        .spacing(10)]
        .spacing(12);
        if a.pet.alerts.is_empty() {
            items = items.push(text("Chưa có cập nhật mới.").color(sub()));
        }
        for alert in &a.pet.alerts {
            items = items.push(if matches!(alert.change, pet::Change::Analyzed { .. }) {
                pet::result_card(a, alert, false, false)
            } else {
                pet::notice(alert, false)
            });
        }
        if a.pending_notice.is_some() {
            items = items.push(
                text("Đang chờ tải chi tiết task từ ClickUp…")
                    .size(14)
                    .color(sub()),
            );
        }
            let width = a.size.width.min(480.);
            let drawer = opaque(container(scrollable(items).height(Fill))
                .padding(16).width(width).height(Fill).style(style::drawer));
            let slide = if a.motion {
                let progress = (a.drawer_opened.elapsed().as_secs_f32() / 0.22).clamp(0., 1.);
                width * (1. - progress).powi(3)
            } else { 0. };
            return stack![page, container(drawer)
                .height(Fill).align_right(Fill).clip(true)
                .padding(iced::Padding::new(0.).top(52.).bottom(34.).right(-slide))].into();
        }
        if let Some(alert) = a.pet.visible_bubble().filter(|item| {
            !a.pet.expanded && a.editing_agents.is_none() && !a.setup
                && matches!(item.change, pet::Change::Analyzed { .. })
        }) {
            let card = opaque(container(pet::result_card(a, alert, false, true)).width(386));
            stack![
                page,
                container(card).align_right(Fill).align_bottom(Fill)
                    .padding(iced::Padding::new(16.).bottom(48.))
            ].into()
        } else {
            page
        }
    };
    if let Some(content) = watching {
        return layout(content);
    }
    if let Some(term) = &a.terminal {
        #[cfg(windows)]
        if native_terminal::standalone() {
            return native_terminal::view(a, term);
        }
        #[cfg(any(windows, target_os = "macos"))]
        let content = column![native_terminal::view(a, term),
            container(Space::new(Fill, Fill)).style(|_| container::Style::default().background(style::CHROME))
        ].into();
        #[cfg(not(any(windows, target_os = "macos")))]
        let content = term.view();
        return layout(content);
    }
    if let Some(settings) = &a.editing_agents {
        let mut rows = column![
            row![
                column![
                    text("Agent theo giai đoạn").font(BOLD).size(23),
                    text("Claude CLI  ·  Cấu hình chung cho các dự án")
                        .size(14)
                        .color(sub())
                ]
                .spacing(4)
                .width(Fill),
                button("Dùng gợi ý")
                    .style(style::ghost)
                    .padding([8, 12])
                    .on_press(Msg::AgentPreset)
            ]
            .align_y(iced::Center),
            container(row(agents::STAGES.iter().enumerate().map(|(i, stage)| {
                container(text(format!("{} · {stage}", i + 1)).size(12)
                    .color(cyan()))
                    .padding([6, 9]).style(style::pill_group).into()
            }))).padding(6).width(Fill).style(style::panel),
            row![
                text("GIAI ĐOẠN").width(145),
                text("AGENT").width(Fill),
                text("MODEL").width(148),
                text("HƯỚNG DẪN").width(110)
            ]
            .spacing(12)
        ]
        .spacing(11);
        for (i, p) in settings.profiles.iter().enumerate() {
            let mut roles = agents::ROLES.map(String::from).to_vec();
            if let Some((name, _)) = &p.custom {
                roles.push(name.clone());
            }
            let stage = text(agents::STAGES[i]).size(15).font(BOLD).width(145);
            rows = rows.push(
                row![
                    stage,
                    pick_list(roles, Some(p.role.clone()), move |s| Msg::AgentEdit(
                        i, false, s
                    ))
                    .text_size(15)
                    .padding(9)
                    .style(style::select)
                    .width(Fill),
                    pick_list(
                        agents::MODELS.map(String::from),
                        Some(p.model.clone()),
                        move |s| Msg::AgentEdit(i, true, s)
                    )
                    .text_size(15)
                    .padding(9)
                    .style(style::select)
                    .width(148),
                    button(text(p.custom.as_ref().map_or("Chọn .md", |(name, _)| name.as_str())).size(13))
                        .style(style::ghost)
                        .padding([9, 14])
                        .on_press(Msg::AgentPick(i))
                        .width(110)
                ]
                .spacing(12)
                .align_y(iced::Center),
            );
        }
        rows=rows.push(text("Đánh dấu Review hoặc Kiểm thử để chạy thêm phiên độc lập. Phân tích AI và build APK vẫn bật theo từng dự án. Tệp .md chỉ cung cấp nội dung hướng dẫn.").size(14).color(sub()));
        let dirty = settings != &a.data.agents;
        let controls = row![
            text(if dirty { "Chưa lưu" } else { "Đã lưu" })
                .color(if dirty {
                    style::amber()
                } else {
                    style::accent(Done)
                })
                .size(14),
            horizontal_space(),
            button("Đặt lại").style(button::text).on_press(Msg::Agents),
            button(text("Lưu cấu hình").font(BOLD))
                .style(style::main_button)
                .padding([11, 18])
                .on_press_maybe(
                    (dirty && !a.busy).then(|| Msg::Go(Action::Agents(settings.clone())))
                )
        ]
        .spacing(10)
        .align_y(iced::Center);
        return layout(
            container(
                column![
                    scrollable(rows.padding(iced::Padding::new(0.).right(16.)))
                        .height(Fill)
                        .style(style::scroll),
                    controls
                ]
                .spacing(12),
            )
            .width(Fill)
            .height(Fill)
            .padding(20)
            .style(style::panel)
            .into(),
        );
    }
    if !a.links && a.data.jobs.is_empty() && a.data.team.is_empty() {
        if a.setup {
            let ready = can_connect(a);
            let form=column![
                text("Kết nối ClickUp").font(BOLD).size(25),
                credentials(a),
                text("NeuraTask tự tìm Workspace. Token được lưu trong kho bảo mật sau khi đồng bộ thành công.").size(14).color(sub()),
                row![
                    button("Quay lại")
                        .style(style::ghost)
                        .padding([11, 16])
                        .on_press(Msg::Page(false)),
                    horizontal_space(),
                    button(
                        text(if a.busy {
                            "Đang kết nối…"
                        } else {
                            "Kết nối"
                        })
                        .font(BOLD)
                    )
                    .style(style::main_button)
                    .padding([11, 17])
                    .on_press_maybe(ready.then_some(Msg::Connect))
                ]
                .align_y(iced::Center)
            ]
            .spacing(13)
            .width(Fill);
            let intro = column![
                bot::avatar(a.t, a.motion && a.focused, a.busy, cyan(), 158.),
                text("Tìm công việc của bạn").size(18).font(BOLD),
                text("Sau khi kết nối, bạn có thể chọn dự án và liên kết với thư mục trên máy.")
                    .size(15)
                    .color(sub())
                    .width(260)
                    .center()
            ]
            .align_x(iced::Center)
            .spacing(12)
            .width(Fill);
            return layout(
                container(
                    container(
                        row![
                            intro,
                            container(form).style(style::panel).padding(24).width(Fill)
                        ]
                        .align_y(iced::Center)
                        .spacing(24),
                    )
                    .max_width(890)
                    .padding(26),
                )
                .center(Fill)
                .style(style::hero)
                .into(),
            );
        }
        let hello = column![
            text("Công việc ClickUp\ntrên máy của bạn")
                .size(36)
                .font(BOLD)
                .line_height(iced::widget::text::LineHeight::Relative(1.18)),
            text("Kết nối Workspace để xem task, phân tích yêu cầu và mở phiên Claude.")
                .size(16)
                .color(sub())
                .line_height(iced::widget::text::LineHeight::Relative(1.45)),
            button(text("Kết nối ClickUp").size(16).font(BOLD))
                .padding([14, 23])
                .style(style::main_button)
                .on_press(Msg::Setup)
        ]
        .spacing(19)
        .width(Fill);
        #[cfg(windows)]
        let hello = hello.push(if a.parked.is_empty() {
            button("PowerShell").on_press_maybe((!a.busy).then_some(Msg::PowerShell))
        } else {
            button("Terminal").on_press(Msg::Grid(None))
        });
        let greeting = row![
            hello,
            bot::avatar(a.t, a.motion && a.focused, a.busy, cyan(), 236.)
        ]
        .align_y(iced::Center)
        .spacing(10);
        return layout(
            container(container(greeting).max_width(910).padding(34))
                .center(Fill)
                .style(style::hero)
                .into(),
        );
    }
    let mut left = column![
        text(if a.links { "Dự án" } else { "Công việc" })
            .size(24)
            .font(BOLD),
        text_input(
            if a.links {
                "Tìm dự án hoặc ID"
            } else {
                "Tìm task, dự án hoặc ID"
            },
            &a.query
        )
        .style(style::field)
        .on_input(|v| Msg::Set(11, v))
        .padding([9, 10])
    ]
    .spacing(10);
    let mut bar = row![].spacing(12).align_y(iced::Center);
    let mut detail_head = column![];
    let mut right = column![].spacing(12);
    let mut list = column![].spacing(9);
    let q = a.query.to_lowercase();
    if a.links {
        left = left.push(
            button("+  Liên kết mới")
                .style(style::ghost)
                .padding([9, 12])
                .width(Fill)
                .on_press(Msg::Edit(String::new())),
        );
        left = left.push(
            pick_list(
                vec![
                    "Tất cả".to_string(),
                    "Đã liên kết".into(),
                    "Chưa liên kết".into(),
                ],
                Some(a.project_filter.clone()),
                Msg::ProjectFilter,
            )
            .style(style::select)
            .padding(9)
            .width(Fill),
        );
        let choices = link_choices(&a.data);
        let mut counts = [0usize; 2];
        let mut shown = 0;
        for choice in &choices {
            if !choice.to_string().to_lowercase().contains(&q) {
                continue;
            }
            counts[choice.linked as usize] += 1;
            if a.project_filter != "Tất cả" && a.project_filter != choice.label() {
                continue;
            }
            shown += 1;
            list = list.push(
                button(
                    column![
                        row![
                            style::project_mark(&choice.id, &choice.name),
                            text(choice.name.clone())
                                .size(16)
                                .font(BOLD)
                                .color(fg())
                                .width(Fill)
                        ]
                        .spacing(9)
                        .align_y(iced::Center),
                        row![
                            style::badge(choice.label(), choice.color()),
                            horizontal_space(),
                            text(choice.id.clone()).size(12).color(sub())
                        ]
                        .spacing(5)
                        .align_y(iced::Center)
                    ]
                    .spacing(7),
                )
                .width(Fill)
                .padding(11)
                .style(style::item(a.form.id == choice.id))
                .on_press(Msg::Edit(choice.id.clone())),
            );
        }
        left = left.push(
            row![
                text(format!("{} đã liên kết", counts[1]))
                    .size(13)
                    .font(BOLD)
                    .color(style::accent(Done)),
                horizontal_space(),
                text(format!("{} chưa liên kết", counts[0]))
                    .size(13)
                    .font(BOLD)
                    .color(style::amber())
            ]
            .align_y(iced::Center),
        );
        if shown == 0 {
            list = list.push(
                text(if choices.is_empty() {
                    "Đồng bộ để tải danh sách dự án."
                } else {
                    "Không có dự án phù hợp."
                })
                .color(sub())
                .size(14),
            );
        }
        let connected = !a.data.team.is_empty();
        let workspace = if a.data.workspace_name.is_empty() {
            &a.data.team
        } else {
            &a.data.workspace_name
        };
        let p = a.form.clone();
        let current = a.data.projects.iter().find(|x| x.id == p.id);
        let project_name = choices.iter().find(|item| item.id == p.id)
            .map(|item| item.name.as_str()).filter(|name| !name.is_empty())
            .unwrap_or(if p.id.is_empty() { "Liên kết dự án mới" } else { p.id.as_str() });
        let tabs = row(ProjectSection::ALL.into_iter()
            .filter(|section| section.available(&p))
            .map(|section| {
            let selected = a.project_section == section;
            button(text(section.label()).size(13).font(style::MEDIUM))
                .style(style::glass_nav(selected)).padding([7, 10])
                .on_press(Msg::ProjectSection(section)).into()
        })).spacing(5).wrap();
        detail_head = detail_head.push(column![
            row![
                text(project_name.to_owned()).size(23).font(BOLD).width(Fill),
                style::badge(if current.is_some() { "Đã liên kết" } else { "Chưa liên kết" },
                    if current.is_some() { style::accent(Done) } else { style::amber() }),
            ].spacing(8).align_y(iced::Center),
            container(tabs).style(style::pill_group).padding(4),
        ].spacing(9));
        if a.project_section == ProjectSection::Environment && p.prepares_qa_environment() {
            if let Some(saved) = current {
                right = right.push(environment_settings(a, saved));
            } else {
                right = right.push(style::title("Môi trường dự án"))
                    .push(text("Lưu liên kết trong Tổng quan để thêm profile máy chủ và DB.").size(14).color(sub()))
                    .push(button("Về Tổng quan").style(style::ghost)
                        .on_press(Msg::ProjectSection(ProjectSection::Overview)));
            }
        }
        if a.project_section == ProjectSection::Integrations
            || !connected && a.project_section == ProjectSection::Overview
        {
            right = right.push(row![
                style::title("Workspace ClickUp"),
                horizontal_space(),
                text(workspace).size(14).color(sub()),
                button(if a.edit_token { "Đóng" } else { "Đổi token" }).style(style::ghost)
                    .on_press_maybe(connected.then_some(Msg::EditToken))
            ].spacing(8).align_y(iced::Center));
            if !connected || a.edit_token {
                right = right.push(row![
                    credentials(a),
                    button(if connected { "Cập nhật token" } else { "Kết nối" })
                        .padding([10, 12]).style(style::main_button)
                        .on_press_maybe(can_connect(a).then_some(Msg::Connect))
                ].spacing(10).align_y(iced::Center));
            }
        }
        if connected && a.project_section == ProjectSection::Integrations {
            right = right.push(column![
                style::title("Pull request Bitbucket"),
                text("Token dùng chung cho workspace trên máy này.").size(14).color(sub()),
                row![
                    text_input("API token có quyền tạo PR", &a.bitbucket_token)
                        .secure(true).style(style::field).padding(9).on_input(Msg::BitbucketToken),
                    button("Lưu token").style(style::ghost)
                        .on_press_maybe((!a.busy && !a.bitbucket_token.trim().is_empty())
                            .then_some(Msg::SaveBitbucketToken)),
                ].spacing(8).align_y(iced::Center)
            ].spacing(6));
        }
        if a.show_accounts {
            right = right.push(row![
                style::title("Tài khoản test"),
                horizontal_space(),
                button("Về Review & QA").style(style::ghost).on_press(Msg::Accounts)
            ].align_y(iced::Center));
            if let Some(saved) = current {
                right = right.push(text(format!("Dự án {}", saved.id)))
                    .push(text("Mỗi vai trò có một tài khoản. Lưu lại cùng tên để cập nhật.").size(14));
                for role in saved.roles.iter().chain(&saved.pending_roles) {
                    let key = format!("forget/{role}");
                    right = right.push(row![
                        text(if saved.runner.is_empty() {
                            format!("{role}  •  Agent QA")
                        } else {
                            role.clone()
                        }).width(Fill),
                        if a.confirm == key {
                            go(
                                "Xác nhận xóa",
                                Action::Forget(saved.id.clone(), role.clone()),
                            )
                            .style(button::danger)
                        } else {
                            button("Xóa")
                                .on_press(Msg::Confirm(key))
                                .style(button::text)
                        }
                    ]);
                }
                right = right
                    .push(
                        text_input("Vai trò, ví dụ QA", &a.role)
                            .padding(9)
                            .style(style::field)
                            .padding(9)
                            .on_input(|s| Msg::Set(15, s)),
                    )
                    .push(
                        text_input("Tên đăng nhập", &a.username)
                            .padding(9)
                            .style(style::field)
                            .padding(9)
                            .on_input(|s| Msg::Set(16, s)),
                    )
                    .push(
                        text_input("Mật khẩu test", &a.pass)
                            .padding(9)
                            .secure(true)
                            .style(style::field)
                            .padding(9)
                            .on_input(|s| Msg::Set(17, s)),
                    );
                bar = bar.push(
                    button("Lưu vào kho bảo mật")
                        .style(style::main_button)
                        .padding([10, 16])
                        .on_press_maybe(
                            (!a.busy
                                && !a.role.trim().is_empty()
                                && !a.username.trim().is_empty()
                                && !a.pass.is_empty())
                            .then_some(Msg::Account),
                        ),
                );
                if saved.runner.is_empty() {
                    right = right.push(text(
                        "Agent QA nhận tên vai trò và hướng dẫn test. Tên đăng nhập và mật khẩu vẫn nằm trong kho bảo mật.",
                    ))
                }
            } else {
                right = right.push(text("Lưu liên kết trước khi thêm tài khoản test."))
            }
        } else if matches!(a.project_section, ProjectSection::Overview | ProjectSection::Build | ProjectSection::Qa) {
            if a.project_section == ProjectSection::Overview {
                let lists = choices.into_iter().filter(|choice| is_clickup_list_id(&choice.id)).collect::<Vec<_>>();
                let selected = lists.iter().find(|w| w.id == p.id).cloned();
                right = right
                    .push(row![
                        style::title("Liên kết dự án"),
                        horizontal_space(),
                        button("Sao chép mẫu task").style(style::ghost)
                            .padding([7, 10]).on_press(Msg::CopyTemplate)
                    ].align_y(iced::Center))
                    .push(text("List ClickUp").size(15).font(BOLD))
                    .push(
                        pick_list(lists, selected, |w| Msg::Edit(w.id))
                            .text_size(15)
                            .placeholder("Chọn List từ các task đã đồng bộ")
                            .style(style::select)
                            .width(Fill)
                            .padding(11),
                    )
                    .push(text("Thư mục mã nguồn").size(15).font(BOLD))
                    .push(
                        row![
                            text_input("Chọn thư mục gốc Git", &p.repo)
                                .on_input(|s| Msg::Set(1, s))
                                .style(style::field)
                                .padding(11),
                            button("Chọn thư mục")
                                .style(style::ghost)
                                .padding(11)
                                .on_press(Msg::Pick(1))
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    );
                let kind = if p.android() { "Mobile Android" }
                    else if p.web() { "Frontend web" }
                    else if p.backend() { "Backend" }
                    else { "Chưa xác định" };
                right = right.push(row![
                    text("Loại dự án").width(165),
                    text(kind).width(Fill),
                    button(if a.editing_project_kind { "Đóng" } else { "Chỉnh loại dự án" })
                        .style(style::ghost).padding([7, 9]).on_press(Msg::EditProjectKind),
                ].spacing(8).align_y(iced::Center));
                if a.editing_project_kind {
                    right = right.push(pick_list(["Mobile Android", "Frontend web", "Backend", "Chưa xác định"], Some(kind), |label| {
                        Msg::Kind(match label {
                            "Mobile Android" => "android_app",
                            "Frontend web" => "web",
                            "Backend" => "backend",
                            _ => "other",
                        }.into())
                    }).style(style::select).padding([7, 9]));
                }
                if current.is_some() && !is_clickup_list_id(&p.id) {
                    right = right.push(text("Đây là liên kết cũ. Nếu muốn chuyển sang liên kết theo List, hãy gỡ liên kết cũ trước để tránh trùng task.").size(14).color(sub()));
                }
            }
            if a.project_section == ProjectSection::Build {
                right = right.push(style::title("Build và deploy"));
                if !p.android() && !p.prepares_qa_environment() {
                    right = right.push(text("Chưa xác định loại dự án. Chỉ chỉnh trong Tổng quan nếu cần build hoặc deploy.").size(14).color(sub()))
                        .push(button("Về Tổng quan").style(style::ghost).on_press(Msg::ProjectSection(ProjectSection::Overview)));
                }
                if p.prepares_qa_environment() {
                    right = right
                        .push(text(if p.backend() { "Script deploy local" } else { "Script build web" }).font(BOLD).size(15))
                        .push(text_input("Ví dụ scripts/qa.ps1 hoặc scripts/qa.sh", &p.delivery_script)
                            .on_input(|s| Msg::Set(22, s)).padding(9).style(style::field))
                        .push(text("Script trong repo chỉ chạy sau khi Review đạt và bạn bấm tiếp tục.").size(14).color(sub()));
                    if p.backend() {
                        right = right
                            .push(text_input("http://127.0.0.1:8080/health", &p.local_api_url)
                                .on_input(|s| Msg::Set(23, s)).padding(9).style(style::field))
                            .push(text("URL kiểm tra backend local phải trả HTTP 2xx. QA dùng curl hoặc bộ test API của dự án.").size(14).color(sub()));
                    }
                }
                if p.android() {
                    let checking = a.device_check.as_ref().is_some_and(|check| check.result.is_none());
                    let status: Element<'_, Msg> = match a.device_check.as_ref().filter(|check| check.matches(&p)) {
                        Some(check) => match &check.result {
                            None => text("Đang kiểm tra kết nối ADB…").size(14).color(sub()).into(),
                            Some(Ok(devices)) if devices.is_empty() => {
                                text("ADB chưa thấy thiết bị nào.").size(14).color(sub()).into()
                            }
                            Some(Ok(devices)) if a.adb_connected_only && devices.iter().all(|device| device.state != "device") => {
                                text("Chưa có thiết bị ADB đã kết nối.").size(14).color(sub()).into()
                            }
                            Some(Ok(devices)) => column(devices.iter().filter(|device| !a.adb_connected_only || device.state == "device").map(|device| {
                                let configured = p.device_serials().contains(&device.serial.as_str());
                                let state = match device.state.as_str() {
                                    "device" => "Đã kết nối",
                                    "offline" => "Mất kết nối",
                                    "unauthorized" => "Chờ cấp quyền",
                                    state => state,
                                };
                                let label = if device.model.is_empty() { device.serial.clone() }
                                    else { format!("{} · {}", device.model, device.serial) };
                                row![
                                    text(label).size(13).width(Fill),
                                    text(state).size(13).color(if device.state == "device" { style::accent(Done) } else { style::amber() }),
                                    button(if configured { "Đã thêm" } else { "Thêm" }).style(style::ghost)
                                        .padding([4, 8]).on_press_maybe((!configured && device.state == "device")
                                            .then(|| Msg::AddQaDevice(device.serial.clone()))),
                                ].align_y(iced::Center).spacing(8).into()
                            })).spacing(4).into(),
                            Some(Err(reason)) => text(format!("Lỗi ADB · {reason}"))
                                .size(14).color(rose()).into(),
                        },
                        None => column![].into(),
                    };
                    right=right.push(text("Thư mục đầu ra APK").font(BOLD).size(15))
                        .push(row![text_input("app/build/outputs/apk/debug",&p.apk_dir).on_input(|v|Msg::Set(9,v)).padding(9).style(style::field),button("Chọn thư mục").padding(9).style(style::ghost).on_press(Msg::Pick(9))].spacing(8).align_y(iced::Center))
                        .push(text("Agent tự chọn lệnh build. NeuraTask chỉ gửi khi tìm thấy đúng một APK mới trong thư mục này hoặc thư mục con.").size(14).color(sub()));
                    right = right.push(
                        column![
                            text("Thiết bị kiểm thử Android").font(BOLD).size(15),
                            text_input("Serial được dùng cho QA, cách nhau bằng dấu phẩy", p.device_list())
                                .on_input(|s| Msg::Set(20, s)).padding(9).style(style::field),
                            text_input("Đường dẫn adb nếu ngoài PATH và Android SDK", &p.adb_path)
                                .on_input(|s| Msg::Set(21, s)).padding(9).style(style::field),
                            row![
                                text_input("IP:cổng của thiết bị đã ghép đôi", &a.adb_address)
                                    .on_input(Msg::AdbAddress).padding(9).style(style::field),
                                button("Kết nối Wi-Fi").style(style::ghost).padding([7, 9])
                                    .on_press_maybe((!checking && !a.adb_address.trim().is_empty()).then_some(Msg::ConnectDevice)),
                                button("Quét ADB").style(style::ghost).padding([7, 9])
                                    .on_press_maybe((!checking).then_some(Msg::CheckDevice)),
                            ].align_y(iced::Center).spacing(6),
                            checkbox("Chỉ hiện thiết bị đã kết nối", a.adb_connected_only)
                                .on_toggle(Msg::AdbConnectedOnly),
                            status,
                            text("Tự chọn ưu tiên thiết bị sẵn sàng theo thứ tự đã nhập. Bạn có thể chọn riêng trên từng task.").size(14).color(sub()),
                            checkbox("Tự thực thi task đã phân tích rõ và tiếp tục khi tester yêu cầu sửa", p.android_auto)
                                .on_toggle(Msg::AndroidAuto)
                        ].spacing(6)
                    );
                }
            }
            if a.project_section == ProjectSection::Qa {
                right = right.push(
                    row![
                        style::title("Review và QA"),
                        horizontal_space(),
                        button("Tài khoản test")
                            .style(style::ghost)
                            .padding([8, 11])
                            .on_press(Msg::Accounts)
                    ]
                    .align_y(iced::Center),
                );
                right = right.push(
                    row![
                        text("Claude CLI").width(165),
                        text_input("Tự tìm Claude CLI", &p.agent)
                            .on_input(|s| Msg::Set(4, s))
                            .style(style::field)
                            .padding(9),
                        button("Chọn")
                            .padding(9)
                            .style(style::ghost)
                            .on_press(Msg::Pick(4))
                    ]
                    .spacing(8)
                    .align_y(iced::Center),
                );
                right = right
                    .push(
                        row![
                            text("Bộ test tùy chọn").width(165),
                            text_input("Tệp thực thi ngoài kho Git", &p.runner)
                                .padding(7)
                                .style(style::field)
                                .padding(9)
                                .on_input(|s| Msg::Set(18, s)),
                            button("Chọn")
                                .padding([8, 12])
                                .style(style::ghost)
                                .on_press(Msg::Pick(18))
                        ]
                        .spacing(8)
                        .align_y(iced::Center),
                    )
                    .push(
                        column![
                            checkbox("Dùng kịch bản QA do Dev soạn", p.qa_from_dev)
                                .on_toggle(Msg::QaFromDev),
                            text(if p.qa_from_dev {
                                "Review và QA dùng kịch bản trong task. Dev có thể chỉnh bản Agent soạn sau khi lập trình."
                            } else {
                                "Review và QA dùng tệp kịch bản .md của Tester trên ClickUp."
                            }).size(14).color(sub()),
                            text("Hướng dẫn test theo vai trò").font(BOLD).size(15),
                            text_input("Ví dụ: Đọc docs/qa.md, kiểm tra quyền xem đơn của QA", &p.test_guide)
                                .on_input(|s| Msg::Set(19, s)).padding(9).style(style::field),
                            text(if p.runner.is_empty() {
                                "Agent QA chỉ kiểm tra chức năng thay đổi và vai trò bị ảnh hưởng. Ghi kịch bản hoặc đường dẫn trong repo, không nhập thông tin đăng nhập."
                            } else {
                                "Đang dùng bộ test ngoài. Xóa đường dẫn bộ test và lưu để chuyển sang Agent QA theo vai trò."
                            }).size(14).color(sub())
                        ].spacing(6),
                    )
                    .push(
                        checkbox("Claude CLI tự đọc dự án và phân tích task ClickUp", p.ai)
                            .on_toggle(Msg::Ai),
                    )
                    .push(
                        checkbox(
                            "Tự tiếp tục khi đúng tester trả lời trong luồng",
                            p.auto_reply,
                        )
                        .on_toggle(Msg::AutoReply),
                    );
                right = right
                    .push(text("Claude CLI dùng phiên đăng nhập Claude.ai trên máy.").size(14));
            }
            if current.is_some() && a.project_section == ProjectSection::Overview {
                bar = bar.push(if a.confirm == "remove" {
                    go("Xác nhận gỡ", Action::Remove(p.id.clone())).style(button::danger)
                } else {
                    button("Gỡ liên kết")
                        .on_press_maybe(current.is_some().then_some(Msg::Confirm("remove".into())))
                        .style(button::text)
                });
            }
            bar = bar.push(
                button(text(if current.is_some() { "Lưu cấu hình" } else { "Lưu liên kết" }).font(BOLD))
                    .style(style::main_button)
                    .padding([11, 18])
                    .on_press_maybe(
                        (connected && !a.busy && (is_clickup_list_id(&p.id) || current.is_some()) && !p.repo.trim().is_empty())
                            .then(|| Msg::Go(Action::Link(p.clone()))),
                    ),
            );
        }
    } else {
        let mut filters = vec!["Tất cả".to_string(), "Cần tôi xử lý".into(), "Lỗi".into()];
        filters.extend(
            [
                Link, Analyze, Info, Ready, Start, Run, Audit, Check, Tech, Question, Wait, Roles,
                AwaitChecks, AwaitEnvironment, CheckFailed, Review, Build, Upload, Tester, Close, Done,
            ]
            .map(|p| p.label().to_string()),
        );
        let picker_text = if a.size.width < 1010. { 11 } else { 12 };
        let sort_picker = pick_list(["Ưu tiên", "Hạn gần", "Tên A–Z", "ID"], Some(a.order), Msg::Sort)
            .style(style::select).text_size(picker_text).padding([7, 9]).width(FillPortion(4));
        let quick_labels = ["Tất cả", Info.label(), Wait.label(), Ready.label(), Review.label(), "Lỗi"];
        let mut quick_filters = row![].spacing(5);
        for label in quick_labels {
            let selected = a.filter == label;
            quick_filters = quick_filters.push(
                button(text(label).size(12)).padding([5, 8]).style(move |theme, status| {
                    if selected { style::main_button(theme, status) } else { style::ghost(theme, status) }
                }).on_press(Msg::Filter(label.into()))
            );
        }
        let extra_filter = !quick_labels.contains(&a.filter.as_str());
        quick_filters = quick_filters.push(
            pick_list(filters, extra_filter.then(|| a.filter.clone()), Msg::Filter)
                .placeholder("Thêm").width(if extra_filter { 118 } else { 67 })
                .style(style::select).text_size(11).padding([5, 7])
        );
        list = list.spacing(12);
        let mut visible = Vec::new();
        let mut grouped = std::collections::BTreeMap::<String, (String, Vec<&Job>)>::new();
        for j in &a.data.jobs {
            let key = project_key(j);
            let in_scope = a.scope_key.is_empty() || key == a.scope_key;
            let group = grouped
                .entry(key)
                .or_insert_with(|| (group_title(j, &a.data), vec![]));
            if !task_matches(a, j, &group.0, &q) {
                continue;
            }
            group.1.push(j);
            if in_scope {
                visible.push(j);
            }
        }
        let mut groups = grouped.into_iter().collect::<Vec<_>>();
        groups.sort_by_key(|(key, (name, _))| (name.to_lowercase(), key.clone()));
        let mut options = vec![Scope(
            String::new(),
            format!("Tất cả dự án ({})", groups.len()),
        )];
        let mut titles = HashMap::new();
        let urgent_before = now().saturating_add(86_400_000);
        let current_year = chrono::Datelike::year(&chrono::Local::now());
        for (_, (name, _)) in &groups {
            *titles.entry(name.to_lowercase()).or_insert(0) += 1;
        }
        for (key, (name, mut tasks)) in groups {
            let folded = q.is_empty() && a.collapsed.contains(&key);
            let title = if titles[&name.to_lowercase()] > 1 {
                format!("{name} · {key}")
            } else {
                name
            };
            options.push(Scope(key.clone(), title.clone()));
            if tasks.is_empty() || (!a.scope_key.is_empty() && a.scope_key != key) {
                continue;
            }
            let project_color = style::project_color(&key);
            let head = row![
                style::project_mark(&key, &title),
                text(title).size(16).font(BOLD).width(Fill),
                text(tasks.len()).size(14).font(BOLD),
                text(if folded { "+" } else { "−" })
                    .size(18)
                    .font(style::MEDIUM)
            ]
            .spacing(8)
            .align_y(iced::Center);
            let mut group = column![button(head)
                .style(style::project_heading(project_color))
                .padding([7, 9])
                .width(Fill)
                .on_press_maybe(q.is_empty().then_some(Msg::Fold(key)))]
            .spacing(7);
            if folded {
                list = list.push(group);
                continue;
            }
            sort_tasks(
                &mut tasks,
                a.order,
                a.activity.as_ref().map(|x| x.id.as_str()),
            );
            for j in tasks {
                let live = a.activity.as_ref().filter(|run| run.applies_to(j));
                let accent = if live.is_some() {
                    steel()
                } else if j.inactive {
                    sub()
                } else if !j.error.is_empty() {
                    rose()
                } else {
                    style::accent(j.phase)
                };
                let label = if let Some(run) = live {
                    run.phase
                } else if j.inactive {
                    "Không còn được giao"
                } else if !j.error.is_empty() {
                    "Lỗi"
                } else if j.already_implemented() {
                    "Đã đúng yêu cầu"
                } else if j.phase == Run {
                    "Chờ tiếp tục"
                } else if j.phase == AwaitChecks {
                    "Chờ Review & QA"
                } else {
                    j.phase.label()
                };
                let session = a.parked.iter().find(|t| t.id == j.id && !t.ended);
                let terminal_label = session.map(|t| format!("Terminal {}", t.slot + 1));
                let status_label = terminal_label.unwrap_or_else(|| label.to_owned());
                let remote = j.remote.trim();
                let clickup_color = style::clickup_status_color(remote, &j.remote_color);
                let clickup = format!("ClickUp · {}", if remote.is_empty() { "—" } else { remote });
                let created = j.created_at.and_then(local_date).map_or_else(
                    || "Tạo —".into(),
                    |time| {
                        use chrono::Datelike;
                        let format = if time.year() == current_year {
                            "%d/%m"
                        } else {
                            "%d/%m/%y"
                        };
                        format!("Tạo {}", time.format(format))
                    },
                );
                let urgent = j.deadline > 0 && j.deadline <= urgent_before
                    && j.phase != Done && !j.inactive;
                let (card_date, date_color) = local_date(j.deadline).filter(|_| urgent)
                    .map_or((created, sub()), |time| (format!("Hạn {}", time.format("%d/%m")), rose()));
                let remote_status = text(clickup).size(12).font(style::MEDIUM).color(clickup_color)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph).width(Fill);
                let current = j.id == a.selected;
                let card = button(column![
                        row![
                            text(&j.id).font(iced::Font::MONOSPACE).size(10).color(sub()),
                            container(text(status_label).size(10).font(style::MEDIUM).color(accent))
                                .padding([2, 5]).style(style::tint(accent)),
                            horizontal_space(),
                            text(card_date).size(11).color(date_color).wrapping(iced::widget::text::Wrapping::None)
                        ].spacing(4).align_y(iced::Center),
                        container(text(excerpt(&j.title, 76)).size(15)
                            .font(if current { BOLD } else { style::MEDIUM })
                            .color(if current { project_color } else { fg() })
                            .line_height(iced::widget::text::LineHeight::Relative(1.25))
                            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                            .width(Fill)).max_height(38.).clip(true),
                        remote_status
                    ].spacing(5).width(Fill))
                    .padding([8, 8])
                    .width(Fill)
                    .style(style::task_row(current, project_color))
                    .on_press(Msg::Select(j.id.clone()));
                let (opacity, depth) = if current { (0.22, 4.) } else { (0.12, 2.) };
                group = group.push(style::glass_depth(card, 15., opacity, opacity, depth));
            }
            list = list.push(group);
        }
        let current = options.iter().find(|o| o.0 == a.scope_key).cloned();
        left = column![
            row![text("Công việc").size(20).font(BOLD).width(Fill),
                container(text(format!("{} task", visible.len())).size(12).color(sub()))
                    .padding([3, 8]).style(style::pill_group)]
                .align_y(iced::Center),
            text_input("Tìm task, dự án hoặc ID", &a.query).style(style::field)
                .size(13).on_input(|v| Msg::Set(11, v)).padding([8, 11]),
            row![pick_list(options, current, |o| Msg::TaskScope(o.0))
                    .width(FillPortion(6)).padding([7, 9]).text_size(picker_text).style(style::select),
                sort_picker].spacing(7),
            quick_filters.wrap()
        ].spacing(9);
        if let Some(j) = visible.iter().find(|j| j.id == a.selected) {
            let draft = a.drafts.get(&j.id).cloned().unwrap_or_default();
            let editable =
                j.start == 0 && !j.inactive && matches!(j.phase, Link | Analyze | Info | Ready);
            let editor = a.notes.get(&j.id);
            let note = editor
                .map(|c| c.text().trim().to_owned())
                .unwrap_or_else(|| j.note.trim().to_owned());
            let dirty = editable && note != j.note.trim();
            let live = a.activity.as_ref().filter(|run| run.applies_to(j));
            let color = if live.is_some() {
                steel()
            } else if j.error.is_empty() {
                style::accent(j.phase)
            } else {
                rose()
            };
            let overview = a.tab == TaskTab::Overview;
            let analysis_tab = a.tab == TaskTab::Analysis;
            let project = a.data.projects.iter().find(|p| p.id == j.list);
            let has_error = live.is_none() && !j.error.is_empty();
            let claude_failure = has_error
                .then(|| claude::Failure::from_saved(&j.error))
                .flatten();
            let analysis_failed = has_error
                && editable
                && (matches!(j.phase, Analyze | Info) || claude_failure.is_some());
            let saved = project.is_some_and(|p| analysis::session(j, p).is_some());
            let opts = a.options.get(&j.id).cloned().unwrap_or_default();
            let project_name = group_title(j, &a.data);
            let identity_key = project_key(j);
            let project_color = style::project_color(&identity_key);
            let clickup_link: Element<'_, Msg> = if clickup_task_url(&j.id).is_some() {
                button(text("Mở trên ClickUp").size(12))
                    .style(style::ghost)
                    .padding([4, 8])
                    .on_press(Msg::OpenClickUp(j.id.clone()))
                    .into()
            } else {
                Space::new(0, 0).into()
            };
            let pr_action: Element<'_, Msg> = match &j.publication {
                pull_requests::Publication::Ready(url) | pull_requests::Publication::Merged(url) => {
                    if let Some(number) = pull_requests::link_number(url) {
                        button(text(format!("Mở PR #{number} ↗")).size(12).font(BOLD))
                            .style(style::main_button).padding([4, 8])
                            .on_press(Msg::OpenPullRequest(j.id.clone())).into()
                    } else {
                        Space::new(0, 0).into()
                    }
                },
                pull_requests::Publication::Failed(_) if !j.review_tree.is_empty() => button(text("Thử lại tạo PR").size(12))
                    .style(style::ghost).padding([4, 8]).on_press_maybe((!a.busy).then(||
                        Msg::Go(Action::RetryPullRequest(j.id.clone(), j.revision)))).into(),
                _ => Space::new(0, 0).into(),
            };
            let identity = row![
                style::project_mark(&identity_key, &project_name),
                text(excerpt(&project_name, 32))
                    .size(15)
                    .font(BOLD)
                    .color(project_color),
                text(j.id.clone()).font(iced::Font::MONOSPACE).size(12).color(sub()),
                horizontal_space(),
                clickup_link,
                pr_action,
                style::badge(
                    if j.inactive {
                        "Đã ngừng giao"
                    } else if !j.error.is_empty() && live.is_none() {
                        "Có lỗi"
                    } else {
                        live.map(|r| r.phase).unwrap_or(match j.phase {
                            Ready if j.already_implemented() => "Đã đúng yêu cầu",
                            Run => "Chờ tiếp tục",
                            _ => j.phase.label(),
                        })
                    },
                    color
                )
            ]
            .spacing(8)
            .align_y(iced::Center);
            let prompt = if j.inactive {
                "Task này không còn được giao cho bạn."
            } else if let Some(activity) = live {
                if activity.phase == "Phân tích" {
                    "Mình đang phân tích yêu cầu."
                } else {
                    "Mình đang xử lý task này."
                }
            } else if a.parked.iter().any(|t| t.id == j.id && !t.ended) {
                "Phiên Claude vẫn đang mở."
            } else if dirty {
                "Bạn có ghi chú chưa lưu."
            } else if !j.inquiry.thread.is_empty() && j.inquiry.reply.is_empty() {
                "Mình đang chờ tester phản hồi."
            } else {
                match j.phase {
                    Info => "Bạn có thể bổ sung ở Ghi chú hoặc hỏi tester.",
                    Ready if j.already_implemented() => "Mã nguồn hiện tại đã đáp ứng yêu cầu. Không cần sửa mã.",
                    Ready => "Yêu cầu đã rõ. Bạn có thể bắt đầu thực thi.",
                    Run => "Lượt lập trình đã dừng. Chọn tiếp tục để kiểm tra lại.",
                    Audit => "Review mã nguồn sau bước lập trình.",
                    Check => "Kiểm tra độc lập các thay đổi sau bước lập trình.",
                    Roles => "Kiểm tra các luồng theo vai trò đã cấu hình.",
                    Analyze => "Mình sẽ đọc yêu cầu và ghi chú khi bạn phân tích.",
                    Link => "Liên kết thư mục mã nguồn để mình bắt đầu.",
                    Wait => "Mình đang chờ tester phản hồi.",
                    Done => match &j.publication {
                        pull_requests::Publication::Ready(_) => "PR đã sẵn sàng để bạn review và merge.",
                        pull_requests::Publication::Merged(_) => "PR đã được merge trên Git.",
                        pull_requests::Publication::Pending => "ClickUp đã Closed. Đang chuẩn bị PR.",
                        pull_requests::Publication::NoChanges => "Task đã Closed. Nhánh task không có thay đổi cần đưa vào PR.",
                        pull_requests::Publication::Failed(reason) => reason,
                        _ => "Task đã hoàn tất.",
                    },
                    Review => "Bạn xem lại thay đổi trước khi duyệt nhé.",
                    Question => "Bạn kiểm tra câu hỏi trước khi gửi nhé.",
                    Tech if j.qa_blocked => "QA cần bạn xem kết quả và chọn cách tiếp tục.",
                    Tech => "Mình cần bạn kiểm tra vướng mắc kỹ thuật.",
                    AwaitChecks => "Đã lập trình xong. Chưa kiểm thử. Bấm Chạy Review và QA để bắt đầu kiểm tra.",
                    AwaitEnvironment if j.cfg.as_ref().is_some_and(Project::backend) =>
                        "Review đã đạt. Bấm Deploy local và chạy QA để kiểm thử backend.",
                    AwaitEnvironment => "Review đã đạt. Bấm Build web và chạy QA để kiểm thử frontend.",
                    CheckFailed => "Còn mục tiêu chưa đạt. Xem báo cáo để quyết định sửa tiếp hoặc build APK.",
                    Build => "Kiểm tra cấu hình Android trước khi build.",
                    Upload => "Kiểm tra tệp APK trước khi gửi lên ClickUp.",
                    Tester if j.upload_zip && !j.uploaded.is_empty() => "Đã gửi ZIP. Tester giải nén để cài APK, rồi xác nhận trên ClickUp.",
                    Tester if !j.uploaded.is_empty() => "Đã gửi APK. Chờ tester đóng task hoặc cập nhật yêu cầu trên ClickUp.",
                    Tester => "Đã bàn giao. Chờ tester đóng task trên ClickUp.",
                    _ => "Bạn có thể xem tiến độ trong Nhật ký.",
                }
            };
            let mut meta = if overview {
                row![
                    bot::avatar(a.t, a.motion && a.focused, live.is_some(), cyan(), 64.),
                    column![
                        text("NeuraTask")
                            .size(13)
                            .font(BOLD)
                            .color(style::CHROME_ACCENT),
                        text(prompt).size(15).color(style::CHROME_TEXT)
                    ]
                    .spacing(2)
                    .width(Fill)
                ]
                .spacing(8)
                .align_y(iced::Center)
            } else {
                row![].align_y(iced::Center)
            };
            let shortcut = |label: &'static str, msg: Option<Msg>| {
                button(text(label).size(13).font(BOLD))
                    .padding([7, 10])
                    .style(style::ghost)
                    .on_press_maybe(msg)
            };
            let terminal_shortcut = |label: &'static str, msg: Option<Msg>| {
                shortcut(label, msg).style(move |theme, status| {
                    if overview {
                        style::assistant_button(theme, status)
                    } else {
                        style::ghost(theme, status)
                    }
                })
            };
            if let Some(t) = a.parked.iter().find(|t| t.id == j.id) {
                meta = meta.push(terminal_shortcut(
                    "Về phiên đang mở",
                    Some(Msg::Grid(Some(t.slot))),
                ));
            } else if editable && project.is_some() && !analysis_failed {
                if live.is_some() {
                    meta = meta.push(terminal_shortcut(
                        "Xem trực tiếp",
                        Some(Msg::Watch(Some(j.id.clone()))),
                    ));
                } else if saved {
                    meta = meta.push(terminal_shortcut(
                        "Mở terminal",
                        (!a.busy).then_some(Msg::OpenTerm(j.id.clone())),
                    ));
                } else {
                    meta = meta.push(
                        tooltip(
                            terminal_shortcut(
                                "Phân tích với CLI",
                                (!a.busy && !dirty).then_some(Msg::AnalyzeChat(j.id.clone())),
                            ),
                            text("Claude tự đọc dự án và phân tích task trước khi mở terminal")
                                .size(13),
                            tooltip::Position::Bottom,
                        )
                        .style(style::panel)
                        .padding(8),
                    );
                }
            } else if terminal::allowed(j) && (!j.session.is_empty() || (a.busy && j.phase == Run))
                && !(overview && live.is_some_and(|activity| activity.phase == "Lập trình"))
            {
                meta = meta.push(
                    tooltip(
                        terminal_shortcut(
                            if a.queued.as_ref() == Some(&j.id) {
                                "Hủy chờ"
                            } else if a.busy {
                                "Mở sau lượt này"
                            } else {
                                "Mở terminal"
                            },
                            Some(Msg::OpenTerm(j.id.clone())),
                        ),
                        text("Chat trong nhánh task. Cần kiểm tra lại sau khi mở.").size(13),
                        tooltip::Position::Bottom,
                    )
                    .style(style::panel)
                    .padding(8),
                );
            }
            let current_step = task_step(j);
            let mut steps = row![].spacing(5).align_y(iced::Center);
            for (index, label) in ["ClickUp", "Phân tích", "Lập trình", "Review & QA", "Hoàn tất / APK"].into_iter().enumerate() {
                if index != 0 {
                    steps = steps.push(text("›").font(iced::Font::DEFAULT).size(12).color(sub()));
                }
                let color = if index == current_step && has_error {
                    rose()
                } else if index == current_step {
                    cyan()
                } else if index < current_step {
                    style::accent(Done)
                } else {
                    sub()
                };
                let label = if index < current_step { format!("✓ {label}") } else { label.to_owned() };
                let chip = container(text(label).size(12).font(style::MEDIUM).color(color)).padding([4, 8]);
                steps = steps.push(if index <= current_step { chip.style(style::pill_group) } else { chip });
            }
            let tab = |label: &'static str, mode| {
                let selected = a.tab == mode;
                button(text(label).font(if selected { BOLD } else { style::MEDIUM }).size(12))
                    .padding([7, 12]).style(style::glass_nav(selected))
                    .on_press(Msg::TaskTab(mode))
            };
            let tabs = row![
                tab("Tổng quan", TaskTab::Overview),
                tab("Phân tích", TaskTab::Analysis),
                tab(
                    if dirty {
                        "Ghi chú *"
                    } else if !j.note.is_empty() {
                        "Ghi chú •"
                    } else {
                        "Ghi chú"
                    },
                    TaskTab::Notes
                ),
                tab("Kịch bản QA", TaskTab::QaScenario),
                tab("ClickUp", TaskTab::ClickUp),
                tab(
                    if live.is_some() {
                        "Nhật ký •"
                    } else {
                        "Nhật ký"
                    },
                    TaskTab::History
                )
            ]
            .spacing(2);
            detail_head = detail_head.push(
                column![
                    identity,
                    text(&j.title)
                        .font(BOLD)
                        .size(21)
                        .line_height(iced::widget::text::LineHeight::Relative(1.18))
                        .color(fg())
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .width(Fill),
                    steps,
                    container(tabs).padding(4).style(style::pill_group),
                    container(Space::new(Fill, 1)).style(style::divider),
                ]
                .spacing(10),
            );
            if overview {
                right = right.push(if has_error {
                    task_error_panel(a, j, project, claude_failure.as_ref())
                } else {
                    style::glass_depth(container(meta)
                        .padding([7, 12])
                        .width(Fill)
                        .style(style::assistant), 16., 0.20, 0.40, 5.)
                });
            } else if !dirty && a.tab != TaskTab::Notes {
                bar = bar.push(meta);
            }
            if overview {
                right = right.push(container(clickup_task_metadata(j)).padding([9, 12])
                    .width(Fill).style(style::panel));
                if let Some(activity) = live.filter(|run| run.phase == "Phân tích") {
                    let mut progress = column![
                        row![
                            text(&activity.stage)
                                .font(BOLD)
                                .color(steel())
                                .size(16)
                                .width(Fill),
                            text(activity.elapsed()).size(16).font(BOLD).color(steel())
                        ]
                        .spacing(8),
                    ]
                    .spacing(7);
                    if activity.files > 0 {
                        progress = progress.push(text(format!(
                            "Đã đọc {} tệp  ·  {} tệp khớp từ khóa",
                            activity.files, activity.matches
                        )).size(14));
                    }
                    if !activity.detail.is_empty() {
                        progress = progress.push(text(&activity.detail).color(sub()).size(14));
                    }
                    right = right.push(
                        container(progress)
                            .width(Fill)
                            .padding(14)
                            .style(style::tint(steel())),
                    );
                }

                if let Some(run) = live.filter(|x| x.phase != "Phân tích") {
                    let latest = a
                        .sessions
                        .get(&j.id)
                        .and_then(|h| h.entries.back())
                        .and_then(|entry| entry.split_once('\n'))
                        .filter(|(heading, _)| heading.ends_with(run.phase))
                        .map(|(_, body)| body)
                        .unwrap_or("Đang xử lý…");
                    right = right.push(
                        container(
                            column![
                                row![
                                    text(&run.stage).font(BOLD).color(steel()).width(Fill),
                                    text(run.elapsed()).color(steel())
                                ]
                                .spacing(8),
                                text(excerpt(latest, 140)).size(14),
                                shortcut(
                                    "Xem nhật ký trực tiếp",
                                    Some(Msg::TaskTab(TaskTab::History))
                                )
                            ]
                            .spacing(9),
                        )
                        .width(Fill)
                        .padding(14)
                        .style(style::tint(steel())),
                    );
                }
                if live.is_none()
                    && j.start == 0
                    && !j.desc.trim().is_empty()
                    && a.confirm != "ask-tester"
                {
                    right = right.push(
                        container(column![
                            text("YÊU CẦU").size(12).font(BOLD).color(sub()),
                            text(excerpt(&j.desc, 220)).size(14).color(fg())
                                .line_height(iced::widget::text::LineHeight::Relative(1.45))
                        ].spacing(7)).padding(15).width(Fill).style(style::panel),
                    );
                }
            }
            if analysis_tab && saved && editable {
                right = right.push(
                    row![
                        text("Phiên phân tích Claude")
                            .font(BOLD)
                            .size(15)
                            .width(Fill),
                        shortcut(
                            "Cập nhật từ chat",
                            (!a.busy && !dirty).then_some(Msg::Go(Action::ScanChat(j.id.clone())))
                        )
                    ]
                    .align_y(iced::Center),
                );
            }
            if overview && j.attachment_cleanup != AttachmentCleanup::None {
                let status = match j.attachment_cleanup {
                    AttachmentCleanup::Pending | AttachmentCleanup::Verified if !j.attachment_cleanup_error.is_empty() =>
                        format!("Chưa dọn hết tệp đính kèm. {}", j.attachment_cleanup_error),
                    AttachmentCleanup::Pending | AttachmentCleanup::Verified => "Đang dọn tệp đính kèm trên ClickUp.".into(),
                    AttachmentCleanup::Removed => "Đã dọn tệp đính kèm trên ClickUp.".into(),
                    AttachmentCleanup::AlreadyAbsent => "Task không còn tệp cần dọn.".into(),
                    AttachmentCleanup::None => String::new(),
                };
                right = right.push(text(status).size(14)
                    .color(if j.attachment_cleanup_error.is_empty() { sub() } else { style::amber() }));
            }
            let quick_note = overview && editable && live.is_none() && j.phase == Info
                && editor.is_some() && a.confirm != "ask-tester";
            let note_panel = |content: &'a text_editor::Content, compact: bool| {
                let id = j.id.clone();
                let mut field = text_editor(content)
                    .height(if compact { 105. } else { (a.size.height * 0.32).clamp(135., 320.) })
                    .padding(11).size(15)
                    .placeholder("Nhập câu trả lời, quy tắc nghiệp vụ hoặc kết quả mong đợi…");
                if !a.busy {
                    field = field.on_action(move |action| Msg::NoteEdit(id.clone(), action));
                }
                let state = if dirty { "Chưa lưu" } else if j.note.is_empty() { "Riêng tư" } else { "Đã lưu" };
                let mut panel = column![
                    row![text(if compact { "Ghi chú riêng (đồng bộ tab Ghi chú)" } else { "Ghi chú riêng" })
                        .font(BOLD).size(if compact { 12 } else { 14 }), horizontal_space(),
                        style::badge(state, if dirty { style::amber() } else { cyan() })].align_y(iced::Center),
                    field,
                    text("Agent sẽ đọc khi phân tích và thực thi. Không cập nhật mô tả ClickUp.").size(13).color(sub())
                ].spacing(7).width(Fill);
                if compact && dirty {
                    panel = panel.push(go("Lưu và phân tích lại", Action::Note(j.id.clone(), j.revision, note.clone(), true)));
                }
                container(panel).width(Fill).padding(10).style(style::panel)
            };
            let has_report = !j.report.is_empty() && !matches!(j.phase, Analyze | Link);
            if analysis_tab && !has_report {
                right = right.push(
                    text(if live.is_some() {
                        "Claude đang phân tích. Báo cáo sẽ hiện ở đây khi hoàn tất."
                    } else {
                        "Chưa có báo cáo. Mở Tổng quan để chạy phân tích."
                    })
                    .color(sub())
                    .size(15),
                );
            }
            if has_report && (analysis_tab || (overview && live.is_none() && j.start == 0)) {
                let details = analysis_tab;
                let mut tabs = row![text("Gửi tester").font(BOLD).size(13).width(Fill)]
                    .spacing(6)
                    .align_y(iced::Center);
                if !details {
                    tabs = tabs.push(
                        button(
                            text(if a.preview.copied {
                                "Đã sao chép"
                            } else {
                                "Sao chép"
                            })
                            .size(14)
                            .font(BOLD),
                        )
                        .style(style::ghost)
                        .padding([8, 10])
                        .on_press(Msg::CopyBrief),
                    );
                }
                let waiting = !j.inquiry.thread.is_empty() && j.inquiry.reply.is_empty();
                let pending = !j.inquiry.tag.is_empty() && j.inquiry.thread.is_empty();
                let askable =
                    editable && !details && !waiting && !pending && matches!(j.phase, Info | Ready);
                if askable {
                    tabs = tabs.push(
                        button(text("Hỏi tester").size(14).font(BOLD))
                            .padding([8, 10])
                            .style(style::ghost)
                            .on_press_maybe((!a.busy).then_some(Msg::Confirm("ask-tester".into()))),
                    );
                }
                if details {
                    let mut settings = markdown::Settings::with_text_size(16);
                    settings.h1_size = iced::Pixels(22.);
                    settings.h2_size = iced::Pixels(19.);
                    settings.h3_size = iced::Pixels(17.);
                    let mut palette = markdown::Style::from_palette(style::theme().palette());
                    palette.inline_code_color = cyan();
                    palette.inline_code_highlight.background = iced::Background::Color(style::bg());
                    let rendered: Element<'_, markdown::Url> =
                        markdown::view(&a.preview.items, settings, palette);
                    let mut references = Vec::new();
                    for reference in j.report.split('`').skip(1).step_by(2).chain(
                        j.report.lines().filter_map(|line| {
                            line.strip_suffix(')').and_then(|line| line.rsplit_once(" (")).map(|(_, path)| path)
                        })
                    ) {
                        let file = reference.split(':').next().unwrap_or("");
                        if file.contains('.') && !file.starts_with('.') && !file.contains("://")
                            && !reference.chars().any(char::is_whitespace) && !references.contains(&reference)
                        {
                            references.push(reference);
                            if references.len() == 6 { break; }
                        }
                    }
                    if !references.is_empty() {
                        let chips = row(references.into_iter().map(|reference| {
                            button(text(reference).font(iced::Font::MONOSPACE).size(12))
                                .padding([5, 8]).style(style::ghost)
                                .on_press(Msg::CopyReference(reference.to_owned())).into()
                        })).spacing(6).wrap();
                        right = right.push(chips);
                    }
                    right = right.push(
                        container(rendered.map(|_| Msg::IgnoreLink))
                            .padding(12)
                            .width(Fill)
                            .style(style::panel),
                    );
                } else {
                    let tester = column![
                        tabs,
                        container(text(&a.preview.brief).size(13).color(fg())
                            .line_height(iced::widget::text::LineHeight::Relative(1.55)))
                        .padding(11).width(Fill).style(style::panel)
                    ].spacing(8).width(Fill);
                    let tester = container(tester).width(Fill).padding(14).style(style::panel);
                    if let Some(editor) = editor.filter(|_| quick_note) {
                        let notes = note_panel(editor, true);
                        right = if a.size.width >= 1240. {
                            right.push(row![tester, notes].spacing(12).align_y(iced::Alignment::Start))
                        } else {
                            right.push(tester).push(notes)
                        };
                    } else {
                        right = right.push(tester);
                    }
                }
                if askable && a.confirm == "ask-tester" {
                    let key = j.id.clone();
                    let entered = a
                        .options
                        .get(&key)
                        .map(|x| x.tester.as_str())
                        .unwrap_or("")
                        .trim();
                    let recipient = if entered.is_empty() {
                        j.task_tester.as_str()
                    } else {
                        entered
                    };
                    let valid = recipient != j.owner
                        && recipient.parse::<u64>().unwrap_or(0) > 0
                        && recipient.bytes().all(|b| b.is_ascii_digit());
                    let hint = if j.task_tester.is_empty() {
                        "Nhập ID tester ClickUp".into()
                    } else {
                        format!("Tester trên task • {}", j.task_tester)
                    };
                    right=right.push(container(column![
                        text("Gửi bình luận trên ClickUp").font(BOLD).size(16),
                        text("Chỉ gửi nội dung trong khung xanh phía trên và đề nghị trả lời trong luồng. Ghi chú riêng của bạn không được đính kèm.").size(14),
                        text_input(&hint,entered).on_input(move|s|Msg::Option(key.clone(),2,s)).padding(9).style(style::field),
                        row![button(text(if valid{format!("Gửi cho tester {recipient}")}else{"Chọn người nhận".into()}).size(14)).style(style::main_button).padding(10).on_press_maybe((valid&&!a.busy).then(||Msg::Go(Action::AskBrief(j.id.clone(),j.revision,recipient.into(),a.preview.brief.clone())))),
                            button("Hủy").style(button::text).on_press(Msg::Confirm(String::new()))].align_y(iced::Center).spacing(8)
                    ].spacing(8)).width(Fill).padding(12).style(style::panel));
                }
            }
            if overview {
                if !j.inquiry.tag.is_empty() && j.start == 0 {
                    if j.inquiry.thread.is_empty() {
                        right=right.push(text("Chưa xác nhận được kết quả gửi. Bot sẽ kiểm tra và không tự gửi lại.").color(style::amber()).size(14))
                    .push(go("Kiểm tra bình luận",Action::AskBrief(j.id.clone(),j.revision,String::new(),String::new())).style(style::ghost));
                    } else if j.inquiry.reply.is_empty() {
                        right = right.push(
                            text(format!(
                                "Đã gửi trên ClickUp · Chờ tester {} trả lời",
                                j.inquiry.tester
                            ))
                            .color(steel())
                            .size(14),
                        );
                    } else {
                        right = right
                            .push(
                                text(format!("Tester {} đã trả lời", j.inquiry.tester)).font(BOLD),
                            )
                            .push(text(&j.inquiry.reply).size(15));
                    }
                }
            }
            if editable {
                if let Some(content) = editor.filter(|_| a.tab == TaskTab::Notes) {
                    right = right.push(note_panel(content, false));
                }
                if a.tab == TaskTab::Notes || dirty {
                    bar = bar.push(button("Lưu riêng").style(style::ghost).padding([7, 12])
                        .on_press_maybe((!a.busy).then(|| Msg::Go(Action::Note(
                            j.id.clone(), j.revision, note.clone(), false
                        )))));
                    bar = bar.push(button("Lưu và phân tích lại").style(style::main_button).padding([7, 12])
                        .on_press_maybe((j.phase != Link && !a.busy).then(|| Msg::Go(Action::Note(
                            j.id.clone(), j.revision, note.clone(), true
                        )))));
                }
            }

            if a.tab == TaskTab::Notes && !editable {
                right = right.push(style::title("Ghi chú riêng")).push(
                    text(if j.note.is_empty() {
                        "Chưa có ghi chú cho task này."
                    } else {
                        j.note.as_str()
                    })
                    .size(15),
                );
            }
            if a.tab == TaskTab::QaScenario {
                let from_dev = j.cfg.as_ref().or(project).is_some_and(|p| p.qa_from_dev);
                right = right.push(style::title("Kịch bản kiểm thử"))
                    .push(text(if from_dev {
                        "Review và QA dùng kịch bản của Dev. Thêm hoặc chỉnh thao tác, điều kiện và kết quả mong đợi ở đây."
                    } else {
                        "Đính kèm một tệp .md trên ClickUp. Ghi thao tác và kết quả mong đợi cho từng ca. Thêm vai trò và dữ liệu mẫu nếu cần."
                    }).size(14).color(sub()))
                    .push(button("Sao chép gợi ý kịch bản .md").style(style::ghost)
                        .padding([7, 10]).on_press(Msg::CopyQaTemplate));
                let mut markdown = j.qa_files.iter().filter(|file| file.is_markdown()).peekable();
                if !from_dev && markdown.peek().is_none() {
                    right = right.push(text("Chưa thấy kịch bản .md. Thêm tệp trên ClickUp rồi chạy lại Review.").size(14).color(sub()));
                } else if !from_dev && j.can_edit_qa_scenario() && !a.busy {
                    let auto = QaFile { id: String::new(), name: "Tự chọn tệp kịch bản".into() };
                    let choices = std::iter::once(auto.clone()).chain(markdown.cloned()).collect::<Vec<_>>();
                    let selected = choices.iter().find(|file| file.id == j.qa_attachment).cloned().or(Some(auto));
                    let key = j.id.clone();
                    let revision = j.revision;
                    right = right.push(pick_list(choices, selected, move |file| {
                        Msg::Go(Action::QaFile(key.clone(), revision, file.id))
                    }).style(style::select).padding([7, 9]));
                }
                if let Some(source) = &j.qa_source {
                    right = right.push(text(format!("Tệp dùng cho Review & QA · {}", source.file.name))
                        .size(14).font(BOLD).color(cyan()));
                }
                right = right.push(text(if from_dev { "Kịch bản Dev" } else { "Ghi chú bổ sung cho QA" }).size(14).font(BOLD));
                if let Some(content) = a.qa_scenarios.get(&j.id) {
                    let key = j.id.clone();
                    let mut field = text_editor(content).height(160).size(15).padding(11)
                        .placeholder("Nhập các bước kiểm thử và kết quả mong đợi…");
                    if !a.busy && j.can_edit_qa_scenario() {
                        field = field.on_action(move |action| Msg::QaScenarioEdit(key.clone(), action));
                    }
                    let scenario = content.text().trim().to_owned();
                    right = right.push(field);
                    if j.can_edit_qa_scenario() {
                        bar = bar.push(button(if from_dev { "Lưu kịch bản Dev" } else { "Lưu ghi chú QA" }).style(style::main_button).padding([7, 12])
                            .on_press_maybe((!a.busy && scenario != j.qa_scenario).then(||
                                Msg::Go(Action::QaScenario(j.id.clone(), j.revision, scenario)))));
                    }
                }
                for (index, case) in j.qa_cases.iter().enumerate() {
                    right = right.push(container(column![
                        text(format!("Kịch bản {}", index + 1)).size(14).font(BOLD),
                        text(&case.steps).size(15),
                        text(format!("Mong đợi · {}", case.expected)).size(14).color(sub())
                    ].spacing(5)).width(Fill).padding(12).style(style::panel));
                }
            }
            if a.tab == TaskTab::History {
                if let Some(h) = a.sessions.get(&j.id).filter(|h| !h.entries.is_empty()) {
                    let open = h.toggle.unwrap_or(live.is_some());
                    let mut panel = column![row![
                        text(if let Some(run) = live {
                            format!("Claude · Trực tiếp  {}", run.elapsed())
                        } else {
                            "Nhật ký phiên Claude".into()
                        })
                        .font(BOLD)
                        .color(steel())
                        .size(16)
                        .width(Fill),
                        button(
                            text(if open {
                                "Thu gọn".into()
                            } else {
                                format!("Xem chi tiết ({})", h.entries.len())
                            })
                            .size(13)
                        )
                        .style(style::navigation(false))
                        .on_press(Msg::Session(j.id.clone(), !open))
                    ]
                    .align_y(iced::Center)]
                    .spacing(8);
                    if open {
                        let mut rows = column![].spacing(10);
                        for entry in &h.entries {
                            let (stamp, body) = entry.split_once('\n').unwrap_or(("", entry));
                            let mut block = column![text(stamp).size(12).color(sub())].spacing(3);
                            if ["Edit ", "Write ", "MultiEdit "]
                                .iter()
                                .any(|prefix| body.starts_with(prefix))
                            {
                                for line in body.lines() {
                                    let color = if line.starts_with("+ ") {
                                        iced::Color::from_rgb8(0, 112, 78)
                                    } else if line.starts_with("− ") {
                                        rose()
                                    } else {
                                        fg()
                                    };
                                    block = block.push(
                                        text(line)
                                            .font(iced::Font::MONOSPACE)
                                            .size(13)
                                            .color(color),
                                    );
                                }
                            } else {
                                block = block.push(text(body).size(14).color(fg()))
                            }
                            rows = rows.push(block);
                        }
                        if let Some(run) = live.filter(|run| !run.partial.is_empty()) {
                            rows = rows.push(column![
                                text("Claude đang viết…").size(12).color(steel()),
                                text(&run.partial).size(14)
                            ]);
                        }
                        panel = panel
                            .push(
                                scrollable(
                                    rows.width(Fill).padding(iced::Padding::new(0.).right(14)),
                                )
                                .height(284)
                                .anchor_bottom(),
                            )
                            .push(
                                text("Chỉ hiển thị trên máy đến khi thoát ứng dụng")
                                    .size(12)
                                    .color(sub()),
                            );
                    }
                    right = right.push(
                        container(panel)
                            .padding(12)
                            .width(Fill)
                            .style(style::tint(steel())),
                    );
                }

                if !j.output.is_empty() {
                    right = right
                        .push(style::title("Kết quả thực thi đầy đủ"))
                        .push(text(&j.output).size(15));
                }
                right = right.push(style::title("Mã nguồn"));
                if let Some(p) = j.cfg.as_ref().or(project) {
                    let line = |key: &'static str, value: String| {
                        row![
                            text(key).size(14).color(sub()).width(104),
                            button(text(value.clone()).size(13).font(iced::Font::MONOSPACE)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph))
                                .padding([4, 7]).style(style::ghost).on_press(Msg::CopyReference(value))
                        ]
                        .spacing(6)
                    };
                    let mut repo = column![line("Thư mục", p.repo.clone())].spacing(8);
                    if j.start > 0 {
                        repo = repo
                            .push(line("Nhánh gốc", p.branch.clone()))
                            .push(line("Nhánh task", format!("ths/{}-{}", j.id, j.start)))
                            .push(line("Worktree", work(j).display().to_string()));
                    } else {
                        repo = repo.push(
                            text("Nhánh gốc được xác định khi thực thi.")
                                .size(13)
                                .color(sub()),
                        );
                    }
                    right = right.push(
                        container(repo)
                            .padding(12)
                            .width(Fill)
                            .style(style::tint(cyan())),
                    );
                } else {
                    right = right.push(text("Chưa liên kết dự án.").color(sub()));
                }
                if !j.passed.is_empty() {
                    right = right.push(text(format!("Đã kiểm thử • {}", j.passed.join(", "))))
                }
                if !j.log.is_empty() {
                    right = right
                        .push(style::title("Lịch sử task"))
                        .push(text(j.log.join("\n")).size(14))
                }
            }
            if a.tab == TaskTab::ClickUp {
                right = right
                    .push(style::title("Yêu cầu ClickUp"))
                    .push(clickup_task_metadata(j))
                    .push(
                        text(if j.desc.trim().is_empty() {
                            "Chưa có mô tả."
                        } else {
                            &j.desc
                        })
                        .size(15),
                    );
                if j.deadline > 0 {
                    right = right.push(text(format!("Hạn ClickUp • {}", date(j.deadline))))
                }
                if j.original_estimate > 0 {
                    right = right.push(
                        text(format!(
                            "Ước lượng trên ClickUp • {} phút",
                            j.original_estimate / 60000
                        ))
                        .size(14),
                    );
                }
                if j.phase == Ready {
                    if !j.task_tester.is_empty() {
                        right = right.push(
                            text(format!("Tester trên task • {}", j.task_tester))
                                .size(14)
                                .color(sub()),
                        );
                    }
                    right = right.push(
                        go("Xem trạng thái ClickUp", Action::Workflow(j.id.clone()))
                            .style(style::ghost),
                    );
                    if !j.workflow.active.is_empty() || !j.workflow.done.is_empty() {
                        let defaults = j
                            .workflow
                            .choose(&TaskOptions::default())
                            .ok()
                            .unwrap_or_default();
                        for (i, label, xs, value, default) in [
                            (0, "Bắt đầu", &j.workflow.active, &opts.active, defaults.0),
                            (1, "Hoàn tất", &j.workflow.done, &opts.done, defaults.1),
                        ] {
                            let key = j.id.clone();
                            let current = if value.is_empty() {
                                default
                            } else {
                                value.clone()
                            };
                            right = right.push(
                                row![
                                    text(label).width(95),
                                    pick_list(
                                        xs.clone(),
                                        xs.iter().find(|v| **v == current).cloned(),
                                        move |v| Msg::Option(key.clone(), i, v)
                                    )
                                    .placeholder("Chọn trạng thái")
                                    .width(Fill)
                                    .style(style::select)
                                    .padding(8)
                                ]
                                .align_y(iced::Center),
                            );
                        }
                    }
                    right = right.push(
                    text("Khi thực thi, NeuraTask tạo worktree và cập nhật trạng thái theo List của task.")
                        .size(14)
                        .color(sub()),
                );
                }
                if live.is_none() && !j.file_status.is_empty() {
                    let sent = j
                        .file_status
                        .iter()
                        .filter(|s| s.ends_with("Đã gửi Claude"))
                        .count();
                    right = right.push(
                        text(format!(
                            "ClickUp · {} bình luận · {} tệp đã gửi Claude · {} mục chưa gửi",
                            j.comments.len(),
                            sent,
                            j.file_status.len() - sent
                        ))
                        .size(13)
                        .color(if sent == j.file_status.len() {
                            sub()
                        } else {
                            style::amber()
                        }),
                    );
                }
                if !j.comments.is_empty() || !j.file_status.is_empty() {
                    right = right.push(style::title("Trao đổi và tệp ClickUp"));
                    for item in &j.file_status {
                        right = right.push(text(item).size(14).color(
                            if item.ends_with("Đã gửi Claude") {
                                style::accent(Done)
                            } else {
                                style::amber()
                            },
                        ));
                    }
                }
                if !j.watchers.is_empty() {
                    right =
                        right.push(text(format!("Theo dõi • {}", j.watchers.join(", "))).size(14))
                }
                if j.file_status.is_empty() && !j.attachments.is_empty() {
                    right = right.push(text(format!("Tệp đính kèm • {}", j.attachments.join(", "))))
                }
                for c in &j.comments {
                    right = right.push(text(c).size(14));
                }
            }
            if overview {
                if !a.busy && !j.inactive && (matches!(j.phase, AwaitChecks | Audit | Check)
                    || j.phase == Tech && j.blocked_stage.is_some_and(|phase| matches!(phase, Audit | Check)))
                {
                    if let Some(cfg) = j.cfg.as_ref().filter(|cfg| cfg.android()) {
                        let settings = project.filter(|p| p.repo == cfg.repo && p.android()).unwrap_or(cfg);
                        let serials = settings.device_serials();
                        if serials.is_empty() {
                            right = right.push(text("Thêm thiết bị ADB trong Dự án → Build & Deploy để chạy QA Android.").size(14).color(sub()));
                        } else {
                            let automatic = "Tự chọn thiết bị sẵn sàng";
                            let preferred = opts.device.as_deref().unwrap_or(&j.qa_device);
                            let selected = if preferred.is_empty() { automatic } else { preferred };
                            let choices = std::iter::once(automatic.to_owned())
                                .chain(serials.into_iter().map(str::to_owned)).collect::<Vec<_>>();
                            let id = j.id.clone();
                            right = right.push(
                                row![
                                    text("Thiết bị QA").font(BOLD).size(14),
                                    pick_list(choices, Some(selected.to_owned()), move |choice| {
                                        Msg::QaDevice(id.clone(), if choice == automatic { String::new() } else { choice })
                                    }).style(style::select).padding([6, 9]),
                                ].spacing(8).align_y(iced::Center)
                            );
                        }
                    }
                }
                if j.phase == Question && !j.qa_question.is_empty() {
                    right = right.push(container(column![
                        text("Câu hỏi về kịch bản QA").size(15).font(BOLD),
                        text(&j.qa_question).size(15)
                    ].spacing(6)).padding(12).width(Fill).style(style::panel));
                }
                if live.is_none() && !j.output.is_empty() && (j.phase != Question || j.qa_question.is_empty()) {
                    right = right
                        .push(style::title(if j.phase == Question {
                            "Câu hỏi của Agent"
                        } else {
                            "Kết quả thực thi"
                        }))
                        .push(
                            text(if matches!(j.phase, Question | Tech | CheckFailed) {
                                j.output.clone()
                            } else {
                                excerpt(&j.output, 320)
                            })
                            .size(15),
                        );
                    if !matches!(j.phase, Question | Tech | CheckFailed) && j.output.chars().count() > 320 {
                        right = right.push(shortcut(
                            "Xem kết quả đầy đủ",
                            Some(Msg::TaskTab(TaskTab::History)),
                        ));
                    }
                }
                if j.phase == Wait || (j.phase == Question && !j.pending.is_empty()) {
                    right = right.push(text(format!(
                        "Người nhận ClickUp • {}",
                        j.cfg.as_ref().unwrap().tester
                    )));
                } else if j.phase == Question {
                    let key = j.id.clone();
                    right = right
                        .push(
                            text(if j.task_tester.is_empty() {
                                "Chưa xác định được tester. Nhập ID người nhận cho task này.".into()
                            } else {
                                format!("Tester trên task • {}", j.task_tester)
                            })
                            .size(14),
                        )
                        .push(
                            text_input("ID người nhận nếu cần thay đổi", &opts.tester)
                                .on_input(move |s| Msg::Option(key.clone(), 2, s))
                                .style(style::field)
                                .padding(9),
                        );
                }
                if j.phase == Review && j.passed.is_empty() {
                    right = right.push(
                        text("Kết quả do CLI báo cáo. Chưa chạy bộ test độc lập theo vai trò.")
                            .size(14),
                    );
                }
                if matches!(j.phase, Tech | CheckFailed) || (j.phase == Question && j.pending.is_empty()) {
                    right = right
                        .push(
                            text(if j.phase == Question {
                                "Tôi tự trả lời thay tester"
                            } else if j.blocked_stage.is_some() {
                                "Thông tin bổ sung nếu cần"
                            } else {
                                "Chỉ thị của tôi"
                            })
                            .font(BOLD),
                        )
                        .push(
                            text_input("Nhập câu trả lời riêng cho Agent", &draft)
                                .style(style::field)
                                .padding(10)
                                .on_input(|s| Msg::Set(12, s)),
                        );
                    if j.phase == Question {
                        right=right.push(text("Nhập câu trả lời để tiếp tục riêng với Agent. Để trống nếu muốn gửi câu hỏi lên ClickUp.").size(14).color(sub()));
                    } else if j.blocked_stage.is_some() {
                        right = right.push(text("Sau khi xử lý điều kiện còn thiếu, bạn có thể chạy lại đúng bước này.").size(14).color(sub()));
                    }
                }
                let label = match j.phase {
                    Info => "",
                    Ready if j.already_implemented() => "",
                    Ready => "Thực thi",
                    Run if !j.session.is_empty() => "Tiếp tục lập trình",
                    AwaitChecks if j.cfg.as_ref().is_some_and(Project::prepares_qa_environment) => "Chạy Review",
                    AwaitChecks => "Chạy Review và QA",
                    AwaitEnvironment if j.cfg.as_ref().is_some_and(Project::backend) => "Deploy local và chạy QA",
                    AwaitEnvironment => "Build web và chạy QA",
                    CheckFailed => "Sửa tiếp",
                    Tech => match j.blocked_stage {
                        Some(Audit) if j.verified_reply && !j.qa_question.is_empty() => "Xem lại kịch bản và chạy QA",
                        Some(Audit) => "Thử lại Review",
                        Some(Check) => "Thử lại QA",
                        Some(Run) => "Thử lại Lập trình",
                        _ => "Gửi chỉ thị để sửa tiếp",
                    },
                    Audit => "Chạy lại Review",
                    Check => "Chạy lại QA",
                    Review => {
                        if !j.cfg.as_ref().unwrap().android() {
                            "Bàn giao tester"
                        } else {
                            "Build và gửi APK"
                        }
                    }
                    Question if !draft.trim().is_empty() => "Trả lời Agent và tiếp tục",
                    Question => "Gửi câu hỏi lên ClickUp",
                    Upload if j.upload_zip => "Thử gửi ZIP",
                    Link | Analyze | Wait | Tester | Done => "",
                    _ => "Tiếp tục bước đang dở",
                };
                if j.phase == Link && !dirty {
                    bar = bar.push(
                        task_action_button("Liên kết dự án")
                            .on_press(Msg::Edit(j.list.clone())),
                    );
                }
                if matches!(j.phase, Build | Review | Upload) {
                    if let Some(cfg) = j.cfg.as_ref().filter(|p| p.android()) {
                        right = right.push(
                            text(format!(
                                "APK • {}",
                                if j.phase == Upload {
                                    cfg.apk.clone()
                                } else {
                                    cfg.output_folder()
                                }
                            ))
                            .size(14)
                            .color(sub()),
                        );
                        if j.phase == Build && !a.busy {
                            right = right.push(
                                button("Đổi thư mục APK cho task này")
                                    .on_press(Msg::PickOutput(j.id.clone()))
                                    .style(style::ghost),
                            );
                        }
                    }
                }
                if j.phase == Upload && j.pending.is_empty() && j.uploaded.is_empty() && !a.busy {
                    right = right.push(
                        go("Build lại APK", Action::Rebuild(j.id.clone(), j.revision))
                            .style(style::ghost),
                    );
                }
                if !j.pending.is_empty() && !a.busy {
                    right = right.push(text(format!(
                    "Chưa xác định kết quả gửi {}. Kiểm tra ClickUp trước khi cho phép gửi lại.",
                    j.pending
                )));
                    right = right.push(if a.confirm == "resend" {
                        go(
                            "Xác nhận chưa gửi và đối chiếu",
                            Action::Reconcile(j.id.clone(), j.revision),
                        )
                    } else {
                        button("Tôi đã kiểm tra, chưa thấy trên ClickUp")
                            .on_press(Msg::Confirm("resend".into()))
                    });
                }
                if !a.busy && !j.inactive && matches!(j.phase, Roles | Review | Audit | Check | AwaitEnvironment) {
                    right = right.push(
                        go("Yêu cầu sửa tiếp", Action::Revise(j.id.clone(), j.revision))
                            .style(button::text),
                    )
                }
                if editable
                    && !analysis_failed
                    && !dirty
                    && live.is_none()
                    && matches!(j.phase, Analyze | Info)
                {
                    bar = bar.push(go(
                        "Phân tích và làm nếu rõ",
                        Action::ScanRun(j.id.clone(), j.revision, opts.clone()),
                    ));
                }
                if !label.is_empty() && !analysis_failed && !j.inactive && !dirty && live.is_none()
                {
                    bar = bar.push(go(
                        if !j.pending.is_empty() {
                            "Kiểm tra lại trên ClickUp"
                        } else {
                            label
                        },
                        Action::Act(j.id.clone(), j.revision, draft, 0, opts),
                    ))
                }
                if !dirty && editable && live.is_none() && j.phase != Link {
                    bar = bar.push(if analysis_failed {
                        let action = if claude_failure.is_some() {
                            Action::ScanChat(j.id.clone())
                        } else {
                            Action::Scan(j.id.clone())
                        };
                        go("Thử lại phân tích", action)
                    } else {
                        go(j.analysis_button_label(), Action::Scan(j.id.clone())).style(style::ghost)
                    });
                }
            }
            if j.can_skip_qa() && !a.busy && (j.phase != Check || !j.error.is_empty()) {
                let confirm = format!("build-unverified/{}", j.id);
                bar = bar.push(
                    if a.confirm == confirm {
                        button("Xác nhận duyệt QA và gửi APK").on_press(Msg::SkipQa(j.id.clone(), j.revision))
                    } else {
                        button("Duyệt QA thủ công").on_press(Msg::Confirm(confirm))
                    }
                    .style(style::ghost)
                    .padding([7, 12]),
                );
            }
            if overview && live.is_some() {
                right = right.push(text("Bạn có thể xem task khác trong lúc mình làm việc.").color(sub()).size(13));
                let (action, message) = if live.is_some_and(|activity| activity.phase == "Lập trình") {
                    (
                        if a.queued.as_ref() == Some(&j.id) { "Hủy chờ" } else { "Mở sau lượt này" },
                        Msg::OpenTerm(j.id.clone()),
                    )
                } else {
                    ("Xem nhật ký", Msg::TaskTab(TaskTab::History))
                };
                bar = bar.push(text("Agent đang chạy ngầm").color(steel()).size(13))
                    .push(shortcut(action, Some(message)));
            }
            if !overview && !dirty && (a.tab != TaskTab::Notes || !editable) {
                bar = bar.push(shortcut(
                    "Về tổng quan",
                    Some(Msg::TaskTab(TaskTab::Overview)),
                ));
            }
        } else {
            if !a.data.jobs.is_empty() {
                let (title, guide) = if visible.is_empty() {
                    (
                        "Không tìm thấy task",
                        "Thử đổi dự án, trạng thái hoặc từ khóa.",
                    )
                } else {
                    (
                        "Chưa chọn task",
                        "Chọn một task trong danh sách để xem chi tiết.",
                    )
                };
                right = right
                    .push(text(title).size(25).font(BOLD))
                    .push(text(guide).size(15).color(sub()));
            } else {
                if !a.data.team.is_empty() {
                    right = right.push(text("Chưa có task đang mở được giao cho bạn.").size(20));
                } else {
                    right=right.push(text("Bắt đầu với ClickUp").size(28)).push(text("Kết nối Workspace để lấy các task đang mở được giao cho bạn. Sau đó chọn List và liên kết kho Git trên máy.")).push(button("Thiết lập kết nối").on_press(Msg::Page(true)))
                }
            }
        }
    }
    let body = row![
        container(
            left.push(
                scrollable(list.padding(iced::Padding::new(0.).right(10.)))
                    .id(scrollable::Id::new("task-list"))
                    .direction(scrollable::Direction::Vertical(
                        scrollable::Scrollbar::new().width(6.).scroller_width(6.)
                    ))
                    .style(style::scroll)
                    .height(Fill)
            )
        )
        .width((a.size.width * 0.28).clamp(238., 330.))
        .height(Fill)
        .style(style::rail)
        .padding([18, 16]),
        container(Space::new(1, Fill)).style(style::divider),
        container(
            detail_head
                .push(
                    container(scrollable(right.width(Fill).padding(
                        iced::Padding::new(0.).right(8.).bottom(20.)
                    ))
                        .id(scrollable::Id::new("details"))
                        .direction(scrollable::Direction::Vertical(
                            scrollable::Scrollbar::new().width(6.).scroller_width(6.)
                        ))
                        .style(style::scroll)
                        .height(Fill))
                        .height(Fill).clip(true)
                )
                .push(container(bar.wrap()).width(Fill).align_right(Fill).padding([8, 8]))
                .spacing(10)
        )
        .width(Fill)
        .height(Fill)
        .padding([14, 20])
        .style(style::surface)
    ]
    .spacing(0)
    .height(Fill);
    layout(body.into())
}
#[cfg(all(test, not(feature = "gpu")))]
mod preview;

#[cfg(all(test, not(feature = "gpu"), target_os = "macos"))]
use iced_tiny_skia::core;
#[cfg(all(test, not(feature = "gpu"), target_os = "macos"))]
#[path = "../vendor/iced_winit/src/ime.rs"]
mod ime_test;
#[cfg(all(test, not(feature = "gpu"), target_os = "macos"))]
#[path = "../vendor/winit/src/platform_impl/macos/vietnamese.rs"]
mod vietnamese_test;

fn poll_background(a: &mut App) {
    for _ in 0..96 {
        let Ok(mut event) = a.events.try_recv() else {
            break;
        };
        if let Some(entry) = event.entry.take() {
            a.sessions.entry(event.id.clone()).or_default().push(entry);
        }
        if a.busy {
            if let Some((rev, control)) = event.qa_skip.take() {
                a.qa_skip = Some((event.id.clone(), rev, control));
            }
            a.activity = Some(event);
        }
    }
    while let Ok((data, status, busy)) = a.rx.try_recv() {
        if !busy
            && data.choices.is_empty()
            && !data.team.is_empty()
            && !status.starts_with("Lỗi")
            && a.busy
            && a.connecting
        {
            a.edit_token = false;
            a.token.clear();
            a.chosen = None;
        }
        if !busy {
            a.activity = None;
            a.qa_skip = None;
            a.connecting = false;
        }
        if a.selected.is_empty() {
            let mut initial = data.jobs.iter().collect::<Vec<_>>();
            sort_tasks(&mut initial, a.order, None);
            initial.sort_by_cached_key(|j| (group_title(j, &data).to_lowercase(), j.list.clone()));
            a.selected = initial.first().map(|j| j.id.clone()).unwrap_or_default()
        }
        for j in &data.jobs {
            if a.data.jobs.iter().any(|old| {
                old.id == j.id && matches!(old.phase, Tech | Question) && old.phase != j.phase
            }) {
                a.drafts.remove(&j.id);
            }
        }
        if a.links
            && a.selected.len() > 0
            && a.data
                .jobs
                .iter()
                .any(|x| x.id == a.selected && x.phase == Link)
            && data
                .jobs
                .iter()
                .any(|x| x.id == a.selected && x.phase != Link && x.list == a.form.id)
        {
            std::mem::swap(&mut a.query, &mut a.other_query);
            a.links = false;
            a.filter = "Tất cả".into();
        }
        if a.setup && !data.team.is_empty() {
            a.setup = false;
            a.links = true;
        }
        let changed = a
            .data
            .jobs
            .iter()
            .find(|j| j.id == a.selected)
            .map(|j| (&j.report, &j.tester_brief, j.phase))
            != data
                .jobs
                .iter()
                .find(|j| j.id == a.selected)
                .map(|j| (&j.report, &j.tester_brief, j.phase));
        if !a.scope_key.is_empty() && !data.jobs.iter().any(|j| project_key(j) == a.scope_key) {
            a.scope_key.clear();
        }
        #[cfg(target_os = "macos")]
        if a.data.team.is_empty() && !data.team.is_empty() {
            pet::prepare(true);
        }
        let new_alerts = if a.watch.is_some() {
            a.pet.tester_replies(&a.data, &data)
        } else {
            a.pet.sync(&a.data, &data)
        };
        let results = a.pet.analysis_results(&a.data, &data, busy);
        let prs = a.pet.pull_request_results(&a.data, &data);
        a.pet.announce(new_alerts + results + prs);
        for job in &data.jobs {
            if let Some(editor) = a.qa_scenarios.get_mut(&job.id) {
                if a.data.jobs.iter().find(|old| old.id == job.id).is_some_and(|old|
                    old.qa_scenario != job.qa_scenario && editor.text().trim() == old.qa_scenario.trim()
                ) {
                    *editor = text_editor::Content::with_text(&job.qa_scenario);
                }
            }
        }
        a.data = data;
        if changed {
            refresh_preview(a);
        }
        a.busy = busy;
        a.failure = status.starts_with("Lỗi •") || status.starts_with("Không mở được");
        a.status = status
    }
    if !a.busy {
        a.watching = None;
        if let Ok(term) = a.terminal_rx.try_recv() {
            if let Some(current) = a.terminal.take() {
                a.parked.push(current);
            }
            let mut term = term;
            term.slot = (0..4)
                .find(|slot| a.parked.iter().all(|t| t.slot != *slot))
                .unwrap();
            a.zoom = false;
            #[cfg(not(any(windows, target_os = "macos")))]
            term.resize(a.size.width, a.size.height);
            a.queued = None;
            if !term.id.is_empty() {
                a.selected = term.id.clone();
                refresh_preview(a);
            }
            a.terminal = Some(term);
            return;
        }
        if let Some(id) = a.queued.take() {
            if !a.failure
                && a.selected == id
                && !a.links
                && !a.setup
                && a.editing_agents.is_none()
                && !a.show_accounts
            {
                if a.terminal.is_some() {
                    update(a, Msg::TermList);
                }
                update(a, Msg::OpenTerm(id));
            }
            return;
        }
    }
    let fast_import = a.watch.as_ref().is_some_and(|watch| watch.needs_import)
        && a.last.elapsed() >= Duration::from_secs(3);
    if !a.benchmark
        && !a.busy
        && !a.data.team.is_empty()
        && (fast_import || a.last.elapsed() > Duration::from_secs(120))
    {
        update(a, Msg::Go(Action::Sync(vec![])));
    }
}
