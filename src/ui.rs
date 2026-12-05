use super::*;
use crate::theme::*;
use gpui::prelude::*;
use sparkline::{format_percent, format_price};

fn column() -> Div {
    div().flex().flex_col()
}
fn row() -> Div {
    div().flex().flex_row().items_center()
}

#[derive(Clone, Copy, PartialEq)]
enum ButtonKind {
    Normal,
    Suggested,
}

/// GTK-style push button: a flat translucent fill, or the accent colour for
/// the suggested action.
fn button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    kind: ButtonKind,
    accent: u32,
) -> Stateful<Div> {
    let suggested = kind == ButtonKind::Suggested;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(38.))
        .px(px(16.))
        .rounded(RADIUS_MD)
        .border_2()
        .border_color(transparent_black())
        .font_weight(FontWeight::SEMIBOLD)
        .when(suggested, |d| d.bg(rgb(accent)).text_color(white()))
        .when(!suggested, |d| d.bg(veil(0.1)))
        .child(label)
        .when(enabled, |d| {
            d.tab_index(0)
                .cursor_pointer()
                .focus(move |d| d.border_color(with_alpha(accent, 0.7)))
                .when(suggested, |d| {
                    d.hover(move |d| d.bg(with_alpha(accent, 0.88)))
                        .active(move |d| d.bg(with_alpha(accent, 0.75)))
                })
                .when(!suggested, |d| {
                    d.hover(|d| d.bg(veil(0.15))).active(|d| d.bg(veil(0.25)))
                })
        })
        .when(!enabled, |d| d.opacity(0.4))
}

/// Container for a row of mutually exclusive toggles (GTK "linked" buttons).
fn segmented() -> Div {
    row()
        .flex_shrink_0()
        .gap(px(2.))
        .p(px(3.))
        .rounded(RADIUS_MD)
        .bg(veil(0.06))
}
fn segment(id: &'static str, label: &'static str, active: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .h(px(30.))
        .px(px(14.))
        .rounded(RADIUS_SM)
        .text_size(TEXT_SM)
        .cursor_pointer()
        .child(label)
        .when(active, |d| {
            d.bg(veil(0.14))
                .text_color(rgb(FG))
                .font_weight(FontWeight::SEMIBOLD)
        })
        .when(!active, |d| {
            d.text_color(rgb(DIM))
                .hover(|d| d.bg(veil(0.05)).text_color(rgb(FG)))
        })
}

fn text_color(style: Option<&str>) -> Rgba {
    match style {
        Some("price-up") => rgb(UP_TEXT),
        Some("price-down") => rgb(DOWN_TEXT),
        _ => rgb(FG),
    }
}

fn moon(size: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, _, w, _| sparkline::paint_extended_hours_icon(b, w),
    )
    .size(size)
    .flex_shrink_0()
}

struct Tip(String);
impl Render for Tip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(rgb(0x3a3a3a))
            .text_color(rgb(FG))
            .text_size(TEXT_SM)
            .px_2()
            .py_1()
            .rounded(RADIUS_SM)
            .shadow_md()
            .child(self.0.clone())
    }
}

