//! Client-side window decorations that imitate a GTK 4 header bar.
//!
//! GNOME's compositor does not offer server-side decorations to Wayland
//! clients, so GPUI has to draw the title bar itself. The look here follows
//! the GTK 4 default/Yaru dark header bar: centred bold title, circular
//! window buttons with symbolic glyphs, rounded corners and a drop shadow.
//! Button placement, the UI font and text scaling come from GNOME settings.

use gpui::prelude::*;
use gpui::*;
#[cfg(not(target_os = "macos"))]
use std::process::Command;

/// Width of the transparent band around the window used for the shadow and
/// for resize handles.
const INSET: Pixels = px(12.);
const RADIUS: Pixels = px(12.);
const TITLE_HEIGHT: Pixels = px(46.);
use crate::theme::{FG, HEADER_BACKDROP_BG, HEADER_BG, WINDOW_BG};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Minimize,
    Maximize,
    Close,
}

/// Desktop settings read once at startup.
pub struct SystemLook {
    pub font_family: SharedString,
    /// Size of the default UI font in logical pixels, including text scaling.
    pub font_size: Pixels,
    pub left: Vec<Control>,
    pub right: Vec<Control>,
    pub accent: u32,
}
impl Global for SystemLook {}

#[cfg(not(target_os = "macos"))]
fn gsetting(schema: &str, key: &str) -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", schema, key])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(
        String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_matches('\'')
            .to_owned(),
    )
}

/// Splits a Pango font description such as `Ubuntu Sans 11` into family and
/// point size.
#[cfg(any(not(target_os = "macos"), test))]
fn parse_font(desc: &str) -> Option<(String, f32)> {
    let (family, size) = desc.trim().rsplit_once(' ')?;
    let size = size.parse::<f32>().ok().filter(|s| *s > 0.)?;
    let family = family.trim().trim_end_matches(',').trim();
    (!family.is_empty()).then(|| (family.to_owned(), size))
}

#[cfg(any(not(target_os = "macos"), test))]
fn parse_controls(side: &str) -> Vec<Control> {
    side.split(',')
        .filter_map(|name| match name.trim() {
            "minimize" => Some(Control::Minimize),
            "maximize" => Some(Control::Maximize),
            "close" => Some(Control::Close),
            _ => None,
        })
        .collect()
}

/// Parses `org.gnome.desktop.wm.preferences button-layout`, e.g.
/// `appmenu:minimize,maximize,close`.
#[cfg(any(not(target_os = "macos"), test))]
fn parse_layout(layout: &str) -> (Vec<Control>, Vec<Control>) {
    match layout.split_once(':') {
        Some((left, right)) => (parse_controls(left), parse_controls(right)),
        None => (parse_controls(layout), vec![]),
    }
}

impl SystemLook {
    #[cfg(target_os = "macos")]
    pub fn load() -> Self {
        Self {
            font_family: ".AppleSystemUIFont".into(),
            font_size: px(13.),
            left: vec![Control::Close, Control::Minimize, Control::Maximize],
            right: vec![],
            accent: 0x0a84ff,
        }
    }

    #[cfg(not(target_os = "macos"))]
    pub fn load() -> Self {
        let (family, points) = gsetting("org.gnome.desktop.interface", "font-name")
            .as_deref()
            .and_then(parse_font)
            .unwrap_or_else(|| ("sans-serif".into(), 11.));
        let scale = gsetting("org.gnome.desktop.interface", "text-scaling-factor")
            .and_then(|s| s.parse::<f32>().ok())
            .filter(|s| (0.5..=3.).contains(s))
            .unwrap_or(1.);
        let (left, right) = gsetting("org.gnome.desktop.wm.preferences", "button-layout")
            .map(|s| parse_layout(&s))
            .unwrap_or_else(|| parse_layout(":minimize,maximize,close"));
        let accent = gsetting("org.gnome.desktop.interface", "accent-color")
            .map(|s| crate::theme::accent_from_name(&s))
            .unwrap_or_else(|| crate::theme::accent_from_name("blue"));
        Self {
            accent,
            font_family: family.into(),
            font_size: px(points * 96. / 72. * scale),
            left,
            right,
        }
    }
}

