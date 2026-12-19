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
    use std::fs;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::{self, JoinHandle};
    use std::time::Duration;

    use astrofall_core::CompanionState;
    use freefall_windows::hooks::{self, Pumped};
    use serde_json::{Value, json};
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        COLOR_WINDOW, GetSysColorBrush, HDC, InvalidateRect, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        BS_PUSHBUTTON, CreateWindowExW, DefWindowProcW, DispatchMessageW, GetDlgCtrlID, GetDlgItem, GetMessageW, HMENU,
        IDC_ARROW, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassW, SW_SHOW, SetWindowTextW,
        ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CTLCOLORSTATIC, WM_DESTROY, WNDCLASSW,
        WS_CAPTION, WS_CHILD, WS_DISABLED, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
    };
    use windows::core::{PCWSTR, w};

    const DOT_ID: i32 = 1;
    const STATUS_ID: i32 = 11;
    const PAUSE_ID: i32 = 2;
    const STOP_ID: i32 = 3;
    const WM_COMPANION_STATUS: u32 = WM_APP + 1;
    const STATUS_DISCONNECTED: usize = 0;
    const STATUS_CONNECTED: usize = 1;
    const STATUS_ERROR: usize = 2;

    static STOP_POLLING: AtomicBool = AtomicBool::new(false);
    static CONNECTION_STATE: AtomicUsize = AtomicUsize::new(STATUS_DISCONNECTED);

    extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_COMPANION_STATUS => {
                let state = match wparam.0 {
                    STATUS_CONNECTED => STATUS_CONNECTED,
                    STATUS_ERROR => STATUS_ERROR,
                    _ => STATUS_DISCONNECTED,
                };
                CONNECTION_STATE.store(state, Ordering::SeqCst);
                let text = match state {
                    STATUS_CONNECTED => w!("Freefall MCP conectado"),
                    STATUS_ERROR => w!("Error al verificar MCP (ver consola)"),
                    _ => w!("MCP de Freefall no detectado"),
                };
                // SAFETY: updates the status control owned by this window.
                unsafe {
                    match GetDlgItem(Some(hwnd), STATUS_ID) {
                        Ok(control) => {
                            if let Err(error) = SetWindowTextW(control, text) {
                                eprintln!("AstroFall status label: {error}");
                            }
                        }
                        Err(error) => eprintln!("AstroFall status control: {error}"),
                    }
                    match GetDlgItem(Some(hwnd), DOT_ID) {
                        Ok(dot) => {
                            let _ = InvalidateRect(Some(dot), None, true);
                        }
                        Err(error) => eprintln!("AstroFall indicator control: {error}"),
                    }
                }
                LRESULT(0)
            }
            WM_CTLCOLORSTATIC => {
                let control = HWND(lparam.0 as *mut _);
                let hdc = HDC(wparam.0 as *mut _);
                // SAFETY: this is the control and device context supplied by Win32 for this message.
                unsafe {
                    if GetDlgCtrlID(control) == DOT_ID {
                        let (red, green, blue) = match CONNECTION_STATE.load(Ordering::SeqCst) {
                            STATUS_CONNECTED => (0x1F, 0xA9, 0x71),
                            STATUS_ERROR => (0xE3, 0x36, 0x5A),
                            _ => CompanionState::Idle.dot_rgb(),
                        };
                        let color = COLORREF(u32::from(red) | (u32::from(green) << 8) | (u32::from(blue) << 16));
                        let _ = SetTextColor(hdc, color);
                        let _ = SetBkMode(hdc, TRANSPARENT);
                    }
                    LRESULT(GetSysColorBrush(COLOR_WINDOW).0 as isize)
                }
            }
            WM_DESTROY => {
                STOP_POLLING.store(true, Ordering::SeqCst);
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

    fn query_endpoint(path: &Path) -> Result<bool, String> {
        let contents = match fs::read(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format!("cannot read MCP endpoint: {error}")),
        };
        let endpoint: Value =
            serde_json::from_slice(&contents).map_err(|error| format!("invalid MCP endpoint: {error}"))?;
        let port = endpoint
            .get("port")
            .and_then(Value::as_u64)
            .filter(|port| (1..=u64::from(u16::MAX)).contains(port))
            .ok_or("invalid MCP endpoint port")? as u16;
        let token = endpoint
            .get("token")
            .and_then(Value::as_str)
            .filter(|token| token.len() == 64 && token.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or("invalid MCP endpoint token")?;

        let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port);
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(500))
            .map_err(|error| format!("cannot reach MCP endpoint: {error}"))?;
        stream
            .set_read_timeout(Some(Duration::from_millis(500)))
            .map_err(|error| format!("cannot set MCP read timeout: {error}"))?;
        stream
            .set_write_timeout(Some(Duration::from_millis(500)))
            .map_err(|error| format!("cannot set MCP write timeout: {error}"))?;
        let mut request = serde_json::to_vec(&json!({"op": "status", "token": token}))
            .map_err(|error| format!("cannot encode MCP status request: {error}"))?;
        request.push(b'\n');
        stream
            .write_all(&request)
            .map_err(|error| format!("cannot send MCP status request: {error}"))?;

        let mut response = Vec::new();
        let read = BufReader::new(stream)
            .take(4096)
            .read_until(b'\n', &mut response)
            .map_err(|error| format!("cannot read MCP status response: {error}"))?;
        if read == 0 || read >= 4096 {
            return Err("invalid MCP status response length".into());
        }
        let response: Value =
            serde_json::from_slice(&response).map_err(|error| format!("invalid MCP status response: {error}"))?;
        if response.get("error").and_then(Value::as_str) == Some("unauthorized") {
            return Err("MCP status endpoint rejected its token; restart the MCP server".into());
        }
        response
            .get("value")
            .and_then(|value| value.get("connected"))
            .and_then(Value::as_bool)
            .ok_or_else(|| "MCP status response did not contain a connection state".into())
    }

    fn probe_directory(directory: &Path) -> Result<bool, String> {
        let entries = match fs::read_dir(directory) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(error) => return Err(format!("cannot inspect MCP status directory: {error}")),
        };

        let mut last_error = None;
        for entry in entries {
            let entry = entry.map_err(|error| format!("cannot inspect MCP status entry: {error}"))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            if !name.starts_with("companion-") || !name.ends_with(".json") {
                continue;
            }
            match query_endpoint(&entry.path()) {
                Ok(true) => return Ok(true),
                Ok(false) => {}
                Err(error) => last_error = Some(error),
            }
        }
        match last_error {
            Some(error) => Err(error),
            None => Ok(false),
        }
    }

    fn probe_mcp() -> Result<bool, String> {
        let profile = std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .ok_or("cannot locate the user profile for MCP status")?;
        probe_directory(&std::path::PathBuf::from(profile).join(".freefall"))
    }

    fn start_status_poller(hwnd: HWND) -> std::io::Result<JoinHandle<()>> {
        let raw_hwnd = hwnd.0 as isize;
        thread::Builder::new()
            .name("astrofall-mcp-status".into())
            .spawn(move || {
                let mut previous = None;
                while !STOP_POLLING.load(Ordering::SeqCst) {
                    let (status, error) = match probe_mcp() {
                        Ok(true) => (STATUS_CONNECTED, None),
                        Ok(false) => (STATUS_DISCONNECTED, None),
                        Err(error) => (STATUS_ERROR, Some(error)),
                    };
                    if previous != Some(status) {
                        if let Some(error) = error {
                            eprintln!("AstroFall MCP status: {error}");
                        }
                        let hwnd = HWND(raw_hwnd as *mut _);
                        // SAFETY: posts a status code to the companion window's message queue.
                        if unsafe { PostMessageW(Some(hwnd), WM_COMPANION_STATUS, WPARAM(status), LPARAM(0)) }.is_err()
                        {
                            break;
                        }
                        previous = Some(status);
                    }
                    for _ in 0..10 {
                        if STOP_POLLING.load(Ordering::SeqCst) {
                            break;
                        }
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            })
    }

    pub fn run() -> Result<(), Box<dyn std::error::Error>> {
        // SAFETY: all controls and the message loop belong to this UI thread.
        unsafe {
            STOP_POLLING.store(false, Ordering::SeqCst);
            CONNECTION_STATE.store(STATUS_DISCONNECTED, Ordering::SeqCst);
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
                return Err(Box::new(windows::core::Error::from_thread()));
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
                w!("Buscando MCP de Freefall..."),
                WINDOW_STYLE(0),
                STATUS_ID,
                [20, 72, 340, 24],
            )?;
            child(
                hwnd,
                w!("STATIC"),
                w!("El estado se consulta por un canal local autenticado."),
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

            let status_poller = start_status_poller(hwnd)?;
            let _ = ShowWindow(hwnd, SW_SHOW);
            let mut message = MSG::default();
            while hooks::pumped(GetMessageW(&mut message, None, 0, 0).0) == Pumped::Message {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            STOP_POLLING.store(true, Ordering::SeqCst);
            status_poller
                .join()
                .map_err(|_| std::io::Error::other("MCP status worker panicked"))?;
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::probe_directory;
        use serde_json::{Value, json};
        use std::fs;
        use std::io::{BufRead, BufReader, Write};
        use std::net::{Ipv4Addr, TcpListener};
        use std::thread;
        use std::time::{SystemTime, UNIX_EPOCH};

        #[test]
        fn status_probe_authenticates_the_local_mcp_endpoint() {
            let unique = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos();
            let directory = std::env::temp_dir().join(format!("astrofall-mcp-status-{}-{unique}", std::process::id()));
            fs::create_dir(&directory).expect("create endpoint directory");

            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("bind test listener");
            let port = listener.local_addr().expect("listener address").port();
            let token = "ab".repeat(32);
            fs::write(
                directory.join("companion-test.json"),
                json!({"port": port, "token": token}).to_string(),
            )
            .expect("write endpoint");

            let server = thread::spawn(move || {
                let (stream, _) = listener.accept().expect("accept status request");
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                reader.read_line(&mut line).expect("read status request");
                let request: Value = serde_json::from_str(&line).expect("parse status request");
                assert_eq!(request["op"], "status");
                assert_eq!(request["token"], token);
                reader
                    .get_mut()
                    .write_all(b"{\"value\":{\"connected\":true}}\n")
                    .expect("write status response");
            });

            assert!(probe_directory(&directory).expect("probe endpoint"));
            server.join().expect("status endpoint thread");
            fs::remove_dir_all(directory).expect("remove endpoint directory");
        }
    }
}
