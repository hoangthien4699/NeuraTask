// SwiftTerm owns keyboard, selection, rendering and scrollback. Only PTY bytes
// and window dimensions cross the bridge, on the main winit thread.
use super::*;
#[cfg(windows)]
#[path = "windows_terminal.rs"]
mod platform;
#[cfg(target_os = "macos")]
mod platform {
use super::*;
use std::ffi::c_void;
extern "C" {
    fn ths_mount(view: *mut c_void, slot: usize, title: *const std::ffi::c_char) -> bool;
    fn ths_unmount(slot: usize);
    fn ths_layout(zoom: isize, focus: usize);
    fn ths_reserve_drawer(width: f64);
    fn ths_take_zoom() -> isize;
    fn ths_dark_mode() -> bool;
    fn ths_install_glass(view: *mut c_void, dark: bool) -> bool;
    fn ths_window_appearance(view: *mut c_void, dark: bool);
    fn ths_reduce_motion() -> bool;
    fn ths_feed(slot: usize, bytes: *const u8, length: usize);
    fn ths_drain(slot: usize, bytes: *mut u8, capacity: usize, grid: *mut u16) -> usize;
    #[cfg(debug_assertions)]
    fn ths_smoke() -> bool;
}
pub fn mount(slot: usize, title: String) -> iced::Task<Msg> {
    iced::window::get_oldest().then(move |window| {
        let Some(id) = window else {
            return iced::Task::done(Msg::Mounted(false));
        };
        let title = title.clone();
        iced::window::run_with_handle(id, move |handle| {
            use iced::window::raw_window_handle::RawWindowHandle;
            let RawWindowHandle::AppKit(mac) = handle.as_raw() else {
                return Msg::Mounted(false);
            };
            // AppKit retains the subview. The raw parent is borrowed only in this closure.
            Msg::Mounted(unsafe {
                ths_mount(
                    mac.ns_view.as_ptr(),
                    slot,
                    std::ffi::CString::new(title.replace(char::from(0), " "))
                        .unwrap()
                        .as_ptr(),
                )
            })
        })
    })
}
pub fn install_glass(id: iced::window::Id, open_pet: bool, dark: bool) -> iced::Task<Msg> {
    iced::window::run_with_handle(id, move |handle| {
        use iced::window::raw_window_handle::RawWindowHandle;
        let installed = match handle.as_raw() {
            RawWindowHandle::AppKit(mac) => unsafe { ths_install_glass(mac.ns_view.as_ptr(), dark) },
            _ => false,
        };
        Msg::GlassBackdrop(installed, open_pet)
    })
}
pub fn set_window_appearance(id: iced::window::Id, dark: bool) -> iced::Task<Msg> {
    iced::window::run_with_handle(id, move |handle| {
        use iced::window::raw_window_handle::RawWindowHandle;
        if let RawWindowHandle::AppKit(mac) = handle.as_raw() {
            unsafe { ths_window_appearance(mac.ns_view.as_ptr(), dark) }
        }
        Msg::Stay
    })
}
pub fn take_zoom_request() -> Option<Option<usize>> {
    match unsafe { ths_take_zoom() } {
        -2 => None,
        -1 => Some(None),
        slot => Some(Some(slot as usize)),
    }
}
pub fn reserve_drawer(width: f64) {
    unsafe { ths_reserve_drawer(width) }
}
pub fn system_dark() -> bool {
    unsafe { ths_dark_mode() }
}
pub fn reduce_motion() -> bool {
    unsafe { ths_reduce_motion() }
}
pub fn unmount(slot: usize) {
    unsafe { ths_unmount(slot) }
}
pub fn feed(slot: usize, data: &[u8]) {
    unsafe { ths_feed(slot, data.as_ptr(), data.len()) }
}
pub fn read(slot: usize) -> (Vec<u8>, [u16; 2]) {
    let mut grid = [0; 2];
    let mut bytes = Vec::<u8>::with_capacity(16384);
    unsafe {
        let n = ths_drain(
            slot,
            bytes.as_mut_ptr(),
            bytes.capacity(),
            grid.as_mut_ptr(),
        );
        assert!(n <= bytes.capacity());
        bytes.set_len(n);
    }
    (bytes, grid)
}
#[cfg(debug_assertions)]
pub fn smoke() -> bool {
    unsafe { ths_smoke() }
}

pub fn layout(zoom: isize, focus: usize) {
    unsafe { ths_layout(zoom, focus) }
}
}
pub use platform::*;
pub fn view(a: &App, t: &terminal::Terminal) -> Element<'static, Msg> {
    #[cfg(windows)]
    let isolated = standalone();
    #[cfg(not(windows))]
    let isolated = false;
    let control = |label: &'static str, selected| {
        button(text(label).size(14).font(style::MEDIUM))
            .padding([7, 10])
            .style(style::header_button(selected))
    };
    let mut top = row![text("Terminal")
        .size(16)
        .font(BOLD)
        .color(style::CHROME_TEXT)]
    .spacing(8)
    .align_y(iced::Center);
    if t.confirm {
        top = top
            .push(
                text(format!(
                    "Dừng phiên {} · {}?",
                    t.slot + 1,
                    excerpt(&t.title, 32)
                ))
                .color(style::CHROME_TEXT)
                .width(Fill),
            )
            .push(control("Ở lại", false).on_press(Msg::Stay))
            .push(
                button(text("Dừng phiên").size(14).font(BOLD))
                    .padding([7, 12])
                    .style(style::main_button)
                    .on_press(Msg::EndTerm(true)),
            );
    } else {
        if !isolated {
            top = top.push(control("Công việc", false).on_press(Msg::TermList));
        }
        top = top.push(control("Lưới", !a.zoom).on_press(Msg::Grid(None)));
        for slot in 0..4 {
            if let Some(term) = a.parked.iter().chain(Some(t)).find(|v| v.slot == slot) {
                top = top.push(
                    tooltip(
                        button(
                            text(format!(
                                "{}{}",
                                slot + 1,
                                if term.ended { " · xong" } else { "" }
                            ))
                            .font(BOLD)
                            .size(14),
                        )
                        .padding([7, 10])
                        .style(style::header_button(a.zoom && slot == t.slot))
                        .on_press(Msg::Grid(Some(slot))),
                        text(term.title.clone()),
                        tooltip::Position::Bottom,
                    )
                    .style(style::panel)
                    .padding(7),
                );
            }
        }
        top = top.push(horizontal_space());
        if !isolated && a.parked.len() < 3 {
            top = top
                .push(control("+ Task", false).on_press(Msg::TermList))
                .push(control("+ CLI", false).on_press_maybe((!a.busy).then_some(Msg::Standalone)));
        }
        #[cfg(windows)]
        if a.parked.len() < 3 {
            top = top.push(control("+ PS", false).on_press_maybe((!a.busy).then_some(Msg::PowerShell)));
        }
        if a.zoom || a.parked.is_empty() {
            top = top.push(
                control(
                    if t.ended {
                        "Đóng ô"
                    } else {
                        "Dừng phiên"
                    },
                    false,
                )
                .on_press(Msg::EndTerm(t.ended)),
            );
        } else {
            top = top.push(
                text("Chọn số để phóng to")
                    .size(13)
                    .color(style::CHROME_TEXT),
            );
        }
    }
    container(top)
        .width(Fill)
        .height(58)
        .padding([0, 14])
        .center_y(58)
        .style(style::terminal_chrome)
        .into()
}
