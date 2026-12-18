use super::*;
use iced::{widget::column, window, Task};

const BUBBLE_DURATION: Duration = Duration::from_secs(6);
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    New,
    AssignedAgain,
    Analyzed { revision: u64, question: Option<String>, already_implemented: bool },
    Status(String),
    Details,
    Reply,
    PullRequest,
    PullRequestFailed,
    Unlisted,
    Updated,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Alert {
    pub key: u64,
    pub id: String,
    pub change: Change,
    pub title: String,
    pub project: String,
}

impl Alert {
    pub fn new(id: String, change: Change, title: String, project: String) -> Self {
        Self {
            key: 0,
            id,
            change,
            title,
            project,
        }
    }

    pub fn message(&self) -> String {
        match &self.change {
            Change::Analyzed { already_implemented: true, .. } => "Đã đúng theo yêu cầu · Không cần sửa mã".into(),
            Change::Analyzed { question: None, .. } => "Đã phân tích xong · Sẵn sàng thực thi".into(),
            Change::Analyzed { question: Some(q), .. } => format!("Đã phân tích xong · Cần bổ sung · {q}"),
            Change::New => "Task mới được giao".into(),
            Change::AssignedAgain => "Có lại trong danh sách".into(),
            Change::Status(status) => format!("Đã chuyển sang {status}"),
            Change::Details => "Đã thay đổi thông tin task".into(),
            Change::Reply => "Tester đã phản hồi".into(),
            Change::PullRequest => "PR sẵn sàng để review".into(),
            Change::PullRequestFailed => "Chưa tạo được PR".into(),
            Change::Unlisted => "Không còn trong danh sách task mở được giao".into(),
            Change::Updated => "Đã cập nhật trên ClickUp".into(),
        }
    }
}

#[derive(Default)]
pub struct Pet {
    #[cfg(windows)]
    pub drag: Option<drag::Drag>,
    pub activity: Option<std::time::Instant>,
    pub main: Option<window::Id>,
    pub floating: Option<window::Id>,
    pub alerts: Vec<Alert>,
    pub expanded: bool,
    last_key: u64,
    bubble: Option<(u64, Instant)>,
    results: std::collections::VecDeque<u64>,
}
impl Pet {
    pub fn add_alerts(&mut self, mut alerts: Vec<Alert>) -> usize {
        let count = alerts.len();
        if count > 0 {
            let received_at = now();
            for alert in alerts.iter_mut().rev() {
                self.last_key = self.last_key.max(received_at).saturating_add(1);
                alert.key = self.last_key;
            }
            self.activity = Some(Instant::now());
            self.alerts.splice(..0, alerts);
        }
        count
    }

    pub fn clear_alerts(&mut self) {
        self.alerts.clear();
        self.results.clear();
        self.bubble = None;
    }

    pub fn show_bubble(&mut self, at: Instant) {
        self.bubble = self
            .alerts
            .first()
            .map(|alert| (alert.key, at + BUBBLE_DURATION));
    }

    pub fn visible_bubble(&self) -> Option<&Alert> {
        let (key, _) = self.bubble?;
        self.alerts.iter().find(|alert| alert.key == key)
    }

    pub fn dismiss_bubble(&mut self, key: u64) {
        if self.bubble.is_some_and(|(visible, _)| visible == key) {
            self.bubble = None;
        }
    }

    pub fn expire_bubble(&mut self, at: Instant) {
        if self.bubble.is_some_and(|(_, deadline)| at >= deadline) {
            self.bubble = None;
        }
        while self.bubble.is_none() {
            let Some(key) = self.results.pop_front() else { break };
            if self.alerts.iter().any(|a| a.key == key) {
                self.bubble = Some((key, at + Duration::from_secs(12)));
            }
        }
    }

    pub fn read_alert(&mut self, id: &str, key: u64) {
        self.alerts
            .retain(|alert| alert.key != key || alert.id != id);
        self.dismiss_bubble(key);
    }

