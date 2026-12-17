use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use iced::window::raw_window_handle::{RawWindowHandle, WindowHandle};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};
use windows_sys::Win32::{Foundation::{HWND, RECT}, UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::GetClientRect}};
use wry::{WebView, WebViewBuilder, WebViewBuilderExtWindows};

pub fn shell() -> anyhow::Result<terminal::Terminal> {
    let root = std::env::var_os("SystemRoot").ok_or_else(|| anyhow::anyhow!("Missing SystemRoot"))?;
    let exe = std::path::PathBuf::from(root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
    let mut cmd = portable_pty::CommandBuilder::new(exe);
    cmd.args(["-NoLogo", "-NoProfile"]);
    #[cfg(debug_assertions)]
    if checking() {
        // Exercise a console child even though NeuraTask itself is a GUI binary.
        cmd.args(["-Command", "Write-Output 'READY'; $line = [Console]::ReadLine(); Write-Output ('REPLY-' + $line)"]);
        return terminal::Terminal::spawn(cmd, "", "ConPTY test");
    }
    cmd.cwd(std::env::current_dir()?);
    terminal::Terminal::spawn(cmd, "", "PowerShell")
}

#[derive(Default)]
struct Inbox {
    input: Vec<u8>,
    grid: [u16; 2],
    ready: bool,
    #[cfg(debug_assertions)]
    verified: bool,
}
struct Pane {
    view: WebView,
    parent: HWND,
    inbox: Rc<RefCell<Inbox>>,
    bounds: Option<[i32; 4]>,
}
#[derive(Default)]
struct Desktop {
    drawer_width: i32,
    panes: BTreeMap<usize, Pane>,
    zoom: isize,
}
thread_local! {
    static DESKTOP: RefCell<Desktop> = RefCell::new(Desktop::default());
}

impl Desktop {
    fn arrange(&mut self, focus: Option<usize>) {
        let count = self.panes.len();
        for (index, (&slot, pane)) in self.panes.iter_mut().enumerate() {
            if self.zoom != -1 && self.zoom != slot as isize {
                if pane.bounds.take().is_some() {
                    let _ = pane.view.set_visible(false);
                }
                continue;
            }
            let mut rect = RECT::default();
            // The parent belongs to iced. All WebView operations run on its UI thread.
            let dpi = unsafe {
                if GetClientRect(pane.parent, &mut rect) == 0 { continue; }
                GetDpiForWindow(pane.parent) as i32
            };
            let px = |points| (points * dpi + 48) / 96;
            let top = px(if standalone() { 58 } else { 110 });
            let bottom = px(if standalone() { 0 } else { 34 });
            let cols = if self.zoom == -1 && count > 1 { 2 } else { 1 };
            let rows = if self.zoom == -1 && count > 2 { 2 } else { 1 };
            let i = if self.zoom == -1 { index as i32 } else { 0 };
            let w = (rect.right - px(self.drawer_width)) / cols;
            let h = (rect.bottom - top - bottom) / rows;
            if w < 1 || h < 1 { continue; }
            let x = i % cols * w;
            let y = top + i / cols * h;
            let bounds = [x,y,w,h];
            if pane.bounds != Some(bounds) {
                let _ = pane.view.set_bounds(wry::Rect {
                    position: wry::dpi::PhysicalPosition::new(x,y).into(),
                    size: wry::dpi::PhysicalSize::new(w as u32,h as u32).into(),
                });
                let _ = pane.view.set_visible(true);
                pane.bounds = Some(bounds);
            }
            if focus == Some(slot) {
                let _ = pane.view.focus();
                let _ = pane.view.evaluate_script("term.focus()");
            }
        }
    }
}

fn create(handle: WindowHandle<'_>, title: &str, slot: usize) -> anyhow::Result<Pane> {
    let RawWindowHandle::Win32(win) = handle.as_raw() else { anyhow::bail!("Expected HWND") };
    let inbox = Rc::new(RefCell::new(Inbox::default()));
    let events = inbox.clone();
    let html = include_str!("terminal.html")
        .replace("/*CSS*/", include_str!("../vendor/xterm/css/xterm.css"))
        .replace("/*XTERM*/", include_str!("../vendor/xterm/lib/xterm.js"))
        .replace("/*FIT*/", include_str!("../vendor/addon-fit/lib/addon-fit.js"))
        .replace("/*TITLE*/", &serde_json::to_string(&format!("{}   /   {}",slot+1,title))?.replace('<',r"\u003c"));
    #[cfg(debug_assertions)]
    let html = if checking() {
        html.replace("/*CHECK*/", &format!(r#"
        let sent = false;
        term.onWriteParsed(() => {{
            const b = term.buffer.active;
            const lines = Array.from({{length:b.length}}, (_,i) => b.getLine(i).translateToString(true));
            if (!sent && lines.some(s => s.includes('READY'))) {{
                sent = true;
                term.input('ping{slot}\r');
            }}
            if (lines.some(s => s.includes('REPLY-ping{slot}'))) window.ipc.postMessage('PASS');
        }});
        "#))
    } else { html };
    let first_navigation = std::cell::Cell::new(true);
    let view = WebViewBuilder::new()
        .with_visible(false)
        .with_browser_accelerator_keys(false)
        .with_devtools(false)
        .with_navigation_handler(move |url| {
            first_navigation.replace(false) && url.starts_with("data:text/html;charset=utf-8;base64,")
        })
        .with_new_window_req_handler(|_,_| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            let mut state = events.borrow_mut();
            #[cfg(debug_assertions)]
            if checking() && req.body() == "PASS" {
                state.verified = true;
                eprintln!("Verified pane {} {:?}", slot, state.grid);
            }
            if let Some(data) = req.body().strip_prefix('I') {
                state.input.extend_from_slice(data.as_bytes());
            } else if let Some(size) = req.body().strip_prefix('R') {
                if let Ok(grid) = serde_json::from_str::<[u16;2]>(size) {
                    state.grid = grid;
                    state.ready = true;
                }
            }
        })
        .with_html(html)
        .build_as_child(&handle)?;
    Ok(Pane { view, parent: win.hwnd.get() as HWND, inbox, bounds: None })
}

pub fn reserve_drawer(width: f64) {
    DESKTOP.with_borrow_mut(|desktop| {
        desktop.drawer_width = width as i32;
        desktop.arrange(None);
    });
}

pub fn mount(slot: usize, title: String) -> iced::Task<Msg> {
    iced::window::get_oldest().then(move |id| {
        let Some(id) = id else { return iced::Task::done(Msg::Mounted(false)) };
        let title = title.clone();
        iced::window::run_with_handle(id, move |handle| {
            match create(handle, &title, slot) {
                Ok(pane) => {
                    DESKTOP.with_borrow_mut(|d| {
                        d.panes.insert(slot, pane);
                        d.zoom = -1;
                        d.arrange(Some(slot));
                    });
                    Msg::Mounted(true)
                }
                Err(e) => { eprintln!("WebView2: {e:#}"); Msg::Mounted(false) }
            }
        })
    })
}
pub fn unmount(slot: usize) {
    DESKTOP.with_borrow_mut(|d| { d.panes.remove(&slot); });
}
pub fn layout(zoom: isize, focus: usize) {
    DESKTOP.with_borrow_mut(|d| { d.zoom = zoom; d.arrange(Some(focus)); });
}
pub fn ready(slot: usize) -> bool {
    DESKTOP.with_borrow_mut(|d| {
        d.arrange(None);
        d.panes.get(&slot).is_some_and(|p| p.inbox.borrow().ready)
    })
}
pub fn feed(slot: usize, bytes: &[u8]) {
    DESKTOP.with_borrow(|d| {
        if let Some(p) = d.panes.get(&slot) {
            let _ = p.view.evaluate_script(&format!("receive('{}')", STANDARD.encode(bytes)));
        }
    });
}
pub fn read(slot: usize) -> (Vec<u8>, [u16; 2]) {
    DESKTOP.with_borrow(|d| {
        let mut state = d.panes[&slot].inbox.borrow_mut();
        (std::mem::take(&mut state.input), state.grid)
    })
}

#[cfg(debug_assertions)]
pub fn checking() -> bool {
    static CHECK: std::sync::LazyLock<bool> = std::sync::LazyLock::new(||
        std::env::args().any(|v| v == "--check-embedded-terminal"));
    *CHECK
}
#[cfg(debug_assertions)]
pub fn verified() -> bool {
    DESKTOP.with_borrow(|d| !d.panes.is_empty() && d.panes.values().all(|p| p.inbox.borrow().verified))
}

pub fn standalone() -> bool {
    static MODE: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::args().any(|v| v == "--terminal" || v == "--terminal-grid"
            || (cfg!(debug_assertions) && v == "--check-embedded-terminal"))
    });
    *MODE
}
