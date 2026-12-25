//! Vector drawing straight into a GPUI window: a Plotters backend for the
//! chart, plus the few primitives the sparklines and icons need.

use gpui::*;
use plotters_backend::{
    BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingBackend, DrawingErrorKind,
    text_anchor::{HPos, VPos},
};

/// Digit height relative to the font size. Plotters positions labels by
/// their ink box rather than by line box.
const CAP_HEIGHT: f32 = 0.72;

/// Corner radius of filled areas at least `ROUNDED_MIN` logical pixels in
/// both directions.
const AREA_RADIUS: Pixels = px(6.);
const ROUNDED_MIN: f32 = 24.;

/// Paints Plotters output into `bounds`. Coordinates are logical pixels
/// relative to the top-left corner; GPUI handles the display scale.
pub struct GpuiBackend<'a> {
    bounds: Bounds<Pixels>,
    font: Font,
    window: &'a mut Window,
    cx: &'a mut App,
}

impl<'a> GpuiBackend<'a> {
    pub fn new(bounds: Bounds<Pixels>, window: &'a mut Window, cx: &'a mut App) -> Self {
        Self {
            bounds,
            font: window.text_style().font(),
            window,
            cx,
        }
    }

    fn at(&self, (x, y): BackendCoord) -> Point<Pixels> {
        self.bounds.origin + point(px(x as f32), px(y as f32))
    }

    fn shape(&self, text: &str, size: f64, color: Hsla) -> ShapedLine {
        self.window.text_system().shape_line(
            text.to_owned().into(),
            px(size as f32),
            &[TextRun {
                len: text.len(),
                font: self.font.clone(),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            }],
            None,
        )
    }
}

#[derive(Debug)]
pub struct PaintError(String);
impl std::fmt::Display for PaintError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for PaintError {}

type Outcome = Result<(), DrawingErrorKind<PaintError>>;

fn color(c: BackendColor) -> Hsla {
    Rgba {
        r: c.rgb.0 as f32 / 255.,
        g: c.rgb.1 as f32 / 255.,
        b: c.rgb.2 as f32 / 255.,
        a: c.alpha as f32,
    }
    .into()
}

fn width<S: BackendStyle>(style: &S) -> f32 {
    style.stroke_width().max(1) as f32
}

