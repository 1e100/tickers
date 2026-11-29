//! Vector drawing straight into a GPUI window: a Plotters backend for the
//! chart, plus the few primitives the sparklines and icons need.

use gpui::*;
use lyon_tessellation::{LineCap, LineJoin};
use plotters_backend::{
    BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingBackend, DrawingErrorKind,
    text_anchor::{HPos, VPos},
};

/// Digit height relative to the font size. Plotters positions labels by
/// their ink box rather than by line box.
const CAP_HEIGHT: f32 = 0.72;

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
            fill(rect, c)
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
        line.paint(origin, line_height, self.window, self.cx)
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

/// Strokes connected segments with round joins and caps.
pub fn stroke_polyline(window: &mut Window, points: &[Point<Pixels>], width: Pixels, color: Hsla) {
    let [first, rest @ ..] = points else {
        return;
    };
    if rest.is_empty() {
        return;
    }
    let options = StrokeOptions::default()
        .with_line_width(width.into())
        .with_line_join(LineJoin::Round)
        .with_line_cap(LineCap::Round);
    let mut path = PathBuilder::stroke(width).with_style(PathStyle::Stroke(options));
    path.move_to(*first);
    for p in rest {
        path.line_to(*p);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

pub fn fill_polygon(window: &mut Window, points: &[Point<Pixels>], color: Hsla) {
    if points.len() < 3 {
        return;
    }
    let mut path = PathBuilder::fill();
    path.add_polygon(points, true);
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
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
