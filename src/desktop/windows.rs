use crate::URL;
use std::cell::{Cell, RefCell};
use webview2_com::{
    CoTaskMemPWSTR, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, Microsoft::Web::WebView2::Win32::*,
    WebMessageReceivedEventHandler,
};
use windows::{
    core::{w, Interface, Result, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{
            Com::*, DataExchange::*, LibraryLoader::GetModuleHandleW, Memory::*,
            Ole::CF_UNICODETEXT,
        },
        UI::{HiDpi::*, Input::KeyboardAndMouse::ReleaseCapture, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: PCWSTR = w!("tuiMusic.17834");
const TRAY: u32 = WM_APP + 1;
const OPEN: u32 = WM_APP + 2;
const MENU: u32 = WM_APP + 3;
const DRAG: u32 = WM_APP + 4;
const FAILED: u32 = WM_APP + 5;
const TOGGLE: usize = 1;
const TOP: usize = 2;
const COPY: usize = 3;
const EXIT: usize = 4;

thread_local! {
    static VIEW:RefCell<Option<ICoreWebView2Controller>>=const{RefCell::new(None)};
    static LOADING:Cell<bool>=const{Cell::new(false)};
    static TASKBAR:Cell<u32>=const{Cell::new(0)};
}

pub fn already_running() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(hwnd), OPEN, WPARAM(0), LPARAM(0));
        } else {
            MessageBoxW(
                None,
                w!("Локальный порт 17834 занят."),
                w!("tuiMusic"),
                MB_ICONERROR,
            );
        }
    }
}

unsafe fn attach(hwnd: HWND, controller: ICoreWebView2Controller) -> Result<()> {
    if !IsWindowVisible(hwnd).as_bool() {
        return controller.Close();
    }
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds)?;
    controller.SetBounds(bounds)?;
    controller.SetIsVisible(true)?;
    let web = controller.CoreWebView2()?;
    let settings = web.Settings()?;
    settings.SetAreDefaultContextMenusEnabled(false)?;
    settings.SetAreDevToolsEnabled(false)?;
    settings.SetIsZoomControlEnabled(false)?;
    if let Ok(advanced) = settings.cast::<ICoreWebView2Settings3>() {
        advanced.SetAreBrowserAcceleratorKeysEnabled(false)?;
    }
    let mut cookie = 0;
    web.add_WebMessageReceived(
        &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            if let Some(args) = args {
                let mut raw = PWSTR::null();
                args.TryGetWebMessageAsString(&mut raw)?;
                let command = CoTaskMemPWSTR::from(raw).to_string();
                let msg = match command.as_str() {
                    "menu" => MENU,
                    "drag" => DRAG,
                    _ => return Ok(()),
                };
                PostMessageW(Some(hwnd), msg, WPARAM(0), LPARAM(0))?;
            }
            Ok(())
        })),
        &mut cookie,
    )?;
    web.Navigate(&HSTRING::from(format!("{URL}?window")))?;
    VIEW.with(|v| v.replace(Some(controller)));
    Ok(())
}

unsafe fn show(hwnd: HWND) {
    let _ = ShowWindow(hwnd, SW_RESTORE);
    let _ = SetForegroundWindow(hwnd);
    if VIEW.with(|v| v.borrow().is_some()) || LOADING.replace(true) {
        return;
    }
    let folder = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".into());
    let profile = HSTRING::from(format!(r"{folder}\tuiMusic\WebView"));
    let ready =
        CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |_, environment| {
            let Some(env) = environment else {
                return PostMessageW(Some(hwnd), FAILED, WPARAM(0), LPARAM(0));
            };
            let callback =
                CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |_, view| {
                    LOADING.set(false);
                    if view.is_none_or(|v| attach(hwnd, v).is_err()) {
                        PostMessageW(Some(hwnd), FAILED, WPARAM(0), LPARAM(0))?;
                    }
                    Ok(())
                }));
            if env.CreateCoreWebView2Controller(hwnd, &callback).is_err() {
                PostMessageW(Some(hwnd), FAILED, WPARAM(0), LPARAM(0))?;
            }
            Ok(())
        }));
    if CreateCoreWebView2EnvironmentWithOptions(None, &profile, None, &ready).is_err() {
        let _ = PostMessageW(Some(hwnd), FAILED, WPARAM(0), LPARAM(0));
    }
}

unsafe fn hide(hwnd: HWND) {
    let _ = ShowWindow(hwnd, SW_HIDE);
    // Drop the preview renderer entirely. The OBS client has its own connection.
    if let Some(view) = VIEW.take() {
        let _ = view.Close();
    }
}

unsafe fn copy_address(hwnd: HWND) -> Result<()> {
    let text: Vec<u16> = URL.encode_utf16().chain([0]).collect();
    OpenClipboard(Some(hwnd))?;
    let result = (|| -> Result<()> {
        EmptyClipboard()?;
        let mem = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2)?;
        let ptr = GlobalLock(mem).cast::<u16>();
        if !ptr.is_null() {
            ptr.copy_from_nonoverlapping(text.as_ptr(), text.len());
            let _ = GlobalUnlock(mem);
            if SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(mem.0))).is_ok() {
                return Ok(());
            }
        }
        let _ = GlobalFree(Some(mem));
        Err(windows::core::Error::from_thread())
    })();
    let _ = CloseClipboard();
    result
}

