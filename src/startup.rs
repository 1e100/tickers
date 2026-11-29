//! Tells the desktop that startup has finished.
//!
//! GNOME Shell launches apps with an activation token in
//! `XDG_ACTIVATION_TOKEN` (and `DESKTOP_STARTUP_ID`), even when the desktop
//! file says `StartupNotify=false`, and shows a busy pointer until the app
//! activates a window with that token or a timeout passes. GPUI never uses
//! the launch token, so do it here once the first frame is on screen.

use gpui::Window;

pub fn finish(window: &Window) {
    let token = std::env::var("XDG_ACTIVATION_TOKEN").ok();
    // Child processes must not inherit tokens meant for this launch.
    // SAFETY: called on the main thread before anything else reads the
    // environment concurrently.
    unsafe {
        std::env::remove_var("XDG_ACTIVATION_TOKEN");
        std::env::remove_var("DESKTOP_STARTUP_ID");
    }
    #[cfg(target_os = "linux")]
    if let Some(token) = token.filter(|t| !t.is_empty()) {
        if let Err(err) = wayland::activate(window, token) {
            eprintln!("tickers: could not complete startup notification: {err}");
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (window, token);
}

#[cfg(target_os = "linux")]
mod wayland {
    use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
    use wayland_client::{
        Connection, Dispatch, Proxy, QueueHandle,
        backend::{Backend, ObjectId},
        delegate_noop,
        globals::{GlobalListContents, registry_queue_init},
        protocol::{wl_registry, wl_surface::WlSurface},
    };
    use wayland_protocols::xdg::activation::v1::client::xdg_activation_v1::XdgActivationV1;

    struct State;
    delegate_noop!(State: ignore XdgActivationV1);
    impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
        fn event(
            _: &mut Self,
            _: &wl_registry::WlRegistry,
            _: wl_registry::Event,
            _: &GlobalListContents,
            _: &Connection,
            _: &QueueHandle<Self>,
        ) {
        }
    }

    pub fn activate(window: &gpui::Window, token: String) -> Result<(), String> {
        let display = match window.display_handle().map_err(|e| e.to_string())?.as_raw() {
            RawDisplayHandle::Wayland(handle) => handle.display,
            // Not on Wayland (e.g. X11): nothing to do here.
            _ => return Ok(()),
        };
        let surface = match HasWindowHandle::window_handle(window)
            .map_err(|e| e.to_string())?
            .as_raw()
        {
            RawWindowHandle::Wayland(handle) => handle.surface,
            _ => return Ok(()),
        };
        // SAFETY: GPUI owns this display and surface and keeps both alive for
        // as long as the window exists; they are only used within this call.
        let connection = Connection::from_backend(unsafe {
            Backend::from_foreign_display(display.as_ptr().cast())
        });
        let surface_id =
            unsafe { ObjectId::from_ptr(WlSurface::interface(), surface.as_ptr().cast()) }
                .map_err(|e| e.to_string())?;
        let surface = WlSurface::from_id(&connection, surface_id).map_err(|e| e.to_string())?;

        // A private queue keeps these objects' events away from GPUI's.
        let (globals, mut queue) =
            registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
        let activation: XdgActivationV1 = globals
            .bind(&queue.handle(), 1..=1, ())
            .map_err(|e| e.to_string())?;
        activation.activate(token, &surface);
        activation.destroy();
        queue.roundtrip(&mut State).map_err(|e| e.to_string())?;
        Ok(())
    }
}
