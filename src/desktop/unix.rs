use crate::URL;
use std::sync::Arc;
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowExtMacOS;
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use tray_icon::{
    menu::{ContextMenu, Menu, MenuEvent, MenuItem},
    Icon, TrayIconBuilder,
};
#[cfg(target_os = "linux")]
use {
    gtk::prelude::Cast,
    tao::platform::unix::{EventLoopWindowTargetExtUnix, WindowExtUnix},
    wry::WebViewBuilderExtUnix,
};

pub fn already_running() {
    eprintln!("tuiMusic: локальный порт 17834 занят.");
}

fn icon() -> Icon {
    let mut pixels = vec![0; 32 * 32 * 4];
    for (bar, height) in [10, 20, 28, 16, 8].into_iter().enumerate() {
        for y in 28 - height..28 {
            for x in 2..6 {
                let i = (32 * y + x + bar * 6) * 4;
                pixels[i..i + 4].copy_from_slice(&[112, 245, 207, 255]);
            }
        }
    }
    Icon::from_rgba(pixels, 32, 32).unwrap()
}

pub fn run() {
    let events = EventLoopBuilder::<String>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("tuiMusic")
        .with_inner_size(LogicalSize::new(600., 120.))
        .with_resizable(false)
        .with_decorations(false)
        .build(&events)
        .unwrap();
    let ipc = events.create_proxy();
    let url = format!("{URL}?window");
    let builder = wry::WebViewBuilder::new()
        .with_url(&url)
        .with_navigation_handler(move |to| to == url)
        .with_ipc_handler(move |msg| {
            if matches!(msg.body().as_str(), "menu" | "drag") {
                let _ = ipc.send_event(msg.into_body());
            }
        });
    #[cfg(target_os = "linux")]
    let view = builder.build_gtk(window.default_vbox().unwrap()).unwrap();
    #[cfg(target_os = "macos")]
    let view = builder.build(&window).unwrap();

    let menu = Menu::new();
    for (id, label) in [
        ("toggle", "Показать / скрыть виджет"),
        ("top", "Поверх всех окон: вкл / выкл"),
        ("copy", "Скопировать адрес для OBS"),
        ("exit", "Выход"),
    ] {
        #[cfg(target_os = "linux")]
        if id == "top" && events.is_wayland() {
            continue;
        }
        menu.append(&MenuItem::with_id(id, label, true, None))
            .unwrap();
    }
    let proxy = events.create_proxy();
    MenuEvent::set_event_handler(Some(Arc::new(move |event| {
        let _ = proxy.send_event(event.id.0);
    })));
    let mut tray = None;
    events.run(move |event, _, flow| {
        let _keep_alive = &view;
        *flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                tray = TrayIconBuilder::new()
                    .with_tooltip("tuiMusic • OBS")
                    .with_icon(icon())
                    .with_menu(Box::new(menu.clone()))
                    .build()
                    .map_err(|e| eprintln!("tuiMusic: {e}"))
                    .ok();
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if tray.is_some() {
                    window.set_visible(false);
                } else {
                    *flow = ControlFlow::Exit;
                }
            }
            Event::UserEvent(action) => match action.as_str() {
                "drag" => {
                    let _ = window.drag_window();
                }
                "menu" => {
                    #[cfg(target_os = "linux")]
                    menu.show_context_menu_for_gtk_window(window.gtk_window().upcast_ref(), None);
                    #[cfg(target_os = "macos")]
                    unsafe {
                        menu.show_context_menu_for_nsview(window.ns_view(), None);
                    }
                }
                "toggle" if !window.is_visible() || window.is_minimized() => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                }
                "toggle" if tray.is_some() => window.set_visible(false),
                "toggle" => window.set_minimized(true),
                "top" => window.set_always_on_top(!window.is_always_on_top()),
                "copy" => {
                    #[cfg(target_os = "linux")]
                    gtk::Clipboard::get(&gtk::gdk::SELECTION_CLIPBOARD).set_text(URL);
                    #[cfg(target_os = "macos")]
                    if let Err(e) = arboard::Clipboard::new().and_then(|mut c| c.set_text(URL)) {
                        eprintln!("{URL}: {e}");
                    }
                }
                "exit" => *flow = ControlFlow::Exit,
                _ => {}
            },
            _ => {}
        }
    });
}