unsafe fn is_top(hwnd: HWND) -> bool {
    GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0
}
unsafe fn menu(hwnd: HWND) {
    let Ok(menu) = CreatePopupMenu() else { return };
    let label = if IsWindowVisible(hwnd).as_bool() {
        w!("Скрыть в трей")
    } else {
        w!("Показать виджет")
    };
    let _ = AppendMenuW(menu, MF_STRING, TOGGLE, label);
    let flags = if is_top(hwnd) {
        MF_CHECKED
    } else {
        MF_UNCHECKED
    };
    let _ = AppendMenuW(menu, MF_STRING | flags, TOP, w!("Поверх всех окон"));
    let _ = AppendMenuW(menu, MF_STRING, COPY, w!("Скопировать адрес для OBS"));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(menu, MF_STRING, EXIT, w!("Выход"));
    let mut pos = POINT::default();
    let _ = GetCursorPos(&mut pos);
    let _ = SetForegroundWindow(hwnd);
    let _ = TrackPopupMenu(menu, TPM_RIGHTBUTTON, pos.x, pos.y, None, hwnd, None);
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
}

unsafe fn icon() -> HICON {
    let mut pixels = [0u8; 32 * 32 * 4];
    for (i, h) in [10, 20, 28, 16, 24].into_iter().enumerate() {
        for x in 2 + i * 6..6 + i * 6 {
            for y in 16 - h / 2..16 + h / 2 {
                let at = (y * 32 + x) * 4;
                pixels[at..at + 4].copy_from_slice(&[209, 240, 94, 255]);
            }
        }
    }
    CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), pixels.as_ptr()).unwrap_or_default()
}

unsafe fn notify(hwnd: HWND, command: NOTIFY_ICON_MESSAGE) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
        uCallbackMessage: TRAY,
        hIcon: HICON(GetClassLongPtrW(hwnd, GCLP_HICON) as _),
        ..Default::default()
    };
    for (dest, c) in data.szTip.iter_mut().zip("tuiMusic • OBS".encode_utf16()) {
        *dest = c
    }
    Shell_NotifyIconW(command, &data).as_bool()
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        TRAY => match l.0 as u32 {
            WM_LBUTTONUP => show(hwnd),
            WM_RBUTTONUP => menu(hwnd),
            _ => {}
        },
        OPEN => show(hwnd),
        MENU => menu(hwnd),
        DRAG => {
            let _ = ReleaseCapture();
            SendMessageW(
                hwnd,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(HTCAPTION as usize)),
                Some(LPARAM(0)),
            );
        }
        FAILED => {
            LOADING.set(false);
            hide(hwnd);
            MessageBoxW(
                None,
                w!("Предпросмотр WebView2 недоступен. Источник OBS продолжает работать."),
                w!("tuiMusic"),
                MB_ICONWARNING,
            );
        }
        WM_SYSCOMMAND if w.0 & 0xfff0 == SC_MINIMIZE as usize => hide(hwnd),
        WM_SIZE if w.0 == SIZE_MINIMIZED as usize => hide(hwnd),
        WM_COMMAND => match w.0 {
            TOGGLE => {
                if IsWindowVisible(hwnd).as_bool() {
                    hide(hwnd)
                } else {
                    show(hwnd)
                }
            }
            TOP => {
                let z = if is_top(hwnd) {
                    HWND_NOTOPMOST
                } else {
                    HWND_TOPMOST
                };
                let _ = SetWindowPos(
                    hwnd,
                    Some(z),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            COPY => {
                if copy_address(hwnd).is_err() {
                    MessageBoxW(None, &HSTRING::from(URL), w!("Адрес для OBS"), MB_OK);
                }
            }
            EXIT => {
                let _ = DestroyWindow(hwnd);
            }
            _ => {}
        },
        WM_DESTROY => {
            notify(hwnd, NIM_DELETE);
            if let Some(view) = VIEW.take() {
                let _ = view.Close();
            }
            PostQuitMessage(0);
        }
        _ if msg != 0 && msg == TASKBAR.get() => {
            notify(hwnd, NIM_ADD);
        }
        _ => return DefWindowProcW(hwnd, msg, w, l),
    }
    LRESULT(0)
}

pub fn run() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let instance = HINSTANCE(GetModuleHandleW(None).unwrap_or_default().0);
        let cls = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: CLASS,
            hInstance: instance,
            hIcon: icon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&cls);
        let x = (GetSystemMetrics(SM_CXSCREEN) - 600) / 2;
        let y = (GetSystemMetrics(SM_CYSCREEN) - 120) / 2;
        let Ok(hwnd) = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            w!("tuiMusic"),
            WS_POPUP | WS_MINIMIZEBOX,
            x,
            y,
            600,
            120,
            None,
            None,
            Some(instance),
            None,
        ) else {
            return;
        };
        if !notify(hwnd, NIM_ADD) {
            MessageBoxW(None,w!("Не удалось добавить значок в трей. Чтобы вернуть окно, снова запусти tuiMusic.exe."),w!("tuiMusic"),MB_ICONWARNING);
        }
        show(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyIcon(cls.hIcon);
        CoUninitialize();
    }
}
