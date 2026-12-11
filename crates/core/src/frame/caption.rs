//! What Windows asks of the caption we took over: the non-client messages
//! (`WM_NCCALCSIZE`, `WM_NCHITTEST`, the caption buttons, the hover),
//! the system menu, and the theme, DPI and activation changes.

use super::*;

fn button_from_ht(code: usize) -> Option<Button> {
    match code as u32 {
        HTMINBUTTON => Some(Button::Min),
        HTMAXBUTTON => Some(Button::Max),
        HTCLOSE => Some(Button::Close),
        _ => None,
    }
}

impl Frame {
    fn top_resize_edge(&self) -> i32 {
        // SAFETY: plain metric queries.
        unsafe {
            GetSystemMetricsForDpi(SM_CYFRAME, self.dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, self.dpi)
        }
    }

    fn track(&mut self, hwnd: HWND) {
        let mut event = TRACKMOUSEEVENT {
            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE | TME_NONCLIENT,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: a valid structure for our own window.
        let _ = unsafe { TrackMouseEvent(&mut event) };
        self.tracking = true;
    }

    fn press(hwnd: HWND, button: Button) {
        // SAFETY: our own window.
        unsafe {
            match button {
                Button::Min => {
                    crate::window::show(hwnd, SW_MINIMIZE);
                }
                Button::Max => {
                    crate::window::show(
                        hwnd,
                        if IsZoomed(hwnd).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        },
                    );
                }
                Button::Close => {
                    crate::window::post(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }

    /// The system menu at screen point `at`, shown by us: `DefWindowProc`
    /// greys the items that do not apply before showing it, so do we.
    fn system_menu(hwnd: HWND, at: POINT) {
        // SAFETY: the window's own system menu, tracked modally.
        unsafe {
            let menu = GetSystemMenu(hwnd, false);
            if menu.is_invalid() {
                return;
            }
            let zoomed = IsZoomed(hwnd).as_bool();
            let iconic = IsIconic(hwnd).as_bool();
            let state = |on: bool| MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED };
            let _ = EnableMenuItem(menu, SC_RESTORE, state(zoomed || iconic));
            let _ = EnableMenuItem(menu, SC_MOVE, state(!zoomed && !iconic));
            let _ = EnableMenuItem(menu, SC_SIZE, state(!zoomed && !iconic));
            let _ = EnableMenuItem(menu, SC_MINIMIZE, state(!iconic));
            let _ = EnableMenuItem(menu, SC_MAXIMIZE, state(!zoomed));
            let _ = SetMenuDefaultItem(menu, SC_CLOSE, 0);
            // Ours, after Close, added to the window's copy of the menu once;
            // their keys are the ones in use, which `<keys>` may change.
            let items: Vec<(u32, Vec<u16>)> = (identity().system_items)()
                .into_iter()
                .map(|(command, text)| (command, wide(&text)))
                .collect();
            if let Some(&(first, _)) = items.first() {
                if GetMenuState(menu, first, MF_BYCOMMAND) != u32::MAX {
                    for (command, text) in &items {
                        let by = MF_BYCOMMAND | MF_STRING;
                        let _ = ModifyMenuW(
                            menu,
                            *command,
                            by,
                            *command as usize,
                            PCWSTR(text.as_ptr()),
                        );
                    }
                } else {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                    for (command, text) in &items {
                        let _ =
                            AppendMenuW(menu, MF_STRING, *command as usize, PCWSTR(text.as_ptr()));
                    }
                }
            }
            // The menu closes by a click elsewhere only if its window is the
            // foreground one.
            crate::window::set_foreground(hwnd);
            let command = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                at.x,
                at.y,
                None,
                hwnd,
                None,
            );
            if command.0 != 0 {
                // lParam 0, as from the keyboard: Move and Size then work
                // with the arrow keys, as from Windows' own system menu.
                crate::window::post(hwnd, WM_SYSCOMMAND, WPARAM(command.0 as usize), LPARAM(0));
            }
        }
    }

    /// `WM_NCCALCSIZE` with `wParam` TRUE: Windows computes the left, right
    /// and bottom frame; the top is ours (no caption, no top border).
    fn calc_size(&self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: with wParam TRUE, lParam is an NCCALCSIZE_PARAMS.
        let params = unsafe { &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS) };
        let top = params.rgrc[0].top;
        // Let Windows compute the left/right/bottom frame, then put
        // the top back: no caption, no top border.
        // SAFETY: forwarding the same message.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        params.rgrc[0].top = top;
        // SAFETY: our own window.
        if unsafe { IsZoomed(hwnd) }.as_bool() {
            // A maximized window hangs over the monitor edge by its
            // frame; keep the strip on screen.
            params.rgrc[0].top += self.top_resize_edge();
        }
        LRESULT(0)
    }

    /// `WM_NCHITTEST`: Windows' own answer for the frame; in the strip, the
    /// top resize edge, the caption buttons, the caption (the empty part,
    /// which drags the window), or the client area (the tabs and tools).
    fn hit_test(&self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        // SAFETY: forwarding the same message.
        let default = unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        if default.0 != HTCLIENT as isize {
            return default;
        }
        let (sx, sy) = lparam_point(lparam);
        let mut p = POINT { x: sx, y: sy };
        // SAFETY: our own window.
        let _ = unsafe { ScreenToClient(hwnd, &mut p) };
        // SAFETY: our own window.
        let maximized = unsafe { IsZoomed(hwnd) }.as_bool();
        let edge = self.top_resize_edge();
        if !maximized && p.y < edge {
            let (width, _) = client_size(hwnd);
            let code = if p.x < edge * 2 {
                HTTOPLEFT
            } else if p.x >= width - edge * 2 {
                HTTOPRIGHT
            } else {
                HTTOP
            };
            return LRESULT(code as isize);
        }
        let code = match self.layout(hwnd).hit(p.x as f32, p.y as f32) {
            Hit::Button(Button::Min) => HTMINBUTTON,
            Hit::Button(Button::Max) => HTMAXBUTTON,
            Hit::Button(Button::Close) => HTCLOSE,
            // The empty part of the strip drags the window; the tabs and
            // the `+` are ours: clicks reach the client area.
            Hit::Caption => HTCAPTION,
            Hit::Tab(_)
            | Hit::TabClose(_)
            | Hit::NewTab
            | Hit::Menu
            | Hit::Tool(_)
            | Hit::Arrow(_)
            | Hit::Body
            | Hit::None => HTCLIENT,
        };
        LRESULT(code as isize)
    }

    /// `WM_DPICHANGED`: the new DPI, and the size Windows suggests for it.
    fn dpi_changed(&mut self, hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
        self.dpi = u32::from(loword(wparam.0));
        // SAFETY: the suggested rectangle Windows sends with this message.
        let rect = unsafe { &*(lparam.0 as *const RECT) };
        // SAFETY: our own window.
        let _ = unsafe {
            SetWindowPos(
                hwnd,
                None,
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        invalidate(hwnd);
    }

    /// The messages of the frame; `Some` if one was handled here. Call it
    /// first in the window procedure.
    pub fn handle(
        &mut self,
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        match msg {
            WM_NCCALCSIZE if wparam.0 != 0 => Some(self.calc_size(hwnd, msg, wparam, lparam)),
            WM_NCHITTEST => Some(self.hit_test(hwnd, msg, wparam, lparam)),
            WM_NCMOUSEMOVE => {
                let hit = button_from_ht(wparam.0).map_or(Hit::Caption, Hit::Button);
                if !self.tracking {
                    self.track(hwnd);
                }
                self.set_hover(hwnd, hit);
                // Our buttons are ours: Windows must not draw its own.
                button_from_ht(wparam.0).map(|_| LRESULT(0))
            }
            // The client area's own mouse-leave (the navigation bar tracks
            // it) is not ours.
            WM_NCMOUSELEAVE => {
                self.tracking = false;
                self.pressed = Hit::None;
                self.set_hover(hwnd, Hit::None);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                let button = button_from_ht(wparam.0)?;
                self.pressed = Hit::Button(button);
                invalidate(hwnd);
                Some(LRESULT(0))
            }
            WM_NCLBUTTONUP => {
                let button = button_from_ht(wparam.0)?;
                let was = std::mem::replace(&mut self.pressed, Hit::None);
                invalidate(hwnd);
                if was == Hit::Button(button) {
                    Self::press(hwnd, button);
                }
                Some(LRESULT(0))
            }
            WM_NCRBUTTONUP if wparam.0 as u32 == HTCAPTION => {
                let (x, y) = lparam_point(lparam);
                Self::system_menu(hwnd, POINT { x, y });
                Some(LRESULT(0))
            }
            // Alt+Space: shown below the strip's left end, not wherever
            // `DefWindowProc` would put it.
            WM_SYSCOMMAND
                if (wparam.0 & 0xFFF0) as u32 == SC_KEYMENU && lparam.0 == b' ' as isize =>
            {
                let mut at = POINT {
                    x: (8.0 * self.scale()) as i32,
                    y: self.strip_height(),
                };
                // SAFETY: our own window.
                let _ = unsafe { ClientToScreen(hwnd, &mut at) };
                Self::system_menu(hwnd, at);
                Some(LRESULT(0))
            }
            WM_ERASEBKGND => Some(LRESULT(1)),
            WM_SIZE => {
                invalidate(hwnd);
                None
            }
            WM_ACTIVATE => {
                self.active = loword(wparam.0) != 0;
                invalidate(hwnd);
                None
            }
            WM_SETTINGCHANGE => {
                let dark = crate::theme::is_dark();
                if dark != self.dark {
                    self.dark = dark;
                    self.apply_theme(hwnd);
                    invalidate(hwnd);
                }
                None
            }
            WM_DPICHANGED => {
                self.dpi_changed(hwnd, wparam, lparam);
                Some(LRESULT(0))
            }
            _ => None,
        }
    }
}