impl DrawingBackend for GpuiBackend<'_> {
    type ErrorType = PaintError;

    fn get_size(&self) -> (u32, u32) {
        (
            f32::from(self.bounds.size.width).round().max(0.) as u32,
            f32::from(self.bounds.size.height).round().max(0.) as u32,
        )
    }
    fn ensure_prepared(&mut self) -> Outcome {
        Ok(())
    }
    fn present(&mut self) -> Outcome {
        Ok(())
    }

    fn draw_pixel(&mut self, point: BackendCoord, c: BackendColor) -> Outcome {
        let origin = self.at(point);
        self.window
            .paint_quad(fill(Bounds::new(origin, size(px(1.), px(1.))), color(c)));
        Ok(())
    }

    fn draw_line<S: BackendStyle>(
        &mut self,
        from: BackendCoord,
        to: BackendCoord,
        style: &S,
    ) -> Outcome {
        if style.color().alpha == 0. {
            return Ok(());
        }
        // Grid lines, axes and candle wicks: a pixel-aligned quad is crisper
        // than an antialiased path.
        if from.0 == to.0 || from.1 == to.1 {
            let w = width(style);
            let (x0, x1) = (from.0.min(to.0) as f32, from.0.max(to.0) as f32);
            let (y0, y1) = (from.1.min(to.1) as f32, from.1.max(to.1) as f32);
            let inset = ((w - 1.) / 2.).floor();
            let rect = if from.1 == to.1 {
                Bounds::new(point(px(x0), px(y0 - inset)), size(px(x1 - x0 + 1.), px(w)))
            } else {
                Bounds::new(point(px(x0 - inset), px(y0)), size(px(w), px(y1 - y0 + 1.)))
            };
            self.window
                .paint_quad(fill(rect + self.bounds.origin, color(style.color())));
            return Ok(());
        }
        let points = [self.at(from), self.at(to)];
        stroke_polyline(self.window, &points, px(width(style)), color(style.color()));
        Ok(())
    }

    fn draw_rect<S: BackendStyle>(
        &mut self,
        upper_left: BackendCoord,
        bottom_right: BackendCoord,
        style: &S,
        filled: bool,
    ) -> Outcome {
        if style.color().alpha == 0. {
            return Ok(());
        }
        let rect = Bounds::from_corners(self.at(upper_left), self.at(bottom_right));
        let c = color(style.color());
        self.window.paint_quad(if filled {
            // Plot areas (not candle bodies or volume bars) get rounded
            // corners that echo the rounded panel around the chart.
            let large = rect.size.width.min(rect.size.height) >= px(ROUNDED_MIN);
            fill(rect, c).corner_radii(if large { AREA_RADIUS } else { px(0.) })
        } else {
            outline(rect, c, BorderStyle::Solid)
        });
        Ok(())
    }

    fn draw_path<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        path: I,
        style: &S,
    ) -> Outcome {
        if style.color().alpha == 0. {
            return Ok(());
        }
        let path: Vec<_> = path.into_iter().collect();
        // Plotters draws grid lines as paths; keep those pixel-aligned.
        if path
            .windows(2)
            .all(|s| s[0].0 == s[1].0 || s[0].1 == s[1].1)
        {
            for segment in path.windows(2) {
                self.draw_line(segment[0], segment[1], style)?;
            }
            return Ok(());
        }
        let points: Vec<_> = path.into_iter().map(|p| self.at(p)).collect();
        stroke_polyline(self.window, &points, px(width(style)), color(style.color()));
        Ok(())
    }

    fn draw_circle<S: BackendStyle>(
        &mut self,
        center: BackendCoord,
        radius: u32,
        style: &S,
        filled: bool,
    ) -> Outcome {
        let r = px(radius as f32);
        let c = color(style.color());
        let rect = Bounds::new(self.at(center) - point(r, r), size(r * 2., r * 2.));
        self.window.paint_quad(quad(
            rect,
            r,
            if filled { c } else { transparent_black() },
            if filled { px(0.) } else { px(width(style)) },
            c,
            BorderStyle::Solid,
        ));
        Ok(())
    }

    fn fill_polygon<S: BackendStyle, I: IntoIterator<Item = BackendCoord>>(
        &mut self,
        vertices: I,
        style: &S,
    ) -> Outcome {
        let points: Vec<_> = vertices.into_iter().map(|p| self.at(p)).collect();
        fill_polygon(self.window, &points, color(style.color()));
        Ok(())
    }

    fn draw_text<T: BackendTextStyle>(
        &mut self,
        text: &str,
        style: &T,
        pos: BackendCoord,
    ) -> Outcome {
        let c = style.color();
        if c.alpha == 0. {
            return Ok(());
        }
        let line = self.shape(text, style.size(), color(c));
        let cap = style.size() as f32 * CAP_HEIGHT;
        let dx = match style.anchor().h_pos {
            HPos::Left => px(0.),
            HPos::Center => -line.width / 2.,
            HPos::Right => -line.width,
        };
        let baseline = match style.anchor().v_pos {
            VPos::Top => cap,
            VPos::Center => cap / 2.,
            VPos::Bottom => 0.,
        };
        // With a line box exactly ascent + descent tall, GPUI puts the
        // baseline `ascent` below the origin.
        let line_height = line.ascent + line.descent;
        let origin = self.at(pos) + point(dx, px(baseline) - line.ascent);
        line.paint(
            origin,
            line_height,
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        )
        .map_err(|err| DrawingErrorKind::DrawingError(PaintError(err.to_string())))
    }

    fn estimate_text_size<T: BackendTextStyle>(
        &self,
        text: &str,
        style: &T,
    ) -> Result<(u32, u32), DrawingErrorKind<PaintError>> {
        let line = self.shape(text, style.size(), color(style.color()));
        Ok((
            f32::from(line.width).ceil() as u32,
            (style.size() as f32 * CAP_HEIGHT).ceil() as u32,
        ))
    }
}

// Lines, fills and icons are drawn as columns one device pixel wide rather
// than with GPUI paths. GPUI draws each batch of paths through a full-window
// multisampled texture, which on a large window with integrated graphics
// costs around 10 ms a frame. Quads are cheap, and their antialiased edges
// smooth the vertical steps between columns.

/// A vertical span from `.0` to `.1` (logical pixels, top to bottom).
type Span = (f32, f32);

