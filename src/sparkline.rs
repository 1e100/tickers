use crate::plot::{fill_circle, fill_disc_minus_disc, fill_polygon, stroke_polyline};
use crate::theme::{DOWN, UP, tuple};
use gpui::*;

/// Paints a card's intraday line, green above the baseline and red below,
/// over a faint fill and a dotted baseline.
pub fn paint_sparkline(
    bounds: Bounds<Pixels>,
    window: &mut Window,
    points: &[f64],
    baseline: Option<f64>,
) {
    let values: Vec<f64> = points
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if values.len() < 2 || width <= 0. || height <= 0. {
        return;
    }

    let baseline = baseline.unwrap_or(values[0]);
    let (min_y, max_y) = values
        .iter()
        .fold((baseline, baseline), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let span = if max_y == min_y { 1.0 } else { max_y - min_y };
    // Leave room for the end dot.
    let dot = 3.;
    let top = dot as f64 + 1.0;
    let bottom = height as f64 - top;
    let plot_height = (bottom - top).max(1.0);
    let x_step = (width - dot) as f64 / (values.len() - 1) as f64;
    let at = |x: f64, value: f64| {
        bounds.origin
            + point(
                px(x as f32),
                px((bottom - (value - min_y) / span * plot_height) as f32),
            )
    };
    let x_of = |idx: usize| idx as f64 * x_step;

    let mut area = vec![at(0., baseline)];
    area.extend(values.iter().enumerate().map(|(i, &v)| at(x_of(i), v)));
    area.push(at(x_of(values.len() - 1), baseline));
    fill_polygon(window, &area, tuple(UP, 0.1).into());

    // Dotted baseline as pixel-aligned quads, which stay crisp.
    let baseline_y = at(0., baseline).y.round();
    let mut x = 0.;
    while x < width {
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(x), baseline_y),
                size(px(2f32.min(width - x)), px(1.)),
            ),
            hsla(0., 0., 1., 0.28),
        ));
        x += 5.;
    }

    let series: Vec<(f64, f64)> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| (x_of(i), v))
        .collect();
    let (up, down) = crate::chart::split_line_segments_at_baseline(&series, baseline);
    for (runs, c) in [(up, UP), (down, DOWN)] {
        for run in runs {
            let run: Vec<_> = run.into_iter().map(|(x, v)| at(x, v)).collect();
            stroke_polyline(window, &run, px(1.5), tuple(c, 1.).into());
        }
    }

    let last = values[values.len() - 1];
    let c = if last >= baseline { UP } else { DOWN };
    fill_circle(
        window,
        at(x_of(values.len() - 1), last),
        px(dot),
        tuple(c, 1.).into(),
    );
}

/// Crescent moon glyph marking extended-hours prices: a disc with an
/// offset disc cut out of it.
pub fn paint_extended_hours_icon(bounds: Bounds<Pixels>, window: &mut Window) {
    let r = bounds.size.width.min(bounds.size.height) / 2.;
    let at = |x: f32, y: f32| bounds.origin + point(r * x, r * y);
    fill_disc_minus_disc(
        window,
        (at(1., 1.), r * 0.9),
        (at(1.45, 0.6), r * 0.75),
        rgba(0xd1d9ffd9).into(),
    );
}

pub fn format_price(value: f64) -> String {
    if !value.is_finite() || value == 0.0 {
        return "--".to_string();
    }

    let sign = if value < 0.0 { "-" } else { "" };
    let formatted = format!("{:.2}", value.abs());
    let (whole, fraction) = formatted.split_once('.').unwrap_or((&formatted, "00"));
    format!("{sign}{}.{}", group_digits(whole), fraction)
}

pub fn format_percent(value: f64) -> String {
    if value >= 0.0 {
        format!("+{value:.2}%")
    } else {
        format!("{value:.2}%")
    }
}

fn group_digits(value: &str) -> String {
    let mut out = String::new();
    for (idx, ch) in value.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::{format_percent, format_price};

    #[test]
    fn formats_prices_with_digit_groups() {
        assert_eq!(format_price(0.0), "--");
        assert_eq!(format_price(f64::NAN), "--");
        assert_eq!(format_price(999.99), "999.99");
        assert_eq!(format_price(1234.5), "1,234.50");
        assert_eq!(format_price(-1234.5), "-1,234.50");
    }

    #[test]
    fn formats_percentages_with_explicit_sign() {
        assert_eq!(format_percent(1.25), "+1.25%");
        assert_eq!(format_percent(0.0), "+0.00%");
        assert_eq!(format_percent(-1.25), "-1.25%");
    }
}