    pub fn sync(&mut self, old: &Data, new: &Data) -> usize {
        if old.team != new.team || old.me != new.me {
            self.clear_alerts();
            return 0;
        }
        if old.synced == 0 || new.synced < old.synced {
            return 0;
        }
        let synced = new.synced > old.synced;
        let prior: HashMap<_, _> = old.jobs.iter().map(|job| (&job.id, job)).collect();
        let mut changes = Vec::new();
        for job in &new.jobs {
            let change = match prior.get(&job.id) {
                None if synced && job.listed_on_clickup() => Change::New,
                Some(previous)
                    if !previous.remote.eq_ignore_ascii_case(&job.remote)
                        && !job.remote.trim().is_empty() =>
                {
                    Change::Status(job.remote.clone())
                }
                Some(previous)
                    if synced && previous.listed_on_clickup() && !job.listed_on_clickup() =>
                {
                    Change::Unlisted
                }
                Some(previous)
                    if synced && !previous.listed_on_clickup() && job.listed_on_clickup() =>
                {
                    Change::AssignedAgain
                }
                Some(previous) if synced && !job.inactive => {
                    if previous.inquiry.reply != job.inquiry.reply && !job.inquiry.reply.is_empty()
                    {
                        Change::Reply
                    } else if previous.title != job.title
                        || previous.desc != job.desc
                        || previous.deadline != job.deadline
                        || previous.keys != job.keys
                    {
                        Change::Details
                    } else if !previous.updated.is_empty()
                        && !job.updated.is_empty()
                        && previous.updated != job.updated
                    {
                        Change::Updated
                    } else {
                        continue;
                    }
                }
                _ => continue,
            };
            let updated = job.updated.parse::<u64>().unwrap_or(0);
            changes.push((
                updated,
                Alert::new(
                    job.id.clone(),
                    change,
                    job.title.clone(),
                    group_title(job, new),
                ),
            ));
        }
        changes.sort_by(|(left, a), (right, b)| right.cmp(left).then_with(|| a.id.cmp(&b.id)));
        self.add_alerts(changes.into_iter().map(|(_, alert)| alert).collect())
    }

    // Compare completed worker snapshots, not the lightweight ClickUp watcher.
    pub fn analysis_results(&mut self, old: &Data, new: &Data, busy: bool) -> usize {
        if old.team != new.team || old.me != new.me {
            self.clear_alerts();
        }
        let previous: HashMap<_, _> = old.jobs.iter().map(|j| (&j.id, j.analysis_revision)).collect();
        let current: HashMap<_, _> = new.jobs.iter().map(|j| (&j.id, j)).collect();
        self.alerts.retain(|alert| match &alert.change {
            Change::Analyzed { revision, question, already_implemented } => current.get(&alert.id).is_some_and(|j| {
                j.revision == *revision && j.start == 0 && j.listed_on_clickup()
                    && !j.inactive && j.error.is_empty()
                    && j.already_implemented() == *already_implemented
                    && j.phase == if question.is_some() { Info } else { Ready }
            }),
            _ => true,
        });
        if self.visible_bubble().is_none() {
            self.bubble = None;
        }
        if busy {
            return 0;
        }
        let mut results = Vec::new();
        for j in &new.jobs {
            if j.analysis_revision != Some(j.revision)
                || previous.get(&j.id) == Some(&j.analysis_revision)
                || j.start != 0 || j.inactive || !j.listed_on_clickup()
                || !j.error.is_empty() || !matches!(j.phase, Ready | Info)
                || !new.projects.iter().any(|p| p.id == j.list)
            {
                continue;
            }
            let question = (j.phase == Info).then(|| {
                crate::report::brief(j).lines()
                    .find(|line| line.contains('?'))
                    .map(|line| line.trim().trim_start_matches("1. ").to_owned())
                    .unwrap_or_else(|| "Mở báo cáo để xem thông tin cần bổ sung.".into())
            });
            results.push(Alert::new(
                j.id.clone(),
                Change::Analyzed { revision: j.revision, question, already_implemented: j.already_implemented() },
                j.title.clone(),
                group_title(j, new),
            ));
        }
        let count = self.add_alerts(results);
        self.results.extend(self.alerts.iter().take(count).map(|a| a.key));
        count
    }

