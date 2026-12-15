//! Win32 transparent layered overlay window (`UpdateLayeredWindow` with `ULW_ALPHA`).

/// Mouse input events captured directly from opaque overlay sprite pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseEvent {
    LeftDown { screen_x: i32, screen_y: i32 },
    DragMove { screen_x: i32, screen_y: i32 },
    LeftUp { screen_x: i32, screen_y: i32 },
}

#[cfg(windows)]
mod win32_impl {
    use super::MouseEvent;
    use crate::blitter::RgbaFrame;
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::ptr::{copy_nonoverlapping, null_mut};
    use windows::core::w;
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
        GetMessageW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW,
        SetTimer, SetWindowLongPtrW, ShowWindow, TranslateMessage, UpdateLayeredWindow,
        GWL_EXSTYLE, IDC_ARROW, MSG, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CAPTURECHANGED,
        WM_DESTROY, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_TIMER, WNDCLASSEXW,
        WNDCLASS_STYLES, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };

    const OVERLAY_CLASS_NAME: windows::core::PCWSTR = w!("DeskPalsOverlayWindow");
    const TIMER_TICK_ID: usize = 1;

    thread_local! {
        static MOUSE_QUEUE: RefCell<Vec<MouseEvent>> = const { RefCell::new(Vec::new()) };
        static IS_DRAGGING: Cell<bool> = const { Cell::new(false) };
    }

    /// Queries the current mouse cursor screen coordinates `(x, y)`.
    pub fn query_cursor_pos() -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        unsafe { GetCursorPos(&mut pt) }.ok()?;
        Some((pt.x, pt.y))
    }

    /// Borderless always-on-top Win32 layered window for transparent sprite blitting.
    pub struct OverlayWindow {
        hwnd: HWND,
    }

    struct ScreenDcGuard(HDC);
    impl Drop for ScreenDcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    ReleaseDC(None, self.0);
                }
            }
        }
    }

    struct MemDcGuard(HDC);
    impl Drop for MemDcGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() {
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct DibGuard {
        mem_dc: HDC,
        old_obj: HGDIOBJ,
        dib: HBITMAP,
    }
    impl Drop for DibGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.old_obj.is_invalid() {
                    SelectObject(self.mem_dc, self.old_obj);
                }
                if !self.dib.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(self.dib.0));
                }
            }
        }
    }

    impl OverlayWindow {
        /// Creates a hidden borderless layered window at `(x, y)` with size `(width, height)`.
        pub fn create(x: i32, y: i32, width: i32, height: i32) -> Result<Self, String> {
            let module = unsafe { GetModuleHandleW(None) }
                .map_err(|err| format!("GetModuleHandleW failed: {err}"))?;
            let instance: HINSTANCE = module.into();

            let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default();
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: WNDCLASS_STYLES(0),
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: OVERLAY_CLASS_NAME,
                ..Default::default()
            };

            let atom = unsafe { RegisterClassExW(&wc) };
            if atom == 0 {
                let err = windows::core::Error::from_thread();
                if err.code().0 as u32 != 0x8007_0582 {
                    return Err(format!("RegisterClassExW failed: {err}"));
                }
            }

            // ULW_ALPHA already passes clicks through transparent (alpha == 0) pixels natively.
            let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    OVERLAY_CLASS_NAME,
                    w!("DeskPals"),
                    WS_POPUP,
                    x,
                    y,
                    width,
                    height,
                    None,
                    None,
                    Some(instance),
                    None,
                )
            }
            .map_err(|err| format!("CreateWindowExW failed: {err}"))?;

            Ok(Self { hwnd })
        }

        /// Uploads `frame` at screen coordinates `(x, y)` via `UpdateLayeredWindow(ULW_ALPHA)`.
        pub fn render_frame(&self, x: i32, y: i32, frame: &RgbaFrame) -> Result<(), String> {
            let bgra = frame.to_premultiplied_bgra();
            let width = i32::try_from(frame.width).map_err(|_| "frame width overflow")?;
            let height = i32::try_from(frame.height).map_err(|_| "frame height overflow")?;

            let screen_dc = ScreenDcGuard(unsafe { GetDC(None) });
            if screen_dc.0.is_invalid() {
                return Err("GetDC(None) returned null HDC".to_string());
            }

            let mem_dc = MemDcGuard(unsafe { CreateCompatibleDC(Some(screen_dc.0)) });
            if mem_dc.0.is_invalid() {
                return Err("CreateCompatibleDC failed".to_string());
            }

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits_ptr: *mut c_void = null_mut();
            let dib = unsafe {
                CreateDIBSection(Some(mem_dc.0), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            }
            .map_err(|err| format!("CreateDIBSection failed: {err}"))?;

            let old_obj = unsafe { SelectObject(mem_dc.0, HGDIOBJ(dib.0)) };
            let _dib_guard = DibGuard {
                mem_dc: mem_dc.0,
                old_obj,
                dib,
            };

            if bits_ptr.is_null() {
                return Err("CreateDIBSection returned null pixel pointer".to_string());
            }
            unsafe {
                copy_nonoverlapping(bgra.as_ptr(), bits_ptr.cast::<u8>(), bgra.len());
            }

            let pt_dst = POINT { x, y };
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            unsafe {
                UpdateLayeredWindow(
                    self.hwnd,
                    Some(screen_dc.0),
                    Some(&pt_dst),
                    Some(&size),
                    Some(mem_dc.0),
                    Some(&pt_src),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                )
            }
            .map_err(|err| format!("UpdateLayeredWindow failed: {err}"))
        }

        /// Shows or hides the overlay window without stealing focus.
        #[allow(dead_code)]
        pub fn set_visible(&self, visible: bool) {
            let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
            unsafe {
                let _ = ShowWindow(self.hwnd, cmd);
            }
        }

        /// Enables or disables `WS_EX_TRANSPARENT` full click-through behavior.
        pub fn set_click_through(&self, click_through: bool) {
            let current = unsafe { GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) };
            let flag = WS_EX_TRANSPARENT.0 as isize;
            let updated = if click_through {
                current | flag
            } else {
                current & !flag
            };
            if updated != current {
                unsafe {
                    SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, updated);
                }
            }
        }

        /// Drains pending mouse events captured by the overlay window.
        pub fn poll_mouse_events(&self) -> Vec<MouseEvent> {
            MOUSE_QUEUE.with(|q| q.borrow_mut().drain(..).collect())
        }

        /// Runs the low-CPU Win32 `GetMessageW` event loop, invoking `on_tick` on each cycle.
        pub fn run_event_loop<F>(&self, tick_ms: u32, mut on_tick: F)
        where
            F: FnMut() -> bool,
        {
            unsafe {
                SetTimer(Some(self.hwnd), TIMER_TICK_ID, tick_ms.max(16), None);
            }

            let mut msg = MSG::default();
            loop {
                let status = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                if status.0 <= 0 {
                    break;
                }
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                if !on_tick() {
                    unsafe {
                        let _ = DestroyWindow(self.hwnd);
                    }
                    break;
                }
            }

            unsafe {
                let _ = KillTimer(Some(self.hwnd), TIMER_TICK_ID);
            }
        }
    }

    impl Drop for OverlayWindow {
        fn drop(&mut self) {
            if !self.hwnd.is_invalid() {
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
            }
        }
    }

    unsafe extern "system" fn overlay_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_TIMER => LRESULT(0),
            WM_LBUTTONDOWN => {
                if let Some((screen_x, screen_y)) = query_cursor_pos() {
                    IS_DRAGGING.with(|d| d.set(true));
                    unsafe {
                        let _ = SetCapture(hwnd);
                    }
                    MOUSE_QUEUE.with(|q| {
                        q.borrow_mut()
                            .push(MouseEvent::LeftDown { screen_x, screen_y });
                    });
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if IS_DRAGGING.with(|d| d.get()) {
                    if let Some((screen_x, screen_y)) = query_cursor_pos() {
                        MOUSE_QUEUE.with(|q| {
                            q.borrow_mut()
                                .push(MouseEvent::DragMove { screen_x, screen_y });
                        });
                    }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if IS_DRAGGING.with(|d| d.replace(false)) {
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                    if let Some((screen_x, screen_y)) = query_cursor_pos() {
                        MOUSE_QUEUE.with(|q| {
                            q.borrow_mut()
                                .push(MouseEvent::LeftUp { screen_x, screen_y });
                        });
                    }
                }
                LRESULT(0)
            }
            WM_CAPTURECHANGED => {
                IS_DRAGGING.with(|d| d.set(false));
                LRESULT(0)
            }
            WM_DESTROY => {
                unsafe {
                    PostQuitMessage(0);
                }
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }
}

#[cfg(not(windows))]
mod win32_impl {
    use super::MouseEvent;
    use crate::blitter::RgbaFrame;

    pub fn query_cursor_pos() -> Option<(i32, i32)> {
        None
    }

    pub struct OverlayWindow;

    impl OverlayWindow {
        pub fn create(_x: i32, _y: i32, _width: i32, _height: i32) -> Result<Self, String> {
            Err("Win32 overlay window is only supported on Windows".to_string())
        }

        pub fn render_frame(&self, _x: i32, _y: i32, _frame: &RgbaFrame) -> Result<(), String> {
            Ok(())
        }

        #[allow(dead_code)]
        pub fn set_visible(&self, _visible: bool) {}

        pub fn set_click_through(&self, _click_through: bool) {}

        pub fn poll_mouse_events(&self) -> Vec<MouseEvent> {
            Vec::new()
        }

        pub fn run_event_loop<F>(&self, _tick_ms: u32, mut _on_tick: F)
        where
            F: FnMut() -> bool,
        {
        }
    }
}

pub use win32_impl::{query_cursor_pos, OverlayWindow};
