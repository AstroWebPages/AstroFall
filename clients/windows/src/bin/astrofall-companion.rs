#[cfg(not(windows))]
fn main() {
    eprintln!("astrofall-companion is a Win32 app; it runs on Windows only");
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    if let Err(error) = app::run() {
        eprintln!("AstroFall companion: {error}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod app {
    use astrofall_core::CompanionState;
    use freefall_windows::hooks::{self, Pumped};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColorBrush, HDC, SetBkMode, SetTextColor, TRANSPARENT};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgCtrlID, GetMessageW, HMENU, IDC_ARROW,
        LoadCursorW, MSG, PostQuitMessage, RegisterClassW, SW_SHOW, ShowWindow, TranslateMessage, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_CTLCOLORSTATIC, WM_DESTROY, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_DISABLED, WS_MINIMIZEBOX,
        WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{PCWSTR, w};

    const DOT_ID: i32 = 1;
    const PAUSE_ID: i32 = 2;
    const STOP_ID: i32 = 3;

    extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_CTLCOLORSTATIC => {
                let control = HWND(lparam.0 as *mut _);
                let hdc = HDC(wparam.0 as *mut _);
                // SAFETY: this is the control and device context supplied by Win32 for this message.
                unsafe {
                    if GetDlgCtrlID(control) == DOT_ID {
                        let (red, green, blue) = CompanionState::Idle.dot_rgb();
                        let color = COLORREF(u32::from(red) | (u32::from(green) << 8) | (u32::from(blue) << 16));
                        let _ = SetTextColor(hdc, color);
                        let _ = SetBkMode(hdc, TRANSPARENT);
                    }
                    LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
                }
            }
            WM_DESTROY => {
                // SAFETY: ends this window's message loop.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            // SAFETY: default handling for messages this prototype does not own.
            _ => unsafe { DefWindowProcW(hwnd, message, wparam, lparam) },
        }
    }

    fn child(
        parent: HWND,
        class: PCWSTR,
        title: PCWSTR,
        style: WINDOW_STYLE,
        id: i32,
        rect: [i32; 4],
    ) -> windows::core::Result<HWND> {
        // SAFETY: creates a child control owned by our companion window.
        unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                title,
                WS_CHILD | WS_VISIBLE | style,
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                Some(parent),
                Some(HMENU(id as isize as *mut _)),
                None,
                None,
            )
        }
    }

    pub fn run() -> windows::core::Result<()> {
        // SAFETY: all controls and the message loop belong to this UI thread.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = w!("AstroFallCompanionWindow");
            let window_class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hbrBackground: GetSysColorBrush(COLOR_WINDOW),
                ..Default::default()
            };
            if RegisterClassW(&window_class) == 0 {
                return Err(windows::core::Error::from_thread());
            }

            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("AstroFall - prototipo"),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                120,
                120,
                390,
                260,
                None,
                None,
                Some(instance.into()),
                None,
            )?;

            child(hwnd, w!("STATIC"), w!("●"), WINDOW_STYLE(0), DOT_ID, [20, 20, 32, 32])?;
            child(
                hwnd,
                w!("STATIC"),
                w!("AstroFall"),
                WINDOW_STYLE(0),
                10,
                [58, 24, 280, 28],
            )?;
            child(
                hwnd,
                w!("STATIC"),
                w!("Integración con Freefall: en desarrollo"),
                WINDOW_STYLE(0),
                11,
                [20, 72, 340, 24],
            )?;
            child(
                hwnd,
                w!("STATIC"),
                w!("No está conectado a VS Code ni a MCP."),
                WINDOW_STYLE(0),
                12,
                [20, 102, 340, 24],
            )?;
            child(
                hwnd,
                w!("STATIC"),
                w!("No captura pantalla ni controla el equipo."),
                WINDOW_STYLE(0),
                13,
                [20, 128, 340, 24],
            )?;
            child(
                hwnd,
                w!("STATIC"),
                w!("Pausa/Detener requieren sesión y consentimiento."),
                WINDOW_STYLE(0),
                14,
                [20, 152, 340, 24],
            )?;
            child(
                hwnd,
                w!("BUTTON"),
                w!("Pausar"),
                WS_DISABLED | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                PAUSE_ID,
                [20, 184, 120, 32],
            )?;
            child(
                hwnd,
                w!("BUTTON"),
                w!("Detener"),
                WS_DISABLED | WS_TABSTOP | WINDOW_STYLE(BS_PUSHBUTTON as u32),
                STOP_ID,
                [154, 184, 120, 32],
            )?;

            let _ = ShowWindow(hwnd, SW_SHOW);
            let mut message = MSG::default();
            while hooks::pumped(GetMessageW(&mut message, None, 0, 0).0) == Pumped::Message {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        Ok(())
    }
}
