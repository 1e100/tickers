use gpui::{Bounds, Pixels, RenderImage, Window};
use image::{Frame, RgbaImage};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub fn rasterize(
    w: i32,
    h: i32,
    scale: f32,
    draw: impl FnOnce(&cairo::Context),
) -> anyhow::Result<Arc<RenderImage>> {
    let dw = (w as f32 * scale).round() as i32;
    let dh = (h as f32 * scale).round() as i32;
    anyhow::ensure!(dw > 0 && dh > 0, "empty drawing surface");
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, dw, dh)?;
    {
        let ctx = cairo::Context::new(&surface)?;
        ctx.scale(dw as f64 / w as f64, dh as f64 / h as f64);
        draw(&ctx);
        ctx.status()?;
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data()?;
    let mut pixels = Vec::with_capacity(dw as usize * dh as usize * 4);
    for row in data.chunks_exact(stride) {
        for pixel in row[..dw as usize * 4].chunks_exact(4) {
            let [b, g, r, a] = u32::from_ne_bytes(pixel.try_into()?).to_le_bytes();
            if a == 255 || a == 0 {
                pixels.extend_from_slice(&[b, g, r, a]);
            } else {
                let straight = |c: u8| ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
                pixels.extend_from_slice(&[straight(b), straight(g), straight(r), a]);
            }
        }
    }
    let frame = RgbaImage::from_raw(dw as u32, dh as u32, pixels).expect("packed image dimensions");
    Ok(Arc::new(RenderImage::new([Frame::new(frame)])))
}

/// How long the size must stay unchanged before a texture is re-rendered.
/// Until then the previous image is stretched, which keeps window resizing
/// smooth: rendering the chart at device resolution takes far longer than a
/// frame.
const SETTLE: Duration = Duration::from_millis(120);

type Key = (i32, i32, u32);

#[derive(Default)]
struct Slot {
    image: Option<(Key, Arc<RenderImage>)>,
    /// Size first seen while waiting for the layout to settle.
    pending: Option<(Key, Instant)>,
}

/// How long a replaced image is kept before its GPU memory is released.
///
/// `Window::drop_image` frees the atlas texture immediately, even if the frame
/// being built (or the one GNOME asks GPUI to show again) still draws it, and
/// the renderer then panics on the missing texture. Holding retired images
/// for a while makes freeing them safe.
const RETIRE_AFTER: Duration = Duration::from_secs(1);

thread_local! {
    static RETIRED: RefCell<Vec<(Instant, Arc<RenderImage>)>> = const { RefCell::new(Vec::new()) };
}

/// Releases retired images that no frame can still reference.
pub fn release_retired(window: &mut Window) {
    let now = Instant::now();
    let expired: Vec<_> = RETIRED.with_borrow_mut(|retired| {
        let (old, keep) = retired
            .drain(..)
            .partition(|(at, _)| now.duration_since(*at) >= RETIRE_AFTER);
        *retired = keep;
        old
    });
    for (_, image) in expired {
        let _ = window.drop_image(image);
    }
}

// Each slot belongs to one data revision and drawing (chart, card, or icon).
// Bounds and scale are only known once GPUI lays out the canvas.
#[derive(Default, Clone)]
pub struct Texture(Rc<RefCell<Slot>>);
impl Texture {
    pub fn clear(&self, window: &mut Window) {
        let mut slot = self.0.borrow_mut();
        slot.pending = None;
        if let Some((_, image)) = slot.image.take() {
            RETIRED.with_borrow_mut(|retired| retired.push((Instant::now(), image)));
        }
        drop(slot);
        release_retired(window);
    }
    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        draw: impl FnOnce(&cairo::Context, i32, i32, f64),
    ) {
        let w = f32::from(bounds.size.width).round() as i32;
        let h = f32::from(bounds.size.height).round() as i32;
        if w <= 0 || h <= 0 {
            return;
        }
        let scale = window.scale_factor();
        let key = (w, h, scale.to_bits());
        let current = self.0.borrow().image.as_ref().map(|(k, _)| *k);
        let resized = current.is_some_and(|old| old != key && old.2 == key.2);
        if resized {
            let now = Instant::now();
            let mut slot = self.0.borrow_mut();
            let since = match slot.pending {
                Some((k, t)) if k == key => t,
                _ => {
                    slot.pending = Some((key, now));
                    now
                }
            };
            if now.duration_since(since) < SETTLE {
                drop(slot);
                self.paint_current(bounds, window);
                // Come back to render once the size stops changing.
                window.request_animation_frame();
                return;
            }
        }
        if current != Some(key) {
            self.render(key, window, draw);
        }
        self.paint_current(bounds, window);
    }
    /// Renders once at a fixed logical size and scales into any bounds. For
    /// a shared texture drawn in several places: layout snapping can make
    /// those places differ by a pixel, which must not cause re-renders.
    pub fn paint_fixed(
        &self,
        bounds: Bounds<Pixels>,
        size: i32,
        window: &mut Window,
        draw: impl FnOnce(&cairo::Context, i32, i32, f64),
    ) {
        let key = (size, size, window.scale_factor().to_bits());
        if self.0.borrow().image.as_ref().map(|(k, _)| *k) != Some(key) {
            self.render(key, window, draw);
        }
        self.paint_current(bounds, window);
    }
    fn render(
        &self,
        key: Key,
        window: &mut Window,
        draw: impl FnOnce(&cairo::Context, i32, i32, f64),
    ) {
        self.clear(window);
        let (w, h, scale) = (key.0, key.1, f32::from_bits(key.2));
        match rasterize(w, h, scale, |ctx| draw(ctx, w, h, scale.into())) {
            Ok(image) => self.0.borrow_mut().image = Some((key, image)),
            Err(err) => eprintln!("Cannot render ticker image: {err}"),
        }
    }
    fn paint_current(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        if let Some((_, image)) = &self.0.borrow().image {
            let _ = window.paint_image(bounds, Default::default(), image.clone(), 0, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cairo_rows_are_straight_bgra_at_device_scale() {
        let image = rasterize(2, 2, 2., |ctx| {
            ctx.set_source_rgba(1., 0., 0., 0.5);
            ctx.rectangle(0., 0., 1., 1.);
            ctx.fill().unwrap();
            ctx.set_source_rgb(0., 1., 0.);
            ctx.rectangle(0., 1., 1., 1.);
            ctx.fill().unwrap();
        })
        .unwrap();
        let bytes = image.as_bytes(0).unwrap();
        assert_eq!(bytes.len(), 4 * 4 * 4);
        assert_eq!(&bytes[..4], &[0, 0, 255, 128]);
        assert_eq!(&bytes[8..12], &[0, 0, 0, 0]);
        assert_eq!(&bytes[32..36], &[0, 255, 0, 255]);
    }
}