impl Viewer {
    fn accent(&self, cx: &App) -> u32 {
        cx.global::<chrome::SystemLook>().accent
    }
    fn item(&self, index: usize, cx: &Context<Self>) -> Stateful<Div> {
        let q = &self.quotes[index];
        div()
            .id(("quote", index))
            .tab_index(0)
            .cursor_pointer()
            .on_click(cx.listener(move |v, _, window, cx| {
                v.focus.focus(window);
                v.select(index, cx)
            }))
            .when(can_trade_at_fidelity(q), |el| {
                let symbol = q.symbol.clone();
                el.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |v, e: &MouseDownEvent, _, cx| {
                        v.menu = Some((e.position, symbol.clone()));
                        cx.notify();
                    }),
                )
            })
    }
    fn card(&self, index: usize, cx: &Context<Self>) -> impl IntoElement {
        let q = self.quotes[index].clone();
        let spark: Vec<f64> = chart_points(&q, ChartHoursMode::MarketSession)
            .iter()
            .map(|p| p.close)
            .collect();
        let spark_baseline = line_baseline(&q);
        let selected = index == self.selected;
        let accent = self.accent(cx);
        let tooltip = format!(
            "{} {} {} {}",
            q.symbol,
            q.exchange,
            format_price(q.regular_market_price),
            format_percent(q.regular_market_percent)
        );
        let mut metrics = column()
            .items_end()
            .flex_shrink_0()
            .gap(px(2.))
            .child(
                div()
                    .text_size(TEXT_LG)
                    .line_height(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format_price(q.regular_market_price)),
            )
            .child(
                div()
                    .bg(direction_fill(q.regular_market_percent))
                    .text_color(direction_text(q.regular_market_percent))
                    .rounded(RADIUS_SM)
                    .text_size(TEXT_SM)
                    .line_height(px(18.))
                    .px(px(6.))
                    .font_weight(FontWeight::BOLD)
                    .child(format_percent(q.regular_market_percent)),
            );
        if has_post_market_quote(&q) {
            let pct = q
                .post_market_percent
                .unwrap_or(q.post_market_change.unwrap_or_default());
            metrics = metrics.child(
                row()
                    .gap(px(5.))
                    .text_size(TEXT_SM)
                    .line_height(px(18.))
                    .text_color(direction_text(pct))
                    .child(moon(px(13.)))
                    .child(format_percent(pct)),
            );
        }
        self.item(index, cx)
            .flex()
            .items_center()
            .gap(px(10.))
            .flex_1()
            .min_w_0()
            // Three metric rows (22 + 18 + 18 + gaps) plus padding and border,
            // so cards without an after-hours row keep the same height.
            .min_h(px(78.))
            .overflow_hidden()
            .px(px(12.))
            .py(px(6.))
            .rounded(RADIUS_LG)
            .border_2()
            .border_color(if selected {
                with_alpha(accent, 0.85)
            } else {
                transparent_black().into()
            })
            .bg(rgb(if selected { SURFACE_SELECTED } else { SURFACE }))
            .when(!selected, |d| d.hover(|d| d.bg(rgb(SURFACE_HOVER))))
            .focus(move |d| d.border_color(with_alpha(accent, 0.5)))
            .tooltip(move |_, cx| cx.new(|_| Tip(tooltip.clone())).into())
            .child(
                column()
                    .min_w_0()
                    .w(relative(0.34))
                    .flex_shrink_0()
                    .overflow_hidden()
                    .gap(px(1.))
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_LG)
                            .line_height(px(22.))
                            .font_weight(FontWeight::BOLD)
                            .child(q.symbol.clone()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(TEXT_SM)
                            .line_height(px(18.))
                            .text_color(rgb(DIM))
                            .child(q.exchange.clone()),
                    ),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, w, _| sparkline::paint_sparkline(b, w, &spark, spark_baseline),
                )
                .flex_1()
                .min_w_0()
                .h(px(40.)),
            )
            .child(metrics)
    }
    fn grabber(&self, col: Option<usize>, cx: &Context<Self>) -> Div {
        let accent = self.accent(cx);
        let divider = col.is_none();
        div()
            .h_full()
            .w(px(if divider { 14. } else { 9. }))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .cursor(CursorStyle::ResizeColumn)
            .child(
                div()
                    .w(px(if divider { 2. } else { 1. }))
                    .h_full()
                    .when(!divider, |d| d.my(px(8.)).bg(veil(0.1))),
            )
            .hover(move |d| d.bg(with_alpha(accent, 0.25)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, e: &MouseDownEvent, window, cx| {
                    let width = col
                        .map(|i| v.columns[i])
                        .unwrap_or_else(|| v.visible_divider(window));
                    v.drag = Some((col, e.position.x.into(), width));
                    cx.notify();
                }),
            )
    }
    fn visible_divider(&self, w: &Window) -> f32 {
        self.divider
            .min((f32::from(w.viewport_size().width) - 80.).max(0.))
    }
    fn table(&self, cx: &Context<Self>) -> impl IntoElement {
        let accent = self.accent(cx);
        let total = self.columns.iter().sum::<f32>();
        let mut header = row()
            .w(px(total))
            .h(px(38.))
            .border_b_1()
            .border_color(veil(0.08))
            .text_size(TEXT_SM)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(DIM));
        for (i, title) in ["Symbol", "Price", "Change", "Day Range", "Volume"]
            .into_iter()
            .enumerate()
        {
            header = header.child(
                row()
                    .h_full()
                    .w(px(self.columns[i]))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .pl(px(12.))
                            .when(i != 0, |d| d.text_right())
                            .child(title),
                    )
                    .child(self.grabber(Some(i), cx)),
            );
        }
        let mut content = column()
            .id("table-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.table_scroll);
        content.style().restrict_scroll_to_axis = Some(true);
        for (i, q) in self.quotes.iter().enumerate() {
            let error = q.error.is_some();
            let values = [
                q.symbol.clone(),
                if error {
                    "--".into()
                } else {
                    price_with_currency(q)
                },
                if error {
                    "--".into()
                } else {
                    format_percent(q.regular_market_percent)
                },
                q.error
                    .clone()
                    .unwrap_or_else(|| format!("{} – {}", money(q.day_low), money(q.day_high))),
                if error {
                    "--".into()
                } else {
                    compact_int(q.volume)
                },
            ];
            let selected = i == self.selected;
            let mut cells = self
                .item(i, cx)
                .flex_shrink_0()
                .flex()
                .items_center()
                .w(px(total))
                .h(px(40.))
                .border_b_1()
                .border_color(veil(0.05))
                .when(selected, |d| d.bg(with_alpha(accent, 0.2)))
                .when(!selected, |d| d.hover(|d| d.bg(veil(0.04))))
                .focus(move |d| d.bg(with_alpha(accent, 0.12)));
            for (j, value) in values.into_iter().enumerate() {
                let style = match j {
                    1 if !error => price_css_class(q.regular_market_price, q.open),
                    2 if !error => percent_css_class(q.regular_market_percent),
                    _ => None,
                };
                cells = cells.child(
                    div()
                        .w(px(self.columns[j]))
                        .px(px(12.))
                        .truncate()
                        .text_color(if j == 3 && error {
                            rgb(DIM)
                        } else {
                            text_color(style)
                        })
                        .when(j != 0, |d| d.text_right())
                        .when(j == 0, |d| d.font_weight(FontWeight::BOLD))
                        .child(value),
                );
            }
            content = content.child(cells);
        }
        div()
            .id("table-horizontal")
            .flex()
            .flex_1()
            .min_h_0()
            .rounded(RADIUS_LG)
            .bg(rgb(SURFACE))
            .overflow_x_scroll()
            .track_scroll(&self.table_horizontal)
            .child(
                column()
                    .w(px(total))
                    .flex_shrink_0()
                    .h_full()
                    .child(header.flex_shrink_0())
                    .child(content),
            )
    }
    /// Selected symbol and chart display toggles above the chart.
    fn summary(&self, cx: &Context<Self>) -> impl IntoElement {
        let mode = self.mode;
        let hours = self.hours;
        let mut controls = row().gap(px(8.)).flex_shrink_0();
        let mut modes = segmented();
        for (id, m) in [
            ("mode-line", ChartMode::Line),
            ("mode-candles", ChartMode::Candles),
        ] {
            modes = modes.child(segment(id, m.label(), mode == m).on_click(cx.listener(
                move |v, _, _, cx| {
                    if v.mode != m {
                        v.mode = m;
                        v.clear_hover();
                        cx.notify();
                    }
                },
            )));
        }
        let mut sessions = segmented();
        for (id, label, h) in [
            ("hours-session", "Session", ChartHoursMode::MarketSession),
            ("hours-full", "Full day", ChartHoursMode::FullDay),
        ] {
            sessions = sessions.child(segment(id, label, hours == h).on_click(cx.listener(
                move |v, _, _, cx| {
                    if v.hours != h {
                        v.hours = h;
                        v.clear_hover();
                        cx.notify();
                    }
                },
            )));
        }
        let mut ranges = segmented();
        for range in ChartRange::ALL {
            ranges = ranges.child(
                segment(range.label(), range.label(), self.range == range).on_click(cx.listener(
                    move |v, _, _, cx| {
                        if v.range != range {
                            v.range = range;
                            v.clear_hover();
                            v.refresh_history(cx);
                            cx.notify();
                        }
                    },
                )),
            );
        }

        controls = controls
            .child(ranges)
            .child(modes)
            .when(self.range == ChartRange::Day, |d| d.child(sessions));

        let mut identity = row().gap(px(10.)).min_w_0();
        if let Some(q) = self.quotes.get(self.selected) {
            identity = identity
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(TEXT_LG)
                        .font_weight(FontWeight::BOLD)
                        .child(q.symbol.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_color(rgb(DIM))
                        .child(q.exchange.clone()),
                );
        }
        row()
            .flex_shrink_0()
            .justify_between()
            .gap(px(16.))
            .child(identity)
            .child(controls)
    }
    /// Label/value list for the selected symbol, under the watchlist.
    fn details(&self) -> Option<impl IntoElement> {
        let q = self.quotes.get(self.selected)?;
        // Chart and Hours are shown as toggles above the chart instead.
        let rows: Vec<_> = detail_rows(q, self.mode, self.hours)
            .into_iter()
            .filter(|(label, _, _)| !matches!(*label, "Chart" | "Hours"))
            .collect();
        let last = rows.len().saturating_sub(1);
        let mut list = column()
            .id("details")
            .flex_shrink_0()
            .max_h(relative(0.5))
            .overflow_y_scroll()
            .px(px(14.))
            .py(px(4.))
            .rounded(RADIUS_LG)
            .bg(rgb(SURFACE))
            .text_size(px(17.));
        for (i, (label, value, style)) in rows.into_iter().enumerate() {
            list = list.child(
                row()
                    .flex_shrink_0()
                    .justify_between()
                    .gap(px(12.))
                    .h(px(33.))
                    .when(i != last, |d| d.border_b_1().border_color(veil(0.06)))
                    .child(div().flex_shrink_0().text_color(rgb(DIM)).child(label))
                    .child(div().truncate().text_color(text_color(style)).child(value)),
            );
        }
        Some(list)
    }
    fn chart_panel(&self, cx: &Context<Self>) -> impl IntoElement {
        let q = if self.range == ChartRange::Day {
            self.quotes.get(self.selected).cloned()
        } else {
            self.history.clone()
        };
        let mode = self.mode;
        let hours = self.hours;
        let msg = if self.history_loading && q.is_none() && self.range != ChartRange::Day {
            Some("Loading…")
        } else if self.range != ChartRange::Day && self.history_error.is_some() {
            self.history_error.as_deref()
        } else {
            match q.as_deref() {
                None if self.loading => Some("Loading…"),
                None => Some("No symbol selected"),
                Some(q) => q
                    .error
                    .as_deref()
                    .or_else(|| (chart_points(q, hours).len() < 2).then_some("Chart unavailable")),
            }
        };
        let panel = div()
            .id("chart")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .rounded(RADIUS_LG)
            .bg(rgb(CHART_BG))
            .p(px(8.))
            .flex()
            .items_center()
            .justify_center();
        if let Some(message) = msg {
            return panel.child(
                div()
                    .w_full()
                    .min_w_0()
                    .text_center()
                    .whitespace_normal()
                    .px_2()
                    .text_color(rgb(FAINT))
                    .child(message.to_owned()),
            );
        }
        let q = q.unwrap();
        let hover = self.hover;
        panel
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, _, cx| {
                if v.drag.is_none() {
                    v.hover = Some(e.position);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|v, inside, _, cx| {
                if !inside {
                    v.hover = None;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        let mask = ContentMask { bounds };
                        window.with_content_mask(Some(mask), |window| {
                            let backend = plot::GpuiBackend::new(bounds, window, cx);
                            if let Err(err) = chart::draw_chart(backend, &q, mode, hours) {
                                eprintln!("Chart: {err}");
                            }
                        });
                        if let Some(pointer) = hover.filter(|p| bounds.contains(p)) {
                            paint_hover(bounds, pointer, &q, hours, window, cx);
                        }
                    },
                )
                .size_full(),
            )
    }
}
fn paint_hover(
    bounds: Bounds<Pixels>,
    pointer: Point<Pixels>,
    q: &Quote,
    hours: ChartHoursMode,
    w: &mut Window,
    cx: &mut App,
) {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let Some(g) = chart::Geometry::new(width.round() as i32, height.round() as i32) else {
        return;
    };
    let p = pointer - bounds.origin;
    let points = chart_points(q, hours);
    let Some(index) = g.hover_index(f32::from(p.x) as f64, points.len()) else {
        return;
    };
    let x = px(g.bar_x(index, points.len()) as f32) + bounds.origin.x;
    for (top, bottom) in [(8., g.price_bottom), (g.split as f64 + 8., g.bottom)] {
        let mut y = top;
        while y < bottom {
            w.paint_quad(fill(
                Bounds::new(
                    point(x, bounds.origin.y + px(y as f32)),
                    size(px(1.), px((bottom - y).min(4.) as f32)),
                ),
                rgba(0xffffff70),
            ));
            y += 7.;
        }
    }
    let panel = if f32::from(p.y) < g.split as f32 {
        "Price"
    } else {
        "Volume"
    };
    let text = chart::chart_tooltip_text(q, &points[index], panel);
    let font = w.text_style().font();
    let lines: Vec<_> = text
        .lines()
        .enumerate()
        .map(|(i, s)| {
            let mut font = font.clone();
            if i == 0 {
                font.weight = FontWeight::BOLD;
            }
            w.text_system().shape_line(
                s.to_owned().into(),
                TEXT_SM,
                &[TextRun {
                    len: s.len(),
                    font,
                    color: if i == 0 {
                        rgb(FG).into()
                    } else {
                        rgb(0xd0d0d0).into()
                    },
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                }],
                None,
            )
        })
        .collect();
    let line_height = 21.;
    let tw = lines
        .iter()
        .map(|line| f32::from(line.width))
        .fold(0., f32::max)
        + 24.;
    let th = lines.len() as f32 * line_height + 18.;
    let origin = |p: f32, span: f32, max: f32| {
        if p + 14. + span <= max {
            p + 14.
        } else {
            (p - 12. - span).max(0.)
        }
    };
    let pos = bounds.origin
        + point(
            px(origin(p.x.into(), tw, width)),
            px(origin(p.y.into(), th, height)),
        );
    w.paint_quad(quad(
        Bounds::new(pos, size(px(tw.min(width)), px(th.min(height)))),
        RADIUS_MD,
        rgba(0x303030f2),
        px(1.),
        veil(0.1),
        BorderStyle::Solid,
    ));
    for (i, line) in lines.into_iter().enumerate() {
        let _ = line.paint(
            pos + point(px(12.), px(9. + line_height * i as f32)),
            px(line_height),
            w,
            cx,
        );
    }
}
impl Render for Viewer {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = self.accent(cx);
        let can_remove = !self.loading && !self.cfg.symbols.is_empty();
        let toolbar = row()
            .gap(px(8.))
            .child(
                div()
                    .w(px(380.))
                    .flex_shrink()
                    .min_w(px(160.))
                    .child(self.input.clone()),
            )
            .child(
                button("add", "Add", true, ButtonKind::Suggested, accent)
                    .on_click(cx.listener(|v, _, _, cx| v.add(cx))),
            )
            .child(div().flex_1())
            .child(
                button(
                    "refresh",
                    "Refresh",
                    !self.loading,
                    ButtonKind::Normal,
                    accent,
                )
                .when(!self.loading, |d| {
                    d.on_click(cx.listener(|v, _, _, cx| v.refresh(cx)))
                }),
            )
            .child(
                button("remove", "Remove", can_remove, ButtonKind::Normal, accent)
                    .when(can_remove, |d| {
                        d.on_click(cx.listener(|v, _, _, cx| v.remove(cx)))
                    }),
            );
        let mut tabs = segmented();
        for (detail, id, title) in [
            (false, "tab-basic", "Basic"),
            (true, "tab-detail", "Detail"),
        ] {
            tabs = tabs.child(
                segment(id, title, self.detail == detail).on_click(cx.listener(
                    move |v, _, w, cx| {
                        v.detail = detail;
                        v.focus.focus(w);
                        cx.notify()
                    },
                )),
            );
        }
        let count = self.cfg.symbols.len();
        let mut left = column()
            .key_context("Selector")
            .id("selector")
            .track_focus(&self.focus)
            .w(px(self.visible_divider(w)))
            .flex_shrink_0()
            .h_full()
            .min_w_0()
            .gap(px(10.))
            .overflow_hidden()
            .child(
                row().justify_between().gap(px(8.)).child(tabs).child(
                    div()
                        .truncate()
                        .text_size(TEXT_SM)
                        .text_color(rgb(FAINT))
                        .child(match count {
                            0 => String::new(),
                            1 => "1 symbol".into(),
                            n => format!("{n} symbols"),
                        }),
                ),
            );
        if self.cfg.symbols.is_empty() {
            left = left.child(
                column()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .rounded(RADIUS_LG)
                    .bg(rgb(SURFACE))
                    .child(
                        div()
                            .text_size(TEXT_LG)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("No symbols yet"),
                    )
                    .child(
                        div()
                            .text_color(rgb(DIM))
                            .child("Type a ticker above and press Enter."),
                    ),
            );
        } else if self.detail {
            left = left.child(self.table(cx));
        } else {
            let mut cards = column()
                .id("card-scroll")
                .gap(px(6.))
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.basic_scroll);
            for i in (0..self.quotes.len()).step_by(2) {
                // Equal grid tracks include card padding and borders. A bare
                // flex spacer gives the last card more width than its peers.
                let mut pair = div()
                    .grid()
                    .grid_cols(2)
                    .flex_shrink_0()
                    .gap(px(6.))
                    .child(self.card(i, cx));
                if i + 1 < self.quotes.len() {
                    pair = pair.child(self.card(i + 1, cx));
                }
                cards = cards.child(pair);
            }
            left = left.child(cards);
        }
        left = left.children(self.details());
        let right = column()
            .flex_1()
            .min_w_0()
            .h_full()
            .gap(px(14.))
            .child(self.summary(cx))
            .child(self.chart_panel(cx));

        let mut status = row().gap(px(16.)).min_w_0().overflow_hidden();
        if !self.notice.is_empty() {
            status = status.child(
                div()
                    .truncate()
                    .text_color(rgb(DIM))
                    .child(self.notice.clone()),
            );
        }
        for err in [&self.fetch_error, &self.save_error].into_iter().flatten() {
            status = status.child(
                div()
                    .truncate()
                    .text_color(rgb(DOWN_TEXT))
                    .child(err.clone()),
            );
        }
        let updated = if self.loading {
            Some((rgb(accent), "Refreshing…".to_owned()))
        } else {
            self.updated.map(|t| {
                let color = if self.fetch_error.is_some() {
                    rgb(DOWN_TEXT)
                } else {
                    rgb(UP_TEXT)
                };
                (color, format!("Updated {}", t.format("%H:%M:%S")))
            })
        };
        let status_bar = row()
            .flex_shrink_0()
            .h(px(28.))
            .justify_between()
            .gap(px(16.))
            .text_size(TEXT_SM)
            .text_color(rgb(DIM))
            .child(status)
            .children(updated.map(|(color, text)| {
                row()
                    .flex_shrink_0()
                    .gap(px(8.))
                    .child(div().size(px(7.)).rounded_full().bg(color))
                    .child(text)
            }));

        let root = column()
            .id("tickers")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_size(TEXT_MD)
            .line_height(relative(1.3))
            .px(px(14.))
            .pt(px(12.))
            .pb(px(4.))
            .gap(px(12.))
            .on_action(cx.listener(|v, _: &Refresh, _, cx| v.refresh(cx)))
            .on_action(cx.listener(|v, _: &Add, _, cx| v.add(cx)))
            .on_action(cx.listener(|v, _: &Remove, _, cx| v.remove(cx)))
            .on_action(cx.listener(|v, _: &ToggleChart, _, cx| {
                v.mode = v.mode.next();
                v.notice = format!("Chart: {}", v.mode.label());
                v.clear_hover();
                cx.notify();
            }))
            .on_action(cx.listener(|v, _: &ToggleHours, _, cx| {
                v.hours = match v.hours {
                    ChartHoursMode::MarketSession => ChartHoursMode::FullDay,
                    ChartHoursMode::FullDay => ChartHoursMode::MarketSession,
                };
                v.notice = format!("Chart hours: {}", v.hours.label().to_lowercase());
                v.clear_hover();
                cx.notify();
            }))
            .on_action(cx.listener(|_, _: &Close, w, _| w.remove_window()))
            .on_action(cx.listener(|v, _: &Escape, _, cx| {
                v.menu = None;
                cx.notify()
            }))
            .on_action(cx.listener(|_, _: &NextFocus, w, _| w.focus_next()))
            .on_action(cx.listener(|_, _: &PrevFocus, w, _| w.focus_prev()))
            .on_action(cx.listener(|v, _: &Previous, _, cx| v.step(-1, cx)))
            .on_action(cx.listener(|v, _: &Next, _, cx| v.step(1, cx)))
            .on_mouse_move(cx.listener(|v, e: &MouseMoveEvent, w, cx| {
                if let Some((col, start, old)) = v.drag {
                    if e.pressed_button != Some(MouseButton::Left) {
                        v.drag = None;
                        return;
                    }
                    let width = old + f32::from(e.position.x) - start;
                    if let Some(i) = col {
                        v.columns[i] = width.max(48.)
                    } else {
                        v.divider =
                            width.clamp(0., (f32::from(w.viewport_size().width) - 80.).max(0.))
                    }
                    v.hover = None;
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _, _, _| v.drag = None))
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .min_h_0()
                    .flex_1()
                    .child(left)
                    .child(self.grabber(None, cx))
                    .child(right),
            )
            .child(status_bar);
        let menu = self.menu.clone().map(|(pos, symbol)| {
            let item = div()
                .id("trade")
                .px(px(12.))
                .py(px(7.))
                .rounded(RADIUS_SM)
                .cursor_pointer()
                .hover(|d| d.bg(veil(0.1)))
                .child(format!("Trade {symbol} at Fidelity"))
                .on_click(cx.listener(move |v, _, _, cx| {
                    let url = trade_url(&symbol);
                    cx.open_url(url.as_str());
                    v.menu = None;
                    cx.notify()
                }));
            div()
                .id("menu")
                .absolute()
                .occlude()
                .left(pos.x.min((w.viewport_size().width - px(240.)).max(px(0.))))
                .top(pos.y.min((w.viewport_size().height - px(52.)).max(px(0.))))
                .p(px(5.))
                .rounded(RADIUS_LG)
                .bg(rgb(0x383838))
                .border_1()
                .border_color(veil(0.08))
                .shadow_lg()
                .on_mouse_down_out(cx.listener(|v, _, _, cx| {
                    v.menu = None;
                    cx.notify()
                }))
                .child(item)
                .into_any_element()
        });
        let look = cx.global::<chrome::SystemLook>();
        chrome::window_frame(w, look, "Tickers", root, menu)
    }
}
impl Viewer {
    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        self.select(self.selected.saturating_add_signed(delta), cx);
        if self.detail {
            self.table_scroll.scroll_to_item(self.selected)
        } else {
            self.basic_scroll.scroll_to_item(self.selected / 2)
        }
    }
}
fn trade_url(symbol: &str) -> reqwest::Url {
    let mut url =
        reqwest::Url::parse("https://digital.fidelity.com/ftgw/digital/trade-equity/index")
            .unwrap();
    url.query_pairs_mut().append_pair("SYMBOL", symbol);
    url
}

#[cfg(test)]
mod tests {
    #[test]
    fn fidelity_link_encodes_clicked_symbol() {
        let url = super::trade_url("A&B");
        assert_eq!(
            url.as_str(),
            "https://digital.fidelity.com/ftgw/digital/trade-equity/index?SYMBOL=A%26B"
        );
    }
}