/// Wraps the window contents in client-side decorations when the platform
/// asks for them. With server decorations this just paints the background.
pub fn window_frame(
    window: &mut Window,
    look: &SystemLook,
    title: &'static str,
    body: impl IntoElement,
    overlay: Option<AnyElement>,
) -> Div {
    let outer = div()
        .relative()
        .size_full()
        .font_family(look.font_family.clone())
        .text_color(rgb(FG));
    let Decorations::Client { tiling } = window.window_decorations() else {
        return outer.bg(rgb(WINDOW_BG)).child(body).children(overlay);
    };
    if window.is_fullscreen() {
        window.set_client_inset(px(0.));
        return outer.bg(rgb(WINDOW_BG)).child(body).children(overlay);
    }
    window.set_client_inset(INSET);
    let active = window.is_window_active();
    let round = |a: bool, b: bool| if a || b { px(0.) } else { RADIUS };
    let corners = Corners {
        top_left: round(tiling.top, tiling.left),
        top_right: round(tiling.top, tiling.right),
        bottom_left: round(tiling.bottom, tiling.left),
        bottom_right: round(tiling.bottom, tiling.right),
    };
    let inner = div()
        .flex()
        .flex_col()
        .size_full()
        .bg(rgb(WINDOW_BG))
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
        .border_color(rgba(0x0000_0080))
        .when(!tiling.top, |d| d.border_t_1())
        .when(!tiling.bottom, |d| d.border_b_1())
        .when(!tiling.left, |d| d.border_l_1())
        .when(!tiling.right, |d| d.border_r_1())
        .when(!tiling.is_tiled(), |d| {
            d.shadow(vec![BoxShadow {
                inset: false,
                color: hsla(0., 0., 0., if active { 0.5 } else { 0.3 }),
                offset: point(px(0.), px(2.)),
                blur_radius: px(8.),
                spread_radius: px(0.),
            }])
        })
        .child(title_bar(window, look, title, corners))
        .child(div().flex().flex_col().flex_1().min_h_0().child(body));
    outer
        .when(!tiling.top, |d| d.pt(INSET))
        .when(!tiling.bottom, |d| d.pb(INSET))
        .when(!tiling.left, |d| d.pl(INSET))
        .when(!tiling.right, |d| d.pr(INSET))
        .child(inner)
        .children(resize_handles(tiling))
        .children(overlay)
}

fn title_bar(
    window: &Window,
    look: &SystemLook,
    title: &'static str,
    corners: Corners<Pixels>,
) -> Stateful<Div> {
    let controls = window.window_controls();
    let maximized = window.is_maximized();
    let active = window.is_window_active();
    let available = |c: &Control| match c {
        Control::Minimize => controls.minimize,
        Control::Maximize => controls.maximize,
        Control::Close => true,
    };
    let group = |list: &[Control]| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.))
            .px(px(10.))
            .h_full()
            .children(
                list.iter()
                    .filter(|c| available(c))
                    .map(|&c| title_button(c, maximized, active)),
            )
    };
    div()
        .id("titlebar")
        .relative()
        .flex()
        .flex_row()
        .items_center()
        .flex_shrink_0()
        .h(TITLE_HEIGHT)
        .bg(rgb(if active {
            HEADER_BG
        } else {
            HEADER_BACKDROP_BG
        }))
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .border_b_1()
        .border_color(rgb(0x1c1c1c))
        .on_mouse_down(MouseButton::Left, move |e, w, _| {
            if e.click_count == 2 {
                if controls.maximize {
                    w.zoom_window()
                }
            } else {
                w.start_window_move()
            }
        })
        .when(controls.window_menu, |d| {
            d.on_mouse_down(MouseButton::Right, |e, w, _| w.show_window_menu(e.position))
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(120.))
                .child(
                    div()
                        .truncate()
                        .text_size(look.font_size)
                        .font_weight(FontWeight::BOLD)
                        .when(!active, |d| d.opacity(0.5))
                        .child(title),
                ),
        )
        .child(group(&look.left))
        .child(div().flex_1())
        .child(group(&look.right))
}

fn title_button(control: Control, maximized: bool, active: bool) -> Stateful<Div> {
    let (id, tip) = match control {
        Control::Minimize => ("title-minimize", "Minimize"),
        Control::Maximize if maximized => ("title-maximize", "Restore"),
        Control::Maximize => ("title-maximize", "Maximize"),
        Control::Close => ("title-close", "Close"),
    };
    let alpha = |a: f32| hsla(0., 0., 1., a);
    div()
        .id(id)
        .size(px(24.))
        .flex_shrink_0()
        .rounded_full()
        .bg(alpha(0.1))
        .hover(move |d| d.bg(alpha(0.15)))
        .active(move |d| d.bg(alpha(0.3)))
        .when(!active, |d| d.opacity(0.5))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip)).into())
        // Keep the title bar's drag handler from seeing button presses.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, w, _| match control {
            Control::Minimize => w.minimize_window(),
            Control::Maximize => w.zoom_window(),
            Control::Close => w.remove_window(),
        })
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, w, _| paint_glyph(control, maximized, b, w),
            )
            .size_full(),
        )
}

