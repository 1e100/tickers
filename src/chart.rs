use super::data::*;
use plotters::prelude::*;
use plotters_cairo::CairoBackend;
const MARGIN: u32 = 8;

fn rgb_of(c: (u8, u8, u8)) -> RGBColor {
    RGBColor(c.0, c.1, c.2)
}
fn chart_bg() -> RGBColor {
    rgb_of(crate::theme::CHART_BG_RGB)
}
fn up() -> RGBColor {
    rgb_of(crate::theme::UP)
}
fn down() -> RGBColor {
    rgb_of(crate::theme::DOWN)
}
pub fn draw_plotters_chart(
    ctx: &cairo::Context,
    width: i32,
    height: i32,
    scale: f64,
    quote: &Quote,
    mode: ChartMode,
    hours_mode: ChartHoursMode,
) -> std::result::Result<(), String> {
    let backend = CairoBackend::new(ctx, (width.max(1) as u32, height.max(1) as u32))
        .map_err(|err| format!("{err:?}"))?;
    let root = backend.into_drawing_area();
    root.fill(&chart_bg()).map_err(|err| format!("{err:?}"))?;

    let metrics = ChartMetrics::new(scale);
    let Some(geometry) = Geometry::new(width, height, scale) else {
        return Ok(());
    };
    let (price_area, volume_area) = root.split_vertically(geometry.split);
    match mode {
        ChartMode::Line => draw_line_panel(&price_area, quote, metrics, hours_mode)?,
        ChartMode::Candles => draw_candle_panel(&price_area, quote, metrics, hours_mode)?,
    }
    draw_volume_panel(&volume_area, quote, metrics, hours_mode)?;
    root.present().map_err(|err| format!("{err:?}"))
}

#[derive(Clone, Copy)]
struct ChartMetrics {
    price_font: u32,
    volume_font: u32,
    x_label_area: u32,
    y_label_area: u32,
}

impl ChartMetrics {
    /// The Cairo context is already scaled from logical to device pixels
    /// (see `raster.rs`), so these sizes are logical and must not be
    /// multiplied by the display scale again.
    fn new(_scale: f64) -> Self {
        Self {
            price_font: 13,
            volume_font: 12,
            x_label_area: 28,
            y_label_area: 72,
        }
    }
}

fn draw_line_panel<DB: DrawingBackend>(
    area: &plotters::drawing::DrawingArea<DB, plotters::coord::Shift>,
    quote: &Quote,
    metrics: ChartMetrics,
    hours_mode: ChartHoursMode,
) -> std::result::Result<(), String> {
    let points = chart_points(quote, hours_mode);
    let baseline = line_baseline(quote);
    let (min_y, max_y) = padded_price_range(points, baseline);
    let xmax = points.len().saturating_sub(1) as f64;
    let close_points: Vec<(f64, f64)> = points
        .iter()
        .enumerate()
        .map(|(idx, point)| (idx as f64, point.close))
        .collect();
    let up_color = up();
    let down_color = down();

    let mut chart = ChartBuilder::on(area)
        .margin(MARGIN)
        .x_label_area_size(metrics.x_label_area)
        .y_label_area_size(metrics.y_label_area)
        .build_cartesian_2d(0.0..xmax, min_y..max_y)
        .map_err(|err| format!("{err:?}"))?;
    draw_regular_hours_background(&mut chart, quote, points, min_y, max_y)?;
    chart
        .configure_mesh()
        .bold_line_style(RGBColor(0x2e, 0x2e, 0x2e))
        .light_line_style(TRANSPARENT)
        .axis_style(RGBColor(0x3a, 0x3a, 0x3a))
        .label_style(
            ("sans-serif", metrics.price_font)
                .into_font()
                .color(&RGBColor(0x8e, 0x8e, 0x8e)),
        )
        .x_labels(4)
        .y_labels(5)
        .x_label_formatter(&|x| time_label(points, *x))
        .y_label_formatter(&|y| money(*y))
        .draw()
        .map_err(|err| format!("{err:?}"))?;

    if let Some(baseline) = baseline {
        chart
            .draw_series(DashedLineSeries::new(
                vec![(0.0, baseline), (xmax, baseline)],
                8,
                8,
                ShapeStyle::from(&RGBColor(0x70, 0x70, 0x70)).stroke_width(1),
            ))
            .map_err(|err| format!("{err:?}"))?;

        let (up_segments, down_segments) = split_line_segments_at_baseline(&close_points, baseline);
        chart
            .draw_series(up_segments.into_iter().map(|segment| {
                PathElement::new(segment, ShapeStyle::from(&up_color).stroke_width(2))
            }))
            .map_err(|err| format!("{err:?}"))?;
        chart
            .draw_series(down_segments.into_iter().map(|segment| {
                PathElement::new(segment, ShapeStyle::from(&down_color).stroke_width(2))
            }))
            .map_err(|err| format!("{err:?}"))?;
    } else {
        chart
            .draw_series(LineSeries::new(
                close_points,
                ShapeStyle::from(&up_color).stroke_width(2),
            ))
            .map_err(|err| format!("{err:?}"))?;
    }
    Ok(())
}

