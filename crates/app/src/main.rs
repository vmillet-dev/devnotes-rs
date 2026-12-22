//! The binary: a request-script host when relaunched as one, the application otherwise.

// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod arguments;
mod desktop;
mod logging;
#[cfg(feature = "e2e")]
mod pointer;
mod renderer;
#[cfg(feature = "e2e")]
mod sight;
#[cfg(feature = "e2e")]
mod unpainted;

// The inspection port answers anyone on the machine, without a password.
#[cfg(all(feature = "e2e", not(debug_assertions)))]
compile_error!("the e2e flavour is never a release build");

// The profiler serves egui's frames on a port: it runs at `CARGO_PROFILE_DEV_OPT_LEVEL=3`.
#[cfg(all(feature = "profiling", not(debug_assertions)))]
compile_error!("the profiling flavour is never a release build");

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use engine::app_info::METADATA;
use platform::instance::{self, Claim, Instance, Message};
use platform::paths::{self, Locations};
use platform::window::{Geometry, Screen};
use ui::Preferences;

fn main() -> ExitCode {
    // First, for the script host too: it logs nothing there, and exits the same.
    logging::install_panic_hook();
    // A script host opens no window and writes no log.
    if std::env::args_os().nth(1).is_some_and(|arg| arg == engine::SCRIPT_HOST_ARG) {
        std::process::exit(engine::serve_scripts());
    }

    let arguments = arguments::read(std::env::args_os().skip(1));
    let update_failed = arguments.update_failed;
    let installed = arguments.profile.is_none();
    let Some(locations) = arguments
        .profile
        .map(Locations::inside)
        .or_else(|| Locations::installed(paths::DEFAULT_PROFILE))
    else {
        eprintln!("{}: the system names no directory for the profile", brand::SLUG);
        return ExitCode::FAILURE;
    };
    // Before the log: a second launch writes nothing of its own.
    let instance = match claim(&locations.profile, update_failed) {
        Ok(Claim::First(instance)) => instance,
        Ok(Claim::Taken) => return hand_over(&locations.profile, arguments.action),
        Err(error) => {
            // Fails closed: a second writer would make the index silently wrong.
            eprintln!("{}: the profile could not be claimed: {error}", brand::SLUG);
            return ExitCode::FAILURE;
        }
    };
    let _logger = logging::start(&locations.logs);
    // A folder named on the command line keeps the rights it was given.
    if installed && let Err(error) = paths::keep_private(&locations.profile) {
        log::warn!("The profile is open to the machine's other accounts: {error}");
    }
    logging::reveal_in_development();
    #[cfg(feature = "profiling")]
    let _profiler = profiler();

    if let Some(library) = missing_library() {
        log::error!("The window did not open: {library} is not installed.");
        return ExitCode::FAILURE;
    }
    match run(locations, instance, update_failed) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{}", not_opened(&error));
            ExitCode::FAILURE
        }
    }
}

/// The profile taken, or found taken. ⚠️ After an update that was not installed, the process that
/// leaves may hold it still: it is waited for, where a second launch would hand over to it.
fn claim(profile: &Path, update_failed: bool) -> std::io::Result<Claim> {
    let waits_until = Instant::now() + Duration::from_secs(10);
    loop {
        match instance::claim(profile)? {
            Claim::Taken if update_failed && Instant::now() < waits_until => {
                std::thread::sleep(Duration::from_millis(100));
            }
            claimed => return Ok(claimed),
        }
    }
}

/// A library the window needs that winit would panic without: under X11 (D15), the keyboard's.
#[cfg(target_os = "linux")]
fn missing_library() -> Option<&'static str> {
    let x11 = std::env::var_os("DISPLAY").is_some();
    (x11 && xkbcommon_dl::x11::xkbcommon_x11_option().is_none())
        .then_some("libxkbcommon-x11 (libxkbcommon-x11-0 on Debian and Ubuntu, libxkbcommon-x11 on Fedora)")
}

#[cfg(not(target_os = "linux"))]
fn missing_library() -> Option<&'static str> {
    None
}

/// Why the window did not open, in words that say what to do. Under Linux, no surface or no
/// adapter means neither Vulkan nor OpenGL could draw: the system's graphics drivers, which the
/// `AppImage` takes from the system as the deb does. wgpu's error says no more than its text.
fn not_opened(error: &eframe::Error) -> String {
    use eframe::egui_wgpu::WgpuError;

    match error {
        eframe::Error::Wgpu(WgpuError::CreateSurfaceError(_) | WgpuError::RequestAdapterError(_))
            if cfg!(target_os = "linux") =>
        {
            format!(
                "The window did not open: no graphics driver answered, neither Vulkan nor OpenGL \
                 ({error}). Install your graphics card's drivers, or Mesa's: mesa-vulkan-drivers \
                 and libegl-mesa0 on Debian and Ubuntu, mesa-vulkan-drivers and mesa-libEGL on \
                 Fedora."
            )
        }
        _ => format!("The window did not open: {error}"),
    }
}