struct Tip(&'static str);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x3a3a3a))
            .text_color(rgb(FG))
            .text_size(crate::theme::TEXT_SM)
            .px_2()
            .py_1()
            .rounded(crate::theme::RADIUS_SM)
            .shadow_md()
            .child(self.0)
    }
}

/// Paints the 16 px symbolic glyph centred in the 24 px button.
fn paint_glyph(control: Control, maximized: bool, b: Bounds<Pixels>, w: &mut Window) {
    let color = rgb(FG);
    let c = b.center();
    let at = |x: f32, y: f32| point(c.x + px(x), c.y + px(y));
    let outline = |w: &mut Window, x: f32, y: f32, size: f32| {
        w.paint_quad(quad(
            Bounds::new(at(x, y), gpui::size(px(size), px(size))),
            px(1.5),
            transparent_black(),
            px(1.5),
            color,
            BorderStyle::Solid,
        ));
    };
    match control {
        Control::Minimize => w.paint_quad(fill(
            Bounds::new(at(-4., 2.5), size(px(8.), px(1.5))),
            color,
        )),
        Control::Maximize if maximized => {
            // Back window: only the parts not hidden by the front one.
            w.paint_quad(fill(
                Bounds::new(at(-2., -5.), size(px(7.), px(1.5))),
                color,
            ));
            w.paint_quad(fill(
                Bounds::new(at(3.5, -5.), size(px(1.5), px(7.))),
                color,
            ));
            outline(w, -5., -2., 7.);
        }
        Control::Maximize => outline(w, -4., -4., 8.),
        Control::Close => {
            let color = color.into();
            crate::plot::stroke_polyline(w, &[at(-4., -4.), at(4., 4.)], px(1.5), color);
            crate::plot::stroke_polyline(w, &[at(4., -4.), at(-4., 4.)], px(1.5), color);
        }
    }
}

fn resize_handles(tiling: Tiling) -> impl Iterator<Item = Div> {
    use ResizeEdge::*;
    let corner = INSET + RADIUS;
    // Edges first so the corner handles, painted later, win where they overlap.
    [
        (Top, !tiling.top),
        (Bottom, !tiling.bottom),
        (Left, !tiling.left),
        (Right, !tiling.right),
        (TopLeft, !tiling.top && !tiling.left),
        (TopRight, !tiling.top && !tiling.right),
        (BottomLeft, !tiling.bottom && !tiling.left),
        (BottomRight, !tiling.bottom && !tiling.right),
    ]
    .into_iter()
    .filter(|(_, enabled)| *enabled)
    .map(move |(edge, _)| {
        let h = div()
            .absolute()
            .on_mouse_down(MouseButton::Left, move |_, w, cx| {
                cx.stop_propagation();
                w.start_window_resize(edge);
            });
        match edge {
            Top => h
                .top_0()
                .left_0()
                .w_full()
                .h(INSET)
                .cursor(CursorStyle::ResizeUpDown),
            Bottom => h
                .bottom_0()
                .left_0()
                .w_full()
                .h(INSET)
                .cursor(CursorStyle::ResizeUpDown),
            Left => h
                .left_0()
                .top_0()
                .h_full()
                .w(INSET)
                .cursor(CursorStyle::ResizeLeftRight),
            Right => h
                .right_0()
                .top_0()
                .h_full()
                .w(INSET)
                .cursor(CursorStyle::ResizeLeftRight),
            TopLeft => h
                .top_0()
                .left_0()
                .size(corner)
                .cursor(CursorStyle::ResizeUpLeftDownRight),
            BottomRight => h
                .bottom_0()
                .right_0()
                .size(corner)
                .cursor(CursorStyle::ResizeUpLeftDownRight),
            TopRight => h
                .top_0()
                .right_0()
                .size(corner)
                .cursor(CursorStyle::ResizeUpRightDownLeft),
            BottomLeft => h
                .bottom_0()
                .left_0()
                .size(corner)
                .cursor(CursorStyle::ResizeUpRightDownLeft),
        }
        .occlude()
    })
}

#[cfg(test)]
mod tests {
    // Not `super::*`: that would import gpui's `test` macro over std's.
    use super::{Control, parse_font, parse_layout};

    #[test]
    fn parses_gnome_settings() {
        assert_eq!(
            parse_font("Ubuntu Sans 11"),
            Some(("Ubuntu Sans".into(), 11.))
        );
        assert_eq!(parse_font("Cantarell"), None);
        assert_eq!(
            parse_layout("appmenu:minimize,maximize,close"),
            (
                vec![],
                vec![Control::Minimize, Control::Maximize, Control::Close]
            )
        );
        assert_eq!(
            parse_layout("close,minimize:"),
            (vec![Control::Close, Control::Minimize], vec![])
        );
    }
}