    pub fn pull_request_results(&mut self, old: &Data, new: &Data) -> usize {
        use crate::pull_requests::Publication;
        if old.team != new.team || old.me != new.me {
            return 0;
        }
        let alerts = new.jobs.iter().filter_map(|job| {
            let previous = old.jobs.iter().find(|before| before.id == job.id)?;
            if previous.publication == job.publication {
                return None;
            }
            let change = match job.publication {
                Publication::Ready(_) => Change::PullRequest,
                Publication::Failed(_) => Change::PullRequestFailed,
                _ => return None,
            };
            Some(Alert::new(job.id.clone(), change, job.title.clone(), group_title(job, new)))
        }).collect();
        self.add_alerts(alerts)
    }

    pub fn announce(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        let analysis = matches!(self.alerts.first().map(|a| &a.change), Some(Change::Analyzed { .. }));
        if analysis {
            if !matches!(self.visible_bubble().map(|a| &a.change), Some(Change::Analyzed { .. })) {
                self.bubble = None;
            }
            self.expire_bubble(Instant::now());
        }
        if self.floating.is_some() {
            if !analysis && !matches!(self.visible_bubble().map(|a| &a.change), Some(Change::Analyzed { .. })) {
                self.show_bubble(Instant::now());
            }
            #[cfg(target_os = "macos")]
            if !cfg!(test) {
                unsafe { ths_notice_chime() };
            }
            return;
        }
        #[cfg(target_os = "macos")]
        if !cfg!(test) {
            if count > 3 {
                if let Some(alert) = self.alerts.first() {
                    post(
                        &format!("{count} thông báo mới"),
                        &format!("{} · {}", excerpt(&alert.title, 78), alert.message()),
                        "*",
                    );
                }
            } else {
                for alert in self.alerts.iter().take(count).rev() {
                    post(
                        &excerpt(&alert.title, 105),
                        &format!("{} · {}", alert.message(), excerpt(&alert.project, 45)),
                        &format!("{}#{}", alert.id, alert.key),
                    );
                }
            }
        }
    }

    pub fn tester_replies(&mut self, previous: &Data, current: &Data) -> usize {
        if previous.team != current.team || previous.me != current.me || previous.synced == 0 {
            return 0;
        }
        let mut replies = Vec::new();
        for job in current
            .jobs
            .iter()
            .filter(|job| !job.inquiry.reply.is_empty())
        {
            if previous
                .jobs
                .iter()
                .any(|old| old.id == job.id && old.inquiry.reply != job.inquiry.reply)
            {
                replies.push(Alert::new(
                    job.id.clone(),
                    Change::Reply,
                    job.title.clone(),
                    group_title(job, current),
                ));
            }
        }
        self.add_alerts(replies)
    }
}
#[cfg(windows)]
fn app_icon() -> window::Icon {
    let mut reader = png::Decoder::new(&include_bytes!("../assets/NeuraTask.png")[..])
        .read_info().expect("NeuraTask icon");
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).expect("NeuraTask PNG");
    window::icon::from_rgba(pixels, info.width, info.height).expect("RGBA icon")
}