/// Paints spans collected per device-pixel column starting at column `first`.
fn paint_columns(window: &mut Window, first: i32, columns: Vec<Vec<Span>>, color: Hsla) {
    let scale = window.scale_factor();
    let paint = |window: &mut Window, from: i32, to: i32, (top, bottom): Span| {
        window.paint_quad(fill(
            Bounds::new(
                point(px(from as f32 / scale), px(top)),
                size(px((to - from) as f32 / scale), px(bottom - top)),
            ),
            color,
        ));
    };
    // Rectangles still open, with the column each started in. Neighbouring
    // columns with the same span (flat stretches of a line, for example)
    // share one quad.
    let mut open: Vec<(i32, Span)> = Vec::new();
    let end = first + columns.len() as i32;
    for (i, mut spans) in columns.into_iter().enumerate() {
        let column = first + i as i32;
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Spans of one colour may overlap; merge them so translucent
        // colours are not blended twice.
        let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
        for span in spans {
            match merged.last_mut() {
                Some(last) if span.0 <= last.1 => last.1 = last.1.max(span.1),
                _ => merged.push(span),
            }
        }
        let mut next = Vec::with_capacity(merged.len());
        for span in merged {
            let same =
                |(_, o): &(i32, Span)| (o.0 - span.0).abs() < 1e-3 && (o.1 - span.1).abs() < 1e-3;
            match open.iter().position(same) {
                Some(found) => next.push(open.swap_remove(found)),
                None => next.push((column, span)),
            }
        }
        for (start, span) in open.drain(..) {
            paint(window, start, column, span);
        }
        open = next;
    }
    for (start, span) in open {
        paint(window, start, end, span);
    }
}

/// Device-pixel columns covering logical x from `left` to `right`, with the
/// centre of each in logical pixels.
fn column_range(
    window: &Window,
    left: f32,
    right: f32,
) -> (i32, impl Iterator<Item = (usize, f32)>) {
    let scale = window.scale_factor();
    let first = (left * scale).floor() as i32;
    let last = (right * scale).ceil() as i32;
    let columns = (first..last).map(move |k| ((k - first) as usize, (k as f32 + 0.5) / scale));
    (first, columns)
}

/// Where the vertical line `x` crosses a segment from `a` to `b` thickened
/// to radius `r` with round ends.
fn capsule_span(a: Point<f32>, b: Point<f32>, r: f32, x: f32) -> Option<Span> {
    let mut span: Option<Span> = None;
    let mut add = |top: f32, bottom: f32| {
        if top <= bottom {
            span = Some(span.map_or((top, bottom), |(t, b)| (t.min(top), b.max(bottom))));
        }
    };
    for p in [a, b] {
        let dx = x - p.x;
        if dx.abs() <= r {
            let h = (r * r - dx * dx).sqrt();
            add(p.y - h, p.y + h);
        }
    }
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len > 0. {
        let (ux, uy) = (dx / len, dy / len);
        let along_x = x - a.x;
        // Within `r` of the centre line...
        let (mut top, mut bottom) = if ux.abs() > 1e-6 {
            let centre = a.y + uy * along_x / ux;
            let half = r / ux.abs();
            (centre - half, centre + half)
        } else if along_x.abs() <= r {
            (f32::NEG_INFINITY, f32::INFINITY)
        } else {
            (1., 0.)
        };
        // ...and between the two ends.
        if uy.abs() > 1e-6 {
            let y_at = |t: f32| a.y + (t - ux * along_x) / uy;
            let (p, q) = (y_at(0.), y_at(len));
            top = top.max(p.min(q));
            bottom = bottom.min(p.max(q));
        } else if !(0. ..=len).contains(&(ux * along_x)) {
            (top, bottom) = (1., 0.);
        }
        add(top, bottom);
    }
    span
}

fn f32_point(p: Point<Pixels>) -> Point<f32> {
    point(p.x.into(), p.y.into())
}