/// The profile is open in another process: it reveals its window, or runs `action`.
fn hand_over(profile: &Path, action: Option<String>) -> ExitCode {
    let message = action.map_or(Message::Reveal, Message::Action);
    match instance::send(profile, &message) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: the running instance did not answer: {error}", brand::SLUG);
            ExitCode::FAILURE
        }
    }
}

fn run(locations: Locations, instance: Instance, update_failed: bool) -> eframe::Result {
    let restored = platform::window::read(&locations.window);
    let preferences = Preferences::read(&locations.profile.join(engine::layout::PREFERENCES));
    let language = ui::Settings::read(&preferences).locale.language();
    logging::tell_when_stopped(language, &locations.logs);
    let (inbox, waker, inputs) = ui::channel();
    let heard = inbox.clone();
    if let Err(error) = instance.serve(move |message| heard.post(ui::Input::Instance(message))) {
        log::warn!("Second launches will not be heard: {error}");
    }
    // ⚠️ Called with the event loop running: macOS makes no tray icon before.
    let startup = move || ui::Startup {
        desktop: desktop::start(&preferences, &inbox),
        paths: engine::Paths { profile: locations.profile },
        window_file: locations.window,
        geometry: restored,
        update_failed,
        reduced_motion: platform::motion::system_prefers_reduced(),
        preferences,
        inbox,
        waker,
        inputs,
    };

    eframe::run_native(
        METADATA.name,
        options(restored),
        #[cfg(not(feature = "e2e"))]
        Box::new(move |cc| {
            bring_within_reach(cc, restored);
            Ok(Box::new(ui::App::new(cc, startup())?))
        }),
        #[cfg(feature = "e2e")]
        Box::new(move |cc| {
            bring_within_reach(cc, restored);
            unpainted::attach(&cc.egui_ctx);
            let app = ui::App::new(cc, startup())?;
            pointer::attach(&cc.egui_ctx);
            Ok(Box::new(sight::Watched::new(app)))
        }),
    )
}

#[cfg(feature = "profiling")]
fn profiler() -> Option<puffin_http::Server> {
    puffin::set_scopes_on(true);
    puffin_http::Server::new("127.0.0.1:8585")
        .inspect_err(|error| log::warn!("The profiler did not start: {error}"))
        .ok()
}

/// Created hidden at the restored geometry, shown by the first frame. eframe's persistence is
/// off: it would write egui's state, text fields included, in clear on disk.
fn options(restored: Option<Geometry>) -> eframe::NativeOptions {
    let viewport = egui::ViewportBuilder::default()
        .with_title(METADATA.name)
        .with_app_id(brand::SLUG)
        .with_inner_size([1_100.0, 720.0])
        .with_min_inner_size([640.0, 480.0])
        .with_visible(false);
    let mut viewport = own_title_bar(viewport);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../icons/128x128.png")) {
        viewport = viewport.with_icon(icon);
    }
    if let Some(geometry) = restored {
        viewport = viewport
            .with_inner_size([geometry.width, geometry.height])
            .with_maximized(geometry.maximized);
        if !platform::window::is_native_wayland() {
            viewport = viewport.with_position([geometry.x, geometry.y]);
        }
    }

    eframe::NativeOptions {
        viewport,
        centered: restored.is_none(),
        persist_window: false,
        event_loop_builder: event_loop(),
        wgpu_options: renderer::options(),
        // ⚠️ A glyph the bundled fonts lack is looked for among the system's fonts, under egui's
        // lock: on a Windows runner the e2e flavour froze there over 20 s, in the documentation.
        system_font_fallback: !cfg!(feature = "e2e"),
        ..Default::default()
    }
}

/// The screen the window was left on may be gone: with its title bar on none, it could be neither
/// seen nor moved. It goes to the middle of the main one, while it is still hidden.
fn bring_within_reach(cc: &eframe::CreationContext<'_>, restored: Option<Geometry>) {
    let (Some(window), Some(restored)) = (cc.winit_window(), restored) else {
        return;
    };
    let screens: Vec<Screen> = window
        .available_monitors()
        .map(|monitor| {
            // The screens share one plane of pixels, but on macOS, where each has points of its own.
            let of = if cfg!(target_os = "macos") { monitor.scale_factor() } else { window.scale_factor() };
            let (at, size) = (monitor.position().to_logical(of), monitor.size().to_logical(of));
            Screen { x: at.x, y: at.y, width: size.width, height: size.height }
        })
        .collect();
    let main = window.primary_monitor().or_else(|| window.available_monitors().next());
    let Some(main) = main.filter(|_| !restored.is_within_reach(&screens)) else {
        return;
    };
    let middle = |room: u32, taken: u32| i32::try_from(room.saturating_sub(taken) / 2).unwrap_or_default();
    let (mut at, room, taken) = (main.position(), main.size(), window.outer_size());
    at.x += middle(room.width, taken.width);
    at.y += middle(room.height, taken.height);
    window.set_outer_position(at);
}