fn split_line_segments_at_baseline(
    points: &[(f64, f64)],
    baseline: f64,
) -> (Vec<Vec<(f64, f64)>>, Vec<Vec<(f64, f64)>>) {
    let mut up_segments = Vec::new();
    let mut down_segments = Vec::new();

    for window in points.windows(2) {
        let (x1, y1) = window[0];
        let (x2, y2) = window[1];
        if y1 >= baseline && y2 >= baseline {
            up_segments.push(vec![(x1, y1), (x2, y2)]);
            continue;
        }
        if y1 <= baseline && y2 <= baseline {
            down_segments.push(vec![(x1, y1), (x2, y2)]);
            continue;
        }

        let ratio = (baseline - y1) / (y2 - y1);
        let cross_x = x1 + ratio * (x2 - x1);
        let cross = (cross_x, baseline);
        if y1 >= baseline {
            up_segments.push(vec![(x1, y1), cross]);
            down_segments.push(vec![cross, (x2, y2)]);
        } else {
            down_segments.push(vec![(x1, y1), cross]);
            up_segments.push(vec![cross, (x2, y2)]);
        }
    }

    (up_segments, down_segments)
}

fn draw_regular_hours_background<DB: DrawingBackend>(
    chart: &mut ChartContext<
        '_,
        DB,
        Cartesian2d<plotters::coord::types::RangedCoordf64, plotters::coord::types::RangedCoordf64>,
    >,
    quote: &Quote,
    points: &[PricePoint],
    min_y: f64,
    max_y: f64,
) -> std::result::Result<(), String> {
    let Some((start, end)) = regular_session_x_bounds(quote, points) else {
        return Ok(());
    };

    chart
        .draw_series(std::iter::once(Rectangle::new(
            [(start, min_y), (end, max_y)],
            RGBColor(0x22, 0x22, 0x22).filled(),
        )))
        .map(|_| ())
        .map_err(|err| format!("{err:?}"))
}

fn regular_session_x_bounds(quote: &Quote, points: &[PricePoint]) -> Option<(f64, f64)> {
    let regular_start = quote.regular_start?;
    let regular_end = quote.regular_end?;
    if points.len() < 2 {
        return None;
    }

    let start = points
        .iter()
        .position(|point| point.time >= regular_start)
        .unwrap_or(0) as f64;
    let end = points
        .iter()
        .rposition(|point| point.time <= regular_end)
        .unwrap_or(points.len() - 1) as f64;

    (end > start).then_some((start, end))
}

fn draw_candle_panel<DB: DrawingBackend>(
    area: &plotters::drawing::DrawingArea<DB, plotters::coord::Shift>,
    quote: &Quote,
    metrics: ChartMetrics,
    hours_mode: ChartHoursMode,
) -> std::result::Result<(), String> {
    let points = chart_points(quote, hours_mode);
    let (min_y, max_y) = padded_price_range(points, (quote.open > 0.0).then_some(quote.open));
    let xmax = points.len().saturating_sub(1) as f64;
    let candle_width = if points.len() > 180 { 3 } else { 6 };
    let mut chart = ChartBuilder::on(area)
        .margin(MARGIN)
        .x_label_area_size(metrics.x_label_area)
        .y_label_area_size(metrics.y_label_area)
        .build_cartesian_2d(0.0..xmax, min_y..max_y)
        .map_err(|err| format!("{err:?}"))?;
    draw_regular_hours_background(&mut chart, quote, points, min_y, max_y)?;
    chart
        .configure_mesh()
        .bold_line_style(RGBColor(0x2e, 0x2e, 0x2e))
        .light_line_style(TRANSPARENT)
        .axis_style(RGBColor(0x3a, 0x3a, 0x3a))
        .label_style(
            ("sans-serif", metrics.price_font)
                .into_font()
                .color(&RGBColor(0x8e, 0x8e, 0x8e)),
        )
        .x_labels(4)
        .y_labels(5)
        .x_label_formatter(&|x| time_label(points, *x))
        .y_label_formatter(&|y| money(*y))
        .draw()
        .map_err(|err| format!("{err:?}"))?;
    chart
        .draw_series(points.iter().enumerate().map(|(idx, point)| {
            CandleStick::new(
                idx as f64,
                point.open,
                point.high,
                point.low,
                point.close,
                up().filled(),
                down().filled(),
                candle_width,
            )
        }))
        .map_err(|err| format!("{err:?}"))?;
    Ok(())
}

