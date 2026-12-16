use super::*;
use iced::window::raw_window_handle::RawWindowHandle;
use windows_sys::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::{
        GetCursorPos, GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    },
};

fn cursor() -> Option<[i32; 2]> {
    let mut p = POINT::default();
    (unsafe { GetCursorPos(&mut p) } != 0).then_some([p.x, p.y])
}

pub struct Drag {
    last: [i32; 2],
    moved: bool,
    body: bool,
}

impl Drag {
    pub fn start(body: bool) -> Option<Self> {
        Some(Self { last: cursor()?, moved: false, body })
    }

    fn step(&mut self, point: [i32; 2]) -> Option<[i32; 2]> {
        let delta = [point[0] - self.last[0], point[1] - self.last[1]];
        if !self.moved && (delta[0] as f32).hypot(delta[1] as f32) < 4. {
            return None;
        }
        self.moved = true;
        self.last = point;
        Some(delta)
    }
}

pub fn pointer(a: &mut App, release: bool) -> Task<Msg> {
    let (Some(id), Some(drag)) = (a.pet.floating, a.pet.drag.as_mut()) else {
        return Task::none();
    };
    let point = cursor().unwrap_or(drag.last);
    let delta = drag.step(point);
    let restore = drag.body && !drag.moved;
    if release {
        a.pet.drag = None;
        if restore {
            return super::restore(a);
        }
    }
    match delta {
        Some(d) => place(id, point, Some(d), release),
        None => Task::none(),
    }
}

fn clamp([x, y]: [i32; 2], work: RECT, size: [i32; 2]) -> [i32; 2] {
    [
        x.clamp(work.left, (work.right - size[0]).max(work.left)),
        y.clamp(work.top, (work.bottom - size[1]).max(work.top)),
    ]
}

fn path() -> std::path::PathBuf {
    home().join("pet-position.json")
}

pub fn restore_position(id: window::Id) -> Task<Msg> {
    match std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()) {
        Some(point) => place(id, point, None, false),
        None => Task::none(),
    }
}

// Use physical screen coordinates throughout, including monitors left of the primary.
fn place(id: window::Id, [x, y]: [i32; 2], delta: Option<[i32; 2]>, save: bool) -> Task<Msg> {
    window::run_with_handle(id, move |handle| {
        let RawWindowHandle::Win32(win) = handle.as_raw() else { return Msg::Stay };
        let hwnd = win.hwnd.get() as _;
        let mut rect = RECT::default();
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // The HWND is borrowed only within iced's UI thread callback.
        unsafe {
            let screen = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
            if GetWindowRect(hwnd, &mut rect) == 0 || GetMonitorInfoW(screen, &mut monitor) == 0 {
                return Msg::Stay;
            }
            let target = delta.map_or([x, y], |[dx, dy]| [rect.left + dx, rect.top + dy]);
            let size = [rect.right - rect.left, rect.bottom - rect.top];
            let pos = clamp(target, monitor.rcWork, size);
            if SetWindowPos(hwnd, std::ptr::null_mut(), pos[0], pos[1], 0, 0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) != 0 && save {
                let _ = std::fs::write(path(), format!("[{},{}]", pos[0], pos[1]));
            }
        }
        Msg::Stay
    })
}

#[test]
fn pet_drag_threshold_and_release() {
    let mut drag = Drag { last: [10, 10], moved: false, body: true };
    assert_eq!(drag.step([12, 11]), None);
    assert!(!drag.moved);
    assert_eq!(drag.step([14, 10]), Some([4, 0]));
    assert_eq!(drag.step([10, 10]), Some([-4, 0]));
    assert!(drag.moved);
}

#[test]
fn pet_drag_fits_work_area() {
    let work = RECT { left: -1920, top: 0, right: 0, bottom: 1040 };
    assert_eq!(clamp([10, 900], work, [248, 192]), [-248, 848]);
    assert_eq!(clamp([-2000, -40], work, [248, 192]), [-1920, 0]);
}