pub fn start() -> (App, Task<Msg>) {
    let (mut a, init_task) = init();
    let open_pet = std::env::args().any(|arg| arg == "--pet");
    let (id, opened) = window::open(window::Settings {
        #[cfg(windows)]
        icon: Some(app_icon()),
        transparent: cfg!(target_os = "macos"),
        size: iced::Size::new(1160., 790.),
        min_size: Some(iced::Size::new(840., 600.)),
        ..Default::default()
    });
    a.pet.main = Some(id);
    #[cfg(target_os = "macos")]
    let opened = {
        let dark = a.dark;
        opened.then(move |_| native_terminal::install_glass(id, open_pet, dark))
    };
    #[cfg(not(target_os = "macos"))]
    let opened = opened.map(move |_| Msg::GlassBackdrop(false, open_pet));
    (a, Task::batch([opened, init_task]))
}
pub fn draw(a: &App, id: window::Id) -> Element<'_, Msg> {
    style::use_dark_mode(a.dark);
    if a.pet.floating == Some(id) {
        return compact(a);
    }
    if a.pet.floating.is_some() {
        return container(Space::new(Fill, Fill)).into();
    }
    view(a)
}
pub fn restore(a: &mut App) -> Task<Msg> {
    let Some(id) = a.pet.floating.take() else {
        return Task::none();
    };
    a.pet.bubble = None;
    #[cfg(windows)]
    { a.pet.drag = None; }
    #[cfg(target_os = "macos")]
    unsafe {
        ths_pet_drag(std::ptr::null_mut())
    };
    let main = a.pet.main.unwrap();
    a.focused = true;
    Task::batch([
        window::change_mode(main, window::Mode::Windowed),
        window::gain_focus(main),
        window::close(id),
    ])
}
pub fn shrink(a: &mut App) -> Task<Msg> {
    if a.pet.floating.is_some() || a.pet.main.is_none() || a.terminal.is_some() {
        return Task::none();
    }
    let (id, task) = window::open(window::Settings {
        #[cfg(windows)]
        icon: Some(app_icon()),
        size: iced::Size::new(248., 192.),
        transparent: true,
        decorations: false,
        resizable: false,
        position: window::Position::SpecificWith(|s, m| {
            iced::Point::new(
                (m.width - s.width - 24.).max(0.),
                (m.height - s.height - 92.).max(0.),
            )
        }),
        level: window::Level::AlwaysOnTop,
        ..Default::default()
    });
    a.pet.activity = Some(std::time::Instant::now());
    a.pet.floating = Some(id);
    a.pet.bubble = None;
    a.pet.expanded = false;
    task.map(Msg::PetOpened)
}
pub fn notice(alert: &Alert, compact: bool) -> Element<'_, Msg> {
    let message = alert.message();
    let heading = if compact {
        excerpt(&message, 33)
    } else {
        format!("{message} · {}", alert.project)
    };
    let title = if compact {
        excerpt(&alert.title, 43)
    } else {
        alert.title.clone()
    };
    let color = if alert.change == Change::New {
        cyan()
    } else {
        steel()
    };
    let task = button(
        column![
            text(heading)
                .size(if compact { 12 } else { 14 })
                .color(color)
                .font(BOLD),
            text(title)
                .size(if compact { 13 } else { 15 })
                .color(fg())
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        ]
        .spacing(4),
    )
    .padding([8, 10])
    .width(Fill)
    .style(if compact { button::text } else { style::ghost })
    .on_press(Msg::PetRead(alert.id.clone(), Some(alert.key)));
    if alert.change == Change::PullRequest {
        row![
            task,
            button(text("Mở PR ↗").size(12).font(BOLD))
                .padding([4, 8]).style(style::main_button)
                .on_press(Msg::OpenPullRequest(alert.id.clone()))
        ].spacing(4).width(Fill).align_y(iced::Center).into()
    } else {
        task.into()
    }
}
pub fn quick_action(a: &App, alert: &Alert) -> Option<Action> {
    let Change::Analyzed { revision, question: None, already_implemented: false } = &alert.change else { return None };
    if a.busy || a.benchmark || a.terminal.is_some() || a.editing_agents.is_some()
        || a.parked.iter().any(|t| !t.ended && t.id == alert.id)
    {
        return None;
    }
    let j = a.data.jobs.iter().find(|j| j.id == alert.id)?;
    if j.phase != Ready || j.already_implemented() || j.revision != *revision || j.analysis_revision != Some(*revision)
        || j.start != 0 || j.inactive || !j.listed_on_clickup() || !j.pending.is_empty()
        || !j.error.is_empty() || !a.data.projects.iter().any(|p| p.id == j.list)
        || a.notes.get(&j.id).is_some_and(|note| note.text().trim() != j.note.trim())
    {
        return None;
    }
    Some(Action::Act(j.id.clone(), *revision, String::new(), 0,
        a.options.get(&j.id).cloned().unwrap_or_default()))
}

