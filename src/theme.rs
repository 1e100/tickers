//! Shared colours and type sizes. Colours follow the GNOME/Adwaita dark
//! palette so the window sits naturally next to GTK applications.

use gpui::*;

pub const WINDOW_BG: u32 = 0x242424;
pub const HEADER_BG: u32 = 0x303030;
pub const HEADER_BACKDROP_BG: u32 = 0x242424;
/// Raised surfaces: cards, table, popovers.
pub const SURFACE: u32 = 0x2e2e2e;
pub const SURFACE_HOVER: u32 = 0x353535;
pub const SURFACE_SELECTED: u32 = 0x3a3a3a;
/// Recessed chart well. Plotters fills with the same colour.
pub const CHART_BG: u32 = 0x1b1b1b;
pub const CHART_BG_RGB: (u8, u8, u8) = (0x1b, 0x1b, 0x1b);

pub const FG: u32 = 0xf5f5f5;
pub const DIM: u32 = 0xa6a6a6;
pub const FAINT: u32 = 0x7c7c7c;

pub const UP: (u8, u8, u8) = (0x2e, 0xc2, 0x7e);
pub const DOWN: (u8, u8, u8) = (0xf6, 0x61, 0x51);
pub const UP_TEXT: u32 = 0x57e389;
pub const DOWN_TEXT: u32 = 0xff7b6b;

pub const TEXT_SM: Pixels = px(14.);
pub const TEXT_MD: Pixels = px(16.);
pub const TEXT_LG: Pixels = px(19.);

pub const RADIUS_SM: Pixels = px(6.);
pub const RADIUS_MD: Pixels = px(8.);
pub const RADIUS_LG: Pixels = px(12.);

/// White with the given opacity; GTK's dark theme builds most of its
/// neutral fills and borders this way.
pub fn veil(alpha: f32) -> Hsla {
    hsla(0., 0., 1., alpha)
}

pub fn tuple(c: (u8, u8, u8), alpha: f32) -> Rgba {
    Rgba {
        r: c.0 as f32 / 255.,
        g: c.1 as f32 / 255.,
        b: c.2 as f32 / 255.,
        a: alpha,
    }
}

/// Foreground for a direction: positive, negative or flat.
pub fn direction_text(value: f64) -> Rgba {
    rgb(if value > 0. {
        UP_TEXT
    } else if value < 0. {
        DOWN_TEXT
    } else {
        DIM
    })
}

/// Tinted pill background for a direction.
pub fn direction_fill(value: f64) -> Rgba {
    if value > 0. {
        tuple(UP, 0.2)
    } else if value < 0. {
        tuple(DOWN, 0.2)
    } else {
        veil(0.1).into()
    }
}

/// GNOME accent colour (`org.gnome.desktop.interface accent-color`).
#[cfg(not(target_os = "macos"))]
pub fn accent_from_name(name: &str) -> u32 {
    match name {
        "teal" => 0x2190a4,
        "green" => 0x3a944a,
        "yellow" => 0xc88800,
        "orange" => 0xed5b00,
        "red" => 0xe62d42,
        "pink" => 0xd56199,
        "purple" => 0x9141ac,
        "slate" => 0x6f8396,
        _ => 0x3584e4,
    }
}

pub fn with_alpha(color: u32, alpha: f32) -> Rgba {
    Rgba {
        a: alpha,
        ..rgb(color)
    }
}
