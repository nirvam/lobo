#![cfg_attr(target_family = "wasm", no_main)]

mod keys;
mod view;
#[cfg(any(target_family = "wasm", test))]
mod web_storage;

#[cfg(target_family = "wasm")]
use std::borrow::Cow;

use gpui::{App, AppContext, WindowOptions};
#[cfg(not(target_family = "wasm"))]
use gpui::{Bounds, TitlebarOptions, WindowBounds, px, size};
use lobo_core::input::GameSession;
use rand::rng;

use crate::view::LoboView;

#[cfg(target_family = "wasm")]
fn load_web_fonts(cx: &App) -> bool {
    let fonts = [
        Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMonoNL-Regular.ttf").as_slice()),
        Cow::Borrowed(include_bytes!("../assets/fonts/JetBrainsMonoNL-Bold.ttf").as_slice()),
    ];
    if let Err(err) = cx.text_system().add_fonts(fonts.into()) {
        web_sys::console::error_1(&format!("failed to load JetBrains Mono NL: {err:#}").into());
        return false;
    }
    true
}

#[cfg(not(target_family = "wasm"))]
fn create_session() -> GameSession {
    let mut thread_rng = rng();
    GameSession::with_default_storage(&mut thread_rng)
}

#[cfg(target_family = "wasm")]
fn create_session() -> GameSession {
    let mut thread_rng = rng();
    GameSession::new(&mut thread_rng, web_storage::default_web_storage())
}

#[cfg(not(target_family = "wasm"))]
fn build_window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(880.0), px(620.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some("lobo :: postas-50".into()),
            ..Default::default()
        }),
        app_id: Some("lobo-gui".to_string()),
        ..Default::default()
    }
}

#[cfg(target_family = "wasm")]
fn build_window_options(_cx: &App) -> WindowOptions {
    WindowOptions::default()
}

fn run_app() {
    #[cfg(target_family = "wasm")]
    let app = gpui_platform::single_threaded_web();
    #[cfg(not(target_family = "wasm"))]
    let app = gpui_platform::application();

    app.run(|cx: &mut App| {
        #[cfg(target_family = "wasm")]
        if !load_web_fonts(cx) {
            return;
        }

        #[cfg(not(target_family = "wasm"))]
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let options = build_window_options(cx);
        let open = cx.open_window(options, |window, cx| {
            let session = create_session();
            cx.new(|cx| LoboView::new(session, window, cx))
        });

        cx.spawn(async move |cx| {
            if let Err(err) = open.await {
                #[cfg(target_family = "wasm")]
                {
                    let _ = cx;
                    web_sys::console::error_1(
                        &format!("failed to open lobo web view: {err}").into(),
                    );
                }
                #[cfg(not(target_family = "wasm"))]
                {
                    eprintln!("failed to open lobo-gui window: {err}");
                    cx.update(|cx| cx.quit());
                }
            }
        })
        .detach();

        cx.activate(true);
    });
}

#[cfg(not(target_family = "wasm"))]
fn main() {
    run_app();
}

#[cfg(target_family = "wasm")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    run_app();
}