/// The application's bar is the title bar (`ui::titlebar`): no system's above it. macOS keeps
/// its three buttons, drawn over the bar's left end, the content under a transparent title bar.
#[cfg(target_os = "macos")]
fn own_title_bar(viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
    viewport
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
}

#[cfg(not(target_os = "macos"))]
fn own_title_bar(viewport: egui::ViewportBuilder) -> egui::ViewportBuilder {
    viewport.with_decorations(false)
}

/// D15: under native Wayland, winit 0.30 delivers no dropped file and cannot hide the window,
/// so X11 (`XWayland`) is taken whenever a display offers it.
#[cfg(target_os = "linux")]
fn event_loop() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11;

    std::env::var_os("DISPLAY")?;
    Some(Box::new(|builder| {
        builder.with_x11();
    }))
}

/// No menu bar of winit's: its « Quit » ends the process where it stands, with what is typed and
/// unsaved. ⌘Q is the application's own key.
#[cfg(target_os = "macos")]
fn event_loop() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::macos::EventLoopBuilderExtMacOS;

    Some(Box::new(|builder| {
        builder.with_default_menu(false);
    }))
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn event_loop() -> Option<eframe::EventLoopBuilderHook> {
    None
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn a_second_launch_hands_its_message_over_and_succeeds() {
        let profile = tempfile::tempdir().unwrap();
        let Ok(Claim::First(first)) = instance::claim(profile.path()) else {
            panic!("the profile was taken");
        };
        let (heard, hearing) = mpsc::channel();
        first.serve(move |message| heard.send(message).unwrap()).unwrap();

        assert_eq!(hand_over(profile.path(), None), ExitCode::SUCCESS);
        assert_eq!(hand_over(profile.path(), Some("palette".to_string())), ExitCode::SUCCESS);

        let wait = Duration::from_secs(10);
        assert_eq!(hearing.recv_timeout(wait).unwrap(), Message::Reveal);
        assert_eq!(hearing.recv_timeout(wait).unwrap(), Message::Action("palette".to_string()));
    }

    #[test]
    fn a_second_launch_with_nobody_to_answer_fails() {
        let profile = tempfile::tempdir().unwrap();

        assert_eq!(hand_over(profile.path(), None), ExitCode::FAILURE);
    }

    #[test]
    fn no_adapter_names_the_drivers_to_install_under_linux_alone() {
        let no_adapter = eframe::Error::Wgpu(eframe::egui_wgpu::WgpuError::RequestAdapterError(
            eframe::wgpu::RequestAdapterError::EnvNotSet,
        ));

        let said = not_opened(&no_adapter);

        assert_eq!(said.contains("neither Vulkan nor OpenGL"), cfg!(target_os = "linux"));
        assert_eq!(said.contains("mesa-vulkan-drivers"), cfg!(target_os = "linux"));
        assert!(!said.contains('\n'), "{said}");
    }

    #[test]
    fn another_renderer_error_is_said_as_it_is() {
        let no_format = eframe::Error::Wgpu(eframe::egui_wgpu::WgpuError::NoSurfaceFormatsAvailable);

        let said = not_opened(&no_format);

        assert!(said.starts_with("The window did not open: "), "{said}");
        assert!(!said.contains("Vulkan"), "{said}");
    }

    #[test]
    fn a_first_launch_opens_hidden_and_centred_at_the_default_size() {
        let options = options(None);

        assert_eq!(options.viewport.visible, Some(false));
        assert_eq!(options.viewport.inner_size, Some(egui::vec2(1_100.0, 720.0)));
        assert_eq!(options.viewport.min_inner_size, Some(egui::vec2(640.0, 480.0)));
        assert!(options.viewport.icon.is_some());
        assert!(options.centered);
        assert!(!options.persist_window);
    }

    #[test]
    fn a_later_launch_opens_where_the_window_was() {
        let options =
            options(Some(Geometry { x: 40.0, y: 30.0, width: 900.0, height: 600.0, maximized: true }));

        assert_eq!(options.viewport.visible, Some(false));
        assert_eq!(options.viewport.inner_size, Some(egui::vec2(900.0, 600.0)));
        assert_eq!(options.viewport.position, Some(egui::pos2(40.0, 30.0)));
        assert_eq!(options.viewport.maximized, Some(true));
        assert!(!options.centered);
    }
}
