// Line colours as Cairo RGB components; match `theme::UP`/`theme::DOWN`.
const UP: (f64, f64, f64) = (
    0x2e as f64 / 255.0,
    0xc2 as f64 / 255.0,
    0x7e as f64 / 255.0,
);
const DOWN: (f64, f64, f64) = (
    0xf6 as f64 / 255.0,
    0x61 as f64 / 255.0,
    0x51 as f64 / 255.0,
);

pub fn draw_sparkline(
    ctx: &cairo::Context,
    width: i32,
    height: i32,
    points: &[f64],
    baseline: Option<f64>,
) {
    let values: Vec<f64> = points
        .iter()
        .copied()
        .filter(|value| value.is_finite())
        .collect();
    if values.len() < 2 || width <= 0 || height <= 0 {
        return;
    }

    let baseline = baseline.unwrap_or(values[0]);
    let min_y = values
        .iter()
        .copied()
        .fold(baseline, |min_y, value| min_y.min(value));
    let max_y = values
        .iter()
        .copied()
        .fold(baseline, |max_y, value| max_y.max(value));
    let span = if max_y == min_y { 1.0 } else { max_y - min_y };
    let top = 7.0;
    let bottom = height as f64 - 12.0;
    let plot_height = (bottom - top).max(1.0);
    // Leave room for the end dot.
    let x_step = (width as f64 - 3.0) / (values.len() - 1) as f64;
    let y_for = |value: f64| bottom - ((value - min_y) / span) * plot_height;
    let baseline_y = y_for(baseline);

    ctx.set_source_rgba(UP.0, UP.1, UP.2, 0.1);
    ctx.new_path();
    for (idx, value) in values.iter().enumerate() {
        let x = idx as f64 * x_step;
        let y = y_for(*value);
        if idx == 0 {
            ctx.move_to(x, baseline_y);
            ctx.line_to(x, y);
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.line_to(width as f64, baseline_y);
    ctx.close_path();
    ctx.fill().ok();

    ctx.save().ok();
    ctx.set_source_rgba(1.0, 1.0, 1.0, 0.28);
    ctx.set_line_width(1.0);
    ctx.set_dash(&[2.0, 3.0], 0.0);
    ctx.move_to(0.0, baseline_y);
    ctx.line_to(width as f64, baseline_y);
    ctx.stroke().ok();
    ctx.restore().ok();

    for idx in 1..values.len() {
        let previous = values[idx - 1];
        let current = values[idx];
        let x1 = (idx - 1) as f64 * x_step;
        let x2 = idx as f64 * x_step;
        let y1 = y_for(previous);
        let y2 = y_for(current);

        if previous >= baseline && current >= baseline {
            draw_line(ctx, x1, y1, x2, y2, UP.0, UP.1, UP.2);
            continue;
        }
        if previous < baseline && current < baseline {
            draw_line(ctx, x1, y1, x2, y2, DOWN.0, DOWN.1, DOWN.2);
            continue;
        }

        let ratio = (baseline - previous) / (current - previous);
        let cross_x = x1 + (x2 - x1) * ratio;
        let cross_y = y_for(baseline);
        let previous_color = if previous >= baseline { UP } else { DOWN };
        let current_color = if current >= baseline { UP } else { DOWN };
        draw_line(
            ctx,
            x1,
            y1,
            cross_x,
            cross_y,
            previous_color.0,
            previous_color.1,
            previous_color.2,
        );
        draw_line(
            ctx,
            cross_x,
            cross_y,
            x2,
            y2,
            current_color.0,
            current_color.1,
            current_color.2,
        );
    }

    let last = *values.last().unwrap_or(&baseline);
    if last >= baseline {
        ctx.set_source_rgb(UP.0, UP.1, UP.2);
    } else {
        ctx.set_source_rgb(DOWN.0, DOWN.1, DOWN.2);
    }
    ctx.arc(width as f64, y_for(last), 4.0, 0.0, std::f64::consts::TAU);
    ctx.fill().ok();
}

fn draw_line(ctx: &cairo::Context, x1: f64, y1: f64, x2: f64, y2: f64, r: f64, g: f64, b: f64) {
    ctx.set_source_rgb(r, g, b);
    ctx.set_line_width(1.5);
    ctx.set_line_cap(cairo::LineCap::Round);
    ctx.set_line_join(cairo::LineJoin::Round);
    ctx.move_to(x1, y1);
    ctx.line_to(x2, y2);
    ctx.stroke().ok();
}

/// Crescent moon glyph marking extended-hours prices.
pub fn draw_extended_hours_icon(ctx: &cairo::Context, width: i32, height: i32) {
    let r = width.min(height) as f64 / 2.0;
    ctx.save().ok();
    // Disc minus an offset disc.
    ctx.arc(r, r, r * 0.9, 0.0, std::f64::consts::TAU);
    ctx.clip();
    ctx.rectangle(0.0, 0.0, width as f64, height as f64);
    ctx.new_sub_path();
    ctx.arc(r * 1.45, r * 0.6, r * 0.75, 0.0, std::f64::consts::TAU);
    ctx.set_fill_rule(cairo::FillRule::EvenOdd);
    ctx.clip();
    ctx.set_source_rgba(0.82, 0.85, 1.0, 0.85);
    ctx.paint().ok();
    ctx.restore().ok();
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