fn draw_volume_panel<DB: DrawingBackend>(
    area: &plotters::drawing::DrawingArea<DB, plotters::coord::Shift>,
    quote: &Quote,
    metrics: ChartMetrics,
    hours_mode: ChartHoursMode,
) -> std::result::Result<(), String> {
    let points = chart_points(quote, hours_mode);
    let max_volume = points.iter().map(|point| point.volume).max().unwrap_or(0);
    if max_volume <= 0 {
        area.fill(&chart_bg()).map_err(|err| format!("{err:?}"))?;
        return Ok(());
    }

    let xmax = points.len().saturating_sub(1) as f64;
    let mut chart = ChartBuilder::on(area)
        .margin(MARGIN)
        .x_label_area_size(0)
        .y_label_area_size(metrics.y_label_area)
        .build_cartesian_2d(0.0..xmax, 0.0..max_volume as f64)
        .map_err(|err| format!("{err:?}"))?;
    draw_regular_hours_background(&mut chart, quote, points, 0.0, max_volume as f64)?;
    chart
        .configure_mesh()
        .disable_x_mesh()
        .bold_line_style(RGBColor(0x2e, 0x2e, 0x2e))
        .light_line_style(TRANSPARENT)
        .axis_style(RGBColor(0x3a, 0x3a, 0x3a))
        .label_style(
            ("sans-serif", metrics.volume_font)
                .into_font()
                .color(&RGBColor(0x8e, 0x8e, 0x8e)),
        )
        .x_labels(0)
        .y_labels(2)
        .y_label_formatter(&|value| compact_int(*value as i64))
        .draw()
        .map_err(|err| format!("{err:?}"))?;
    chart
        .draw_series(points.iter().enumerate().map(|(idx, point)| {
            let color = if point.close >= point.open {
                up()
            } else {
                down()
            };
            Rectangle::new(
                [
                    ((idx as f64 - 0.42).max(0.0), 0.0),
                    ((idx as f64 + 0.42).min(xmax), point.volume as f64),
                ],
                color.mix(0.6).filled(),
            )
        }))
        .map_err(|err| format!("{err:?}"))?;
    Ok(())
}

#[derive(Clone, Copy)]
pub struct Geometry {
    pub left: f64,
    pub right: f64,
    pub split: u32,
    pub price_bottom: f64,
    pub bottom: f64,
}
impl Geometry {
    pub fn new(width: i32, height: i32, scale: f64) -> Option<Self> {
        let metrics = ChartMetrics::new(scale);
        let margin = MARGIN as i32;
        let left = (margin + metrics.y_label_area as i32) as f64;
        let right = (width - margin - 1) as f64;
        let split = ((height as f64 * 0.76).round() as i32)
            .max(160)
            .min(height - margin * 2 - 1);
        let price_bottom = (split - margin - metrics.x_label_area as i32 - 1) as f64;
        (right > left && price_bottom > margin as f64).then_some(Self {
            left,
            right,
            split: split as u32,
            price_bottom,
            bottom: (height - margin - 1) as f64,
        })
    }
    pub fn hover_index(self, x: f64, count: usize) -> Option<usize> {
        (count >= 2).then(|| {
            (((x.clamp(self.left, self.right) - self.left) / (self.right - self.left))
                * (count - 1) as f64)
                .round() as usize
        })
    }
    pub fn bar_x(self, index: usize, count: usize) -> f64 {
        self.left + (self.right - self.left) * index as f64 / (count - 1) as f64
    }
}
pub fn chart_tooltip_text(quote: &Quote, point: &PricePoint, panel: &str) -> String {
    let local_time = point.time.with_timezone(&chrono::Local).format("%H:%M");

    format!(
        "{}  {local_time}  {panel}\nO {}  H {}  L {}  C {}\nVolume {}",
        quote.symbol,
        money(point.open),
        money(point.high),
        money(point.low),
        money(point.close),
        compact_int(point.volume),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_test_matches_bar_center_after_resize() {
        for scale in [1., 1.5, 2.] {
            for (width, height) in [(580, 220), (800, 600), (1200, 900)] {
                let g = Geometry::new(width, height, scale).unwrap();
                assert_eq!(g.hover_index(-10., 9), Some(0));
                assert_eq!(g.hover_index(width as f64 + 1., 9), Some(8));
                for i in 0..9 {
                    assert_eq!(g.hover_index(g.bar_x(i, 9), 9), Some(i));
                }
                assert!(g.price_bottom < g.split as f64 && (g.split as f64) < g.bottom);
                assert_eq!(g.hover_index(g.left, 1), None);
            }
        }
        assert!(Geometry::new(300, 12, 1.).is_none());
        assert!(Geometry::new(20, 300, 2.).is_none());
    }
}