pub fn result_card(a: &App, alert: &Alert, small: bool, dismiss: bool) -> Element<'static, Msg> {
    let Change::Analyzed { question, already_implemented, .. } = &alert.change else { unreachable!() };
    let ready = question.is_none() && !already_implemented;
    let accent = if question.is_none() { style::accent(Done) } else { style::amber() };
    let open = Msg::PetRead(alert.id.clone(), Some(alert.key));
    let mut header = row![
        text(if small { format!("Đã phân tích · {}", excerpt(&alert.id, 12)) } else { format!("Đã phân tích xong · {}", excerpt(&alert.id, 16)) })
            .size(if small { 12 } else { 14 }).color(accent).font(BOLD).width(Fill)
    ].align_y(iced::Center);
    if dismiss {
        header = header.push(button(text("×").size(16)).padding([0, 6])
            .style(style::ghost).on_press(Msg::DismissPetNotice(alert.key)));
    } else {
        header = header.push(text(excerpt(&alert.project, 45)).size(13).color(sub()));
    }
    let name = if small { excerpt(&alert.title, 22) } else { alert.title.clone() };
    let mut card = column![
        header,
        button(text(name).font(BOLD).size(if small { 13 } else { 16 }).color(fg())
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph))
            .width(Fill).padding(0).style(button::text).on_press(open.clone()),
    ].spacing(if small { 2 } else { 7 });
    if let Some(q) = question {
        let detail = if small { format!("Cần bổ sung · {}", excerpt(q, 42)) }
            else { format!("Chưa thể thực thi · Cần bổ sung thông tin\n{q}") };
        card = card.push(button(text(detail).size(if small { 12 } else { 14 }).color(accent)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph))
            .width(Fill).padding(0).style(button::text).on_press(open.clone()));
    }
    if *already_implemented {
        card = card.push(text("Đã đúng theo yêu cầu. Không cần sửa mã.").size(if small { 12 } else { 14 }).color(accent));
    }
    let mut actions = row![].spacing(8).align_y(iced::Center);
    if !small || question.is_some() {
        actions = actions.push(button(text(if question.is_none() { "Xem task" } else { "Mở task để bổ sung" })
            .size(if small { 11 } else { 14 }))
            .style(style::ghost).padding(if small { [3, 7] } else { [6, 10] }).on_press(open));
    }
    if ready {
        actions = actions.push(horizontal_space()).push(
            button(text("Thực thi nhanh").size(if small { 13 } else { 14 }).font(BOLD))
                .style(style::main_button).padding([5, 10])
                .on_press_maybe(quick_action(a, alert).map(|_| Msg::QuickRun(alert.key))));
        if small {
            actions = row![text("Sẵn sàng").size(12).color(accent), actions].align_y(iced::Center);
        } else {
            card = card.push(text("Sẵn sàng thực thi").size(14).color(accent));
        }
    }
    if !small || ready || question.is_some() {
        card = card.push(actions);
    }
    container(card).padding(if small { 7 } else { 14 }).width(Fill).style(style::panel).into()
}

