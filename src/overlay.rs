//! Shows the existing shop over Dota using the helper's own Win32 window.

use std::{
    cell::Cell,
    io,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ClientToScreen,
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

use crate::{
    keys::ShopKey,
    settings::Side,
    window::{rect as window_rect, shop_top},
};

const TIMER: usize = 1;
const POLL_MS: u32 = 15;
const OVERLAY_STYLE: i32 = (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) as i32;
const STYLE_MASK: i32 = OVERLAY_STYLE | WS_EX_APPWINDOW as i32;
const KEEP_GEOMETRY: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;

pub struct Overlay(Box<NativeOverlay>);

struct NativeOverlay {
    window: Cell<HWND>,
    key: ShopKey,
    side: Cell<Side>,
    position: Cell<Option<POINT>>,
    state: Cell<State>,
    /// Set when the panel hides, until the app reads it to close its open menus.
    hidden: Cell<bool>,
    /// Set while Dota is in a match that is not the event: the shop key then does nothing.
    outside_event: Arc<AtomicBool>,
}

#[derive(Clone, Copy)]
struct Placement {
    bounds: RECT,
    style: i32,
}

#[derive(Clone, Copy, Default)]
struct State {
    foreground: HWND,
    game: HWND,
    key: i32,
    down: bool,
    /// Whether the primary mouse button was down at the last poll.
    clicking: bool,
    /// Whether Esc was down at the last poll.
    escaping: bool,
    shown: bool,
    placement: Option<Placement>,
}

impl Overlay {
    pub fn start(
        frame: &eframe::Frame,
        key: ShopKey,
        side: Side,
        outside_event: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        let handle = frame.window_handle().map_err(io::Error::other)?;
        let RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return Err(io::Error::other("The overlay requires a Win32 window"));
        };
        Self::attach(handle.hwnd.get(), key, side, outside_event)
    }

    fn attach(
        window: HWND,
        key: ShopKey,
        side: Side,
        outside_event: Arc<AtomicBool>,
    ) -> io::Result<Self> {
        let overlay = Self(Box::new(NativeOverlay {
            window: Cell::new(window),
            key,
            side: Cell::new(side),
            position: Cell::new(None),
            state: Cell::new(State::default()),
            hidden: Cell::new(false),
            outside_event,
        }));
        // SAFETY: this runs on the helper's UI thread. The box stays at the same address
        // until the subclass is removed. The timer runs on that thread, even while hidden.
        unsafe {
            let data = (&raw const *overlay.0) as usize;
            if SetWindowSubclass(window, Some(overlay_proc), TIMER, data) == 0
                || SetTimer(window, TIMER, POLL_MS, None) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        Ok(overlay)
    }

    pub fn set_side(&self, side: Side) -> bool {
        self.0.side.set(side);
        self.0.position.set(None);
        let state = self.0.state.get();
        state.shown && self.0.show(state.game)
    }

    pub fn move_by(&self, dx: i32, dy: i32) {
        let state = self.0.state.get();
        let window = self.0.window.get();
        let Some(bounds) = window_rect(window) else {
            return;
        };
        let position = POINT {
            x: bounds.left + dx,
            y: bounds.top + dy,
        };
        // SAFETY: move only the helper window. Dota retains keyboard focus.
        if unsafe {
            SetWindowPos(
                window,
                0,
                position.x,
                position.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        } != 0
            && state.placement.is_some()
        {
            self.0.position.set(Some(position));
        }
    }

    /// Whether the panel hid since the last call: a click elsewhere in the game, Esc or
    /// the shop key closed it, or Dota lost the foreground.
    pub fn take_hidden(&self) -> bool {
        self.0.hidden.replace(false)
    }

    /// True once Dota has had the foreground: from then on the overlay places the window
    /// over the game and keeps its normal place to restore later.
    pub fn engaged(&self) -> bool {
        self.0.state.get().placement.is_some()
    }

    pub fn stop(self) {
        self.0.restore(self.0.state.get().placement);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        let window = self.0.window.get();
        if window != 0 {
            // SAFETY: we own this subclass and timer and remove them before freeing their data.
            unsafe {
                KillTimer(window, TIMER);
                RemoveWindowSubclass(window, Some(overlay_proc), TIMER);
            }
        }
    }
}

unsafe extern "system" fn overlay_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Overlay owns the box until this subclass is removed on the same UI thread.
    let overlay = unsafe { &*(data as *const NativeOverlay) };
    match message {
        WM_TIMER if wparam == TIMER => {
            overlay.poll();
            return 0;
        }
        WM_MOUSEACTIVATE if overlay.state.get().placement.is_some() => {
            return MA_NOACTIVATE as LRESULT;
        }
        WM_NCDESTROY => {
            overlay.window.set(0);
            // SAFETY: the helper window is still valid during this message.
            unsafe {
                KillTimer(window, TIMER);
                RemoveWindowSubclass(window, Some(overlay_proc), id);
            }
        }
        _ => {}
    }
    // SAFETY: continue normal processing for this window's message.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

impl NativeOverlay {
    fn poll(&self) {
        let mut state = self.state.get();
        // SAFETY: these queries only read Win32 window state.
        let foreground = unsafe { GetForegroundWindow() };
        if state.game != 0 && unsafe { IsWindow(state.game) } == 0 {
            self.restore(state.placement);
            state = State::default();
        }

        if foreground != state.foreground {
            state.foreground = foreground;
            state.key = 0;
            if state.shown {
                self.hide();
                state.shown = false;
            }
            if let Some(thread) = dota_thread(foreground) {
                if state.placement.is_none() {
                    state.placement = window_rect(self.window.get()).map(|bounds| Placement {
                        bounds,
                        // SAFETY: the subclass is running on the helper's live window.
                        style: unsafe { GetWindowLongW(self.window.get(), GWL_EXSTYLE) },
                    });
                    if state.placement.is_some() {
                        self.hide();
                    }
                }
                if state.placement.is_some() {
                    state.game = foreground;
                    state.key = self.key.virtual_key(thread);
                    state.down = key_down(state.key);
                    state.clicking = key_down(i32::from(primary_button()));
                    state.escaping = key_down(i32::from(VK_ESCAPE));
                }
            }
        } else {
            let button = primary_button();
            let click = new_press(&mut state.clicking, key_down(i32::from(button)));
            let escape = new_press(&mut state.escaping, key_down(i32::from(VK_ESCAPE)));
            let pressed = state.key != 0 && new_press(&mut state.down, key_down(state.key));
            if self.outside_event.load(Ordering::Relaxed) {
                // Turbo, normal, ranked and custom games: the helper stays out of the way.
                if state.shown {
                    self.hide();
                    state.shown = false;
                }
            } else if pressed {
                if state.shown {
                    self.hide();
                    state.shown = false;
                } else {
                    state.shown = self.show(state.game);
                }
            } else if state.shown
                && ((click && state.key != i32::from(button) && !self.cursor_over())
                    || (escape && state.key != i32::from(VK_ESCAPE)))
            {
                // Like Dota's shop, a click anywhere else in the game or Esc closes the panel.
                self.hide();
                state.shown = false;
            }
        }
        self.state.set(state);
    }

    /// Whether the mouse pointer is over the panel, including its open menus and
    /// tooltips, which egui draws inside the same window.
    fn cursor_over(&self) -> bool {
        let mut cursor = POINT { x: 0, y: 0 };
        // SAFETY: GetCursorPos writes to a caller-owned POINT.
        if unsafe { GetCursorPos(&mut cursor) } == 0 {
            return true;
        }
        window_rect(self.window.get()).is_some_and(|bounds| contains(bounds, cursor))
    }

    fn show(&self, game: HWND) -> bool {
        let (Some(area), Some(panel)) = (client_bounds(game), window_rect(self.window.get()))
        else {
            return false;
        };
        let width = (panel.right - panel.left).min(area.right - area.left);
        let top = shop_top(area);
        let height = (panel.bottom - panel.top).min(area.bottom - top);
        let x = match self.side.get() {
            Side::Left => area.left,
            Side::Right => area.right - width,
        };
        let (x, y) = self.position.get().map_or((x, top), |position| {
            (
                position.x.clamp(area.left, area.right - width),
                position.y.clamp(area.top, area.bottom - height),
            )
        });
        // SAFETY: only our live window changes. SWP_NOACTIVATE leaves Dota in the foreground.
        unsafe {
            let window = self.window.get();
            let style = GetWindowLongW(window, GWL_EXSTYLE);
            SetWindowLongW(window, GWL_EXSTYLE, (style & !STYLE_MASK) | OVERLAY_STYLE);
            SetWindowPos(
                window,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            ) != 0
        }
    }

    fn hide(&self) {
        self.hidden.set(true);
        // SAFETY: hide only the helper, without changing the foreground window.
        unsafe {
            SetWindowPos(
                self.window.get(),
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                KEEP_GEOMETRY | SWP_HIDEWINDOW,
            );
        }
    }

    fn restore(&self, placement: Option<Placement>) {
        let window = self.window.get();
        let Some(Placement { bounds, style }) = placement.filter(|_| window != 0) else {
            return;
        };
        // SAFETY: the saved style and rectangle belong to this same window.
        unsafe {
            let current = GetWindowLongW(window, GWL_EXSTYLE);
            SetWindowLongW(
                window,
                GWL_EXSTYLE,
                (current & !STYLE_MASK) | (style & STYLE_MASK),
            );
            SetWindowPos(
                window,
                HWND_NOTOPMOST,
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn key_down(key: i32) -> bool {
    // SAFETY: read only the current state of the configured key. The sign bit means down.
    key != 0 && unsafe { GetAsyncKeyState(key) } < 0
}

/// The button that clicks: the left one, or the right one when the buttons are swapped
/// in Windows for left-handed use. GetAsyncKeyState reads the physical buttons.
fn primary_button() -> u16 {
    // SAFETY: GetSystemMetrics only reads a system setting.
    if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON }
}

fn contains(bounds: RECT, point: POINT) -> bool {
    (bounds.left..bounds.right).contains(&point.x) && (bounds.top..bounds.bottom).contains(&point.y)
}

fn new_press(previous: &mut bool, down: bool) -> bool {
    !std::mem::replace(previous, down) && down
}

fn dota_thread(window: HWND) -> Option<u32> {
    let mut process = 0;
    // SAFETY: request only the executable's path and close the process handle after querying.
    unsafe {
        let thread = GetWindowThreadProcessId(window, &mut process);
        if thread == 0 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
        if handle == 0 {
            return None;
        }
        let mut path = [0; 1024];
        let mut len = path.len() as u32;
        let found = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len) != 0;
        CloseHandle(handle);
        if !found {
            return None;
        }
        let path = String::from_utf16_lossy(&path[..len as usize]);
        let name = Path::new(&path).file_name()?.to_str()?;
        name.eq_ignore_ascii_case("dota2.exe").then_some(thread)
    }
}

fn client_bounds(window: HWND) -> Option<RECT> {
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: both output buffers are writable and contain the Win32 types required.
    if unsafe {
        GetClientRect(window, &mut bounds) == 0 || ClientToScreen(window, &mut origin) == 0
    } || bounds.right <= 0
        || bounds.bottom <= 0
    {
        return None;
    }
    Some(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + bounds.right,
        bottom: origin.y + bounds.bottom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F4;

    #[test]
    fn a_click_is_inside_only_within_the_panel() {
        let panel = RECT { left: 100, top: 50, right: 400, bottom: 900 };
        assert!(contains(panel, POINT { x: 100, y: 50 }));
        assert!(contains(panel, POINT { x: 399, y: 899 }));
        assert!(!contains(panel, POINT { x: 400, y: 500 }), "the right edge is outside");
        assert!(!contains(panel, POINT { x: 250, y: 49 }));
    }

    #[test]
    fn held_key_toggles_once_per_press() {
        let mut previous = false;
        assert!(new_press(&mut previous, true));
        assert!(!new_press(&mut previous, true));
        assert!(!new_press(&mut previous, false));
        assert!(new_press(&mut previous, true));
    }

    struct TestWindow(HWND);

    impl TestWindow {
        fn offscreen(style: u32, width: i32, height: i32) -> Self {
            // SAFETY: STATIC is a built-in window class. The fixture starts hidden.
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let window = unsafe {
                CreateWindowExW(
                    style,
                    class.as_ptr(),
                    null(),
                    WS_POPUP,
                    -30000,
                    -30000,
                    width,
                    height,
                    0,
                    0,
                    0,
                    null(),
                )
            };
            assert_ne!(window, 0, "{}", io::Error::last_os_error());
            Self(window)
        }
    }

    impl Drop for TestWindow {
        fn drop(&mut self) {
            // SAFETY: each fixture destroys only its own window on the creating thread.
            unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    fn native_overlay_shows_and_accepts_clicks_without_activation() {
        let game = TestWindow::offscreen(WS_EX_TOOLWINDOW, 1280, 720);
        let window = TestWindow::offscreen(WS_EX_APPWINDOW, 640, 600);
        let overlay = Overlay::attach(window.0, ShopKey::Virtual(VK_F4), Side::Right, Arc::default()).unwrap();
        overlay.0.state.set(State {
            game: game.0,
            placement: Some(Placement {
                bounds: window_rect(window.0).unwrap(),
                style: WS_EX_APPWINDOW as i32,
            }),
            ..State::default()
        });

        for _ in 0..2 {
            assert!(overlay.0.show(game.0));
            // SAFETY: inspect and message only the fixtures or query the current foreground HWND.
            unsafe {
                assert_ne!(IsWindowVisible(window.0), 0);
                let style = GetWindowLongW(window.0, GWL_EXSTYLE) as u32;
                assert_ne!(style & WS_EX_TOPMOST, 0);
                assert_ne!(style & WS_EX_NOACTIVATE, 0);
                assert_ne!(GetForegroundWindow(), window.0);
                assert_eq!(
                    SendMessageW(window.0, WM_MOUSEACTIVATE, 0, 0),
                    MA_NOACTIVATE as LRESULT
                );
            }
            overlay.0.hide();
            assert_eq!(unsafe { IsWindowVisible(window.0) }, 0);
        }

        overlay.stop();
        assert_ne!(unsafe { IsWindowVisible(window.0) }, 0);
        assert_eq!(
            unsafe { GetWindowLongW(window.0, GWL_EXSTYLE) } & STYLE_MASK,
            WS_EX_APPWINDOW as i32
        );
    }
}