/// Strokes connected segments with round joins and caps.
pub fn stroke_polyline(window: &mut Window, points: &[Point<Pixels>], width: Pixels, color: Hsla) {
    if points.len() < 2 {
        return;
    }
    let points: Vec<_> = points.iter().copied().map(f32_point).collect();
    let r = f32::from(width) / 2.;
    let left = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min) - r;
    let right = points.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max) + r;
    let (first, _) = column_range(window, left, right);
    let mut columns: Vec<Vec<Span>> = Vec::new();
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let (segment_first, range) = column_range(window, a.x.min(b.x) - r, a.x.max(b.x) + r);
        let offset = (segment_first - first) as usize;
        for (i, x) in range {
            if let Some(span) = capsule_span(a, b, r, x) {
                let index = i + offset;
                if columns.len() <= index {
                    columns.resize_with(index + 1, Vec::new);
                }
                columns[index].push(span);
            }
        }
    }
    paint_columns(window, first, columns, color);
}

/// Fills a polygon (even-odd rule).
pub fn fill_polygon(window: &mut Window, points: &[Point<Pixels>], color: Hsla) {
    if points.len() < 3 {
        return;
    }
    let points: Vec<_> = points.iter().copied().map(f32_point).collect();
    let left = points.iter().map(|p| p.x).fold(f32::INFINITY, f32::min);
    let right = points.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max);
    let (first, range) = column_range(window, left, right);
    let mut columns = Vec::new();
    for (_, x) in range {
        let mut crossings: Vec<f32> = Vec::new();
        for (i, a) in points.iter().enumerate() {
            let b = points[(i + 1) % points.len()];
            // Half-open, so a vertex shared by two edges counts once.
            if (a.x <= x) != (b.x <= x) {
                crossings.push(a.y + (x - a.x) / (b.x - a.x) * (b.y - a.y));
            }
        }
        crossings.sort_by(f32::total_cmp);
        columns.push(
            crossings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| (c[0], c[1]))
                .collect(),
        );
    }
    paint_columns(window, first, columns, color);
}

/// Fills a disc with a second disc cut out of it.
pub fn fill_disc_minus_disc(
    window: &mut Window,
    (center, radius): (Point<Pixels>, Pixels),
    (cut_center, cut_radius): (Point<Pixels>, Pixels),
    color: Hsla,
) {
    let (c, r) = (f32_point(center), f32::from(radius));
    let (k, kr) = (f32_point(cut_center), f32::from(cut_radius));
    let (first, range) = column_range(window, c.x - r, c.x + r);
    let mut columns = Vec::new();
    for (_, x) in range {
        let chord = |c: Point<f32>, r: f32| {
            let dx = x - c.x;
            (dx.abs() < r).then(|| {
                let h = (r * r - dx * dx).sqrt();
                (c.y - h, c.y + h)
            })
        };
        let mut spans = Vec::new();
        if let Some((top, bottom)) = chord(c, r) {
            match chord(k, kr) {
                None => spans.push((top, bottom)),
                Some((cut_top, cut_bottom)) => {
                    if cut_top > top {
                        spans.push((top, cut_top.min(bottom)));
                    }
                    if cut_bottom < bottom {
                        spans.push((cut_bottom.max(top), bottom));
                    }
                }
            }
        }
        columns.push(spans);
    }
    paint_columns(window, first, columns, color);
}

pub fn fill_circle(window: &mut Window, center: Point<Pixels>, radius: Pixels, color: Hsla) {
    window.paint_quad(
        fill(
            Bounds::new(
                center - point(radius, radius),
                size(radius * 2., radius * 2.),
            ),
            color,
        )
        .corner_radii(radius),
    );
}

#[cfg(test)]
mod tests {
    use super::{capsule_span, point};

    #[test]
    fn capsule_spans_cover_the_thick_segment() {
        let (a, b) = (point(0., 0.), point(10., 10.));
        // On the centre line, the vertical extent is r·√2 either side.
        let (top, bottom) = capsule_span(a, b, 1., 5.).unwrap();
        assert!((top - (5. - 2f32.sqrt())).abs() < 1e-4);
        assert!((bottom - (5. + 2f32.sqrt())).abs() < 1e-4);
        // Past the ends only the round caps remain.
        assert_eq!(capsule_span(a, b, 1., -0.5).map(|s| s.0 < 0.), Some(true));
        assert_eq!(capsule_span(a, b, 1., -1.5), None);
        // Vertical segment: full height within the radius, nothing outside.
        let (top, bottom) = capsule_span(point(0., 0.), point(0., 10.), 1., 0.5).unwrap();
        assert!(top < 0. && bottom > 10.);
        assert_eq!(capsule_span(point(0., 0.), point(0., 10.), 1., 1.5), None);
    }
}