pub fn compact(a: &App) -> Element<'_, Msg> {
    let asking = a.pet.visible_bubble().is_some_and(|alert|
        matches!(alert.change, Change::Analyzed { question: Some(_), .. }));
    let pet = mouse_area(bot::floating(
        a.t,
        a.motion,
        a.busy,
        if a.failure { rose() } else { cyan() },
        if asking { 77. } else { 94. },
    ));
    #[cfg(windows)]
    let pet = pet.on_press(Msg::PetPress(true)).interaction(iced::mouse::Interaction::Grab);
    #[cfg(not(windows))]
    let pet = pet.on_release(Msg::Restore).interaction(iced::mouse::Interaction::Pointer);
    let mut body = column![].align_x(iced::Center).width(Fill);
    if let Some(alert) = a.pet.visible_bubble() {
        if matches!(alert.change, Change::Analyzed { .. }) {
            body = body.push(result_card(a, alert, true, true));
        } else {
            body = body.push(
                container(
                    row![
                        notice(alert, true),
                        button(text("×").size(19).center().width(Fill))
                            .width(28)
                            .padding(0)
                            .style(style::ghost)
                            .on_press(Msg::DismissPetNotice(alert.key))
                    ]
                    .padding(iced::Padding::new(0.).right(8.))
                    .align_y(iced::Center),
                )
                .width(Fill)
                .style(style::panel),
            );
        }
    }
    let handle = mouse_area(
        container(
            text(if a.failure { "!" } else { "•••" })
                .size(15)
                .font(BOLD)
                .color(if a.failure { rose() } else { cyan() }),
        )
        .style(style::panel)
        .padding([6, 9]),
    );
    #[cfg(windows)]
    let handle = handle.on_press(Msg::PetPress(false));
    #[cfg(not(any(windows, target_os = "macos")))]
    let handle = handle.on_press(Msg::DragPet);
    let handle = handle.interaction(iced::mouse::Interaction::Grab);
    let badge = button(text(a.pet.alerts.len()).size(15).font(BOLD).color(cyan()))
        .style(style::ghost)
        .padding([6, 9])
        .on_press(Msg::PetInbox);
    let controls: Element<'_, Msg> = if a.pet.alerts.is_empty() {
        handle.into()
    } else if cfg!(any(windows, target_os = "macos")) {
        badge.into()
    } else {
        column![badge, handle]
            .spacing(4)
            .align_x(iced::Center)
            .into()
    };
    body = body.push(row![pet, controls].spacing(4).align_y(iced::Center));
    let panel = container(body).width(Fill).align_bottom(Fill);
    #[cfg(windows)]
    let panel = panel.style(style::drawer);
    panel.into()
}

#[cfg(target_os = "macos")]
extern "C" {
    fn ths_pet_drag(view: *mut std::ffi::c_void);
}
pub fn opened(a: &App, id: window::Id) -> Task<Msg> {
    let hide = window::change_mode(a.pet.main.unwrap(), window::Mode::Hidden);
    #[cfg(target_os = "macos")]
    return Task::batch([
        hide,
        window::run_with_handle(id, |handle| {
            if let window::raw_window_handle::RawWindowHandle::AppKit(mac) = handle.as_raw() {
                unsafe { ths_pet_drag(mac.ns_view.as_ptr()) }
            }
            Msg::Stay
        }),
    ]);
    #[cfg(windows)]
    return Task::batch([hide, drag::restore_position(id)]);
    #[cfg(not(any(windows, target_os = "macos")))]
    hide
}

#[cfg(target_os = "macos")]
extern "C" {
    fn ths_notice_prepare(ask: bool);
    fn ths_notice_post(
        title: *const std::ffi::c_char,
        message: *const std::ffi::c_char,
        task: *const std::ffi::c_char,
    );
    fn ths_notice_take(output: *mut u8, capacity: usize) -> usize;
    fn ths_notice_chime();
}

#[cfg(target_os = "macos")]
fn post(title: &str, message: &str, task: &str) {
    use std::ffi::CString;
    let [title, message, task] =
        [title, message, task].map(|text| CString::new(text.replace('\0', " ")).unwrap());
    unsafe { ths_notice_post(title.as_ptr(), message.as_ptr(), task.as_ptr()) };
}

#[cfg(target_os = "macos")]
pub fn prepare(ask: bool) {
    if !cfg!(test) {
        unsafe { ths_notice_prepare(ask) };
    }
}

#[cfg(target_os = "macos")]
pub fn take_selection() -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let mut bytes = [0; 512];
    let count = unsafe { ths_notice_take(bytes.as_mut_ptr(), bytes.len()) };
    if count == 0 {
        return None;
    }
    String::from_utf8(bytes.get(..count)?.to_vec()).ok()
}

#[cfg(windows)]
#[path = "windows_pet.rs"]
pub mod drag;
