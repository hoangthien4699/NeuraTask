use super::*;
use iced::{widget::column, window, Task};

const BUBBLE_DURATION: Duration = Duration::from_secs(6);
#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    New,
    AssignedAgain,
    Status(String),
    Details,
    Reply,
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
            Change::New => "Task mới được giao".into(),
            Change::AssignedAgain => "Có lại trong danh sách".into(),
            Change::Status(status) => format!("Đã chuyển sang {status}"),
            Change::Details => "Đã thay đổi thông tin task".into(),
            Change::Reply => "Tester đã phản hồi".into(),
            Change::Unlisted => "Không còn trong danh sách task mở được giao".into(),
            Change::Updated => "Đã cập nhật trên ClickUp".into(),
        }
    }
}

#[derive(Default)]
pub struct Pet {
    pub activity: Option<std::time::Instant>,
    pub main: Option<window::Id>,
    pub floating: Option<window::Id>,
    pub alerts: Vec<Alert>,
    pub expanded: bool,
    last_key: u64,
    bubble: Option<(u64, Instant)>,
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
        self.bubble = None;
    }

    pub fn show_bubble(&mut self, at: Instant) {
        self.bubble = self
            .alerts
            .first()
            .map(|alert| (alert.key, at + BUBBLE_DURATION));
    }

    fn visible_bubble(&self) -> Option<&Alert> {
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

    pub fn announce(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        if self.floating.is_some() {
            self.show_bubble(Instant::now());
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
pub fn start() -> (App, Task<Msg>) {
    let (mut a, init_task) = init();
    let open_pet = std::env::args().any(|arg| arg == "--pet");
    let (id, opened) = window::open(window::Settings {
        size: iced::Size::new(1160., 790.),
        min_size: Some(iced::Size::new(840., 600.)),
        ..Default::default()
    });
    a.pet.main = Some(id);
    let opened = opened.map(move |_| if open_pet { Msg::Shrink } else { Msg::Tick });
    (a, Task::batch([opened, init_task]))
}
pub fn draw(a: &App, id: window::Id) -> Element<'_, Msg> {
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
        CYAN
    } else {
        STEEL
    };
    button(
        column![
            text(heading)
                .size(if compact { 12 } else { 14 })
                .color(color)
                .font(BOLD),
            text(title)
                .size(if compact { 13 } else { 15 })
                .color(FG)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        ]
        .spacing(4),
    )
    .padding([8, 10])
    .width(Fill)
    .style(if compact { button::text } else { style::ghost })
    .on_press(Msg::PetRead(alert.id.clone(), Some(alert.key)))
    .into()
}
pub fn compact(a: &App) -> Element<'_, Msg> {
    let pet = mouse_area(bot::avatar(
        a.t,
        a.motion,
        a.busy,
        if a.failure { ROSE } else { CYAN },
        94.,
    ))
    .on_release(Msg::Restore)
    .interaction(iced::mouse::Interaction::Pointer);
    let mut body = column![].align_x(iced::Center).width(Fill);
    if let Some(alert) = a.pet.visible_bubble() {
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
    let handle = mouse_area(
        container(
            text(if a.failure { "!" } else { "•••" })
                .size(15)
                .font(BOLD)
                .color(if a.failure { ROSE } else { CYAN }),
        )
        .style(style::panel)
        .padding([6, 9]),
    );
    #[cfg(not(target_os = "macos"))]
    let handle = handle.on_press(Msg::DragPet);
    let handle = handle.interaction(iced::mouse::Interaction::Grab);
    let badge = button(text(a.pet.alerts.len()).size(15).font(BOLD).color(CYAN))
        .style(style::ghost)
        .padding([6, 9])
        .on_press(Msg::PetInbox);
    let controls: Element<'_, Msg> = if a.pet.alerts.is_empty() {
        handle.into()
    } else if cfg!(target_os = "macos") {
        badge.into()
    } else {
        column![badge, handle]
            .spacing(4)
            .align_x(iced::Center)
            .into()
    };
    body = body.push(row![pet, controls].spacing(4).align_y(iced::Center));
    container(body).width(Fill).align_bottom(Fill).into()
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
    #[cfg(not(target_os = "macos"))]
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
