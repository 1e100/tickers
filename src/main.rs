mod chart;
mod chrome;
mod config_writer;
mod data;
mod input;
mod network;
mod plot;
mod sparkline;
mod theme;
mod ui;

use chrono::{DateTime, Local};
use data::*;
use gpui::*;
use std::{path::PathBuf, rc::Rc, time::Duration};

actions!(
    tickers,
    [
        Refresh,
        Remove,
        Add,
        ToggleChart,
        ToggleHours,
        Close,
        Escape,
        NextFocus,
        PrevFocus,
        Previous,
        Next
    ]
);

struct Viewer {
    cfg: AppConfig,
    writer: config_writer::ConfigWriter,
    network: network::Network,
    quote_client: QuoteClient,
    quote_task: Option<Task<()>>,
    history_task: Option<Task<()>>,
    save_sequence: u64,
    input: Entity<input::TextInput>,
    focus: FocusHandle,
    quotes: Vec<Rc<Quote>>,
    selected: usize,
    revision: u64,
    loading: bool,
    updated: Option<DateTime<Local>>,
    notice: String,
    config_error: Option<String>,
    fetch_error: Option<String>,
    mode: ChartMode,
    hours: ChartHoursMode,
    range: ChartRange,
    history: Option<Rc<Quote>>,
    history_revision: u64,
    history_loading: bool,
    history_error: Option<String>,
    detail: bool,
    divider: f32,
    columns: [f32; 5],
    drag: Option<(Option<usize>, f32, f32)>,
    basic_scroll: ScrollHandle,
    table_scroll: ScrollHandle,
    table_horizontal: ScrollHandle,
    menu: Option<(Point<Pixels>, String)>,
    hover: Option<Point<Pixels>>,
    _timer: Task<()>,
}
impl Viewer {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let path = default_config_path().unwrap_or_else(|_| PathBuf::from("tickers.yaml"));
        // A corrupt config must not silently reset the watchlist and then
        // overwrite the file on the next save, so surface the failure and
        // start with an empty list.
        let (cfg, config_error) = match load_config(&path) {
            Ok(cfg) => (cfg, None),
            Err(err) => (
                AppConfig {
                    symbols: vec![],
                    refresh: DEFAULT_REFRESH,
                },
                Some(format!(
                    "Config load failed for {}: {err:#}",
                    path.display()
                )),
            ),
        };
        let interval = Duration::from_secs(cfg.refresh.as_secs().max(1));
        let timer = cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(interval).await;
                if view.update(cx, |v, cx| v.refresh(cx)).is_err() {
                    break;
                }
            }
        });
        let focus = cx.focus_handle().tab_stop(true);
        focus.focus(window, cx);
        let mut view = Self {
            cfg,
            writer: config_writer::ConfigWriter::new(path),
            network: network::Network::new().expect("initialize networking runtime"),
            quote_client: QuoteClient::new().expect("initialize HTTP client"),
            quote_task: None,
            history_task: None,
            save_sequence: 0,
            input: cx.new(input::new),
            focus,
            quotes: vec![],
            selected: 0,
            revision: 0,
            loading: false,
            notice: String::new(),
            config_error,
            fetch_error: None,
            updated: None,
            mode: ChartMode::Candles,
            hours: ChartHoursMode::MarketSession,
            range: ChartRange::Day,
            history: None,
            history_revision: 0,
            history_loading: false,
            history_error: None,
            detail: false,
            divider: 435.,
            columns: [108., 128., 104., 218., 112.],
            drag: None,
            basic_scroll: ScrollHandle::new(),
            table_scroll: ScrollHandle::new(),
            table_horizontal: ScrollHandle::new(),
            menu: None,
            hover: None,
            _timer: timer,
        };
        view.refresh(cx);
        view
    }
    /// The hover position refers to bars of the data or mode being replaced.
    fn clear_hover(&mut self) {
        self.hover = None;
    }
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index.min(self.quotes.len().saturating_sub(1));
        self.clear_hover();
        self.refresh_history(cx);
        cx.notify();
    }
    fn refresh_history(&mut self, cx: &mut Context<Self>) {
        self.history_task.take();
        self.history_revision += 1;
        if !self.history.as_ref().is_some_and(|history| {
            history.range == self.range
                && self
                    .quotes
                    .get(self.selected)
                    .is_some_and(|q| q.requested == history.requested)
        }) {
            self.history = None;
        }
        self.history_error = None;
        self.history_loading = false;
        if self.range == ChartRange::Day {
            return;
        }
        let Some(quote) = self.quotes.get(self.selected).map(|q| q.as_ref().clone()) else {
            return;
        };
        if quote.error.is_some() {
            self.history_error = quote.error;
            return;
        }
        self.history_loading = true;
        let range = self.range;
        let revision = self.history_revision;
        let client = self.quote_client.clone();
        let work = self
            .network
            .spawn(async move { fetch_history(&client, &quote, range).await });
        self.history_task = Some(cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |v, cx| {
                if revision != v.history_revision {
                    return;
                }
                v.history_loading = false;
                match result {
                    Ok(quote) => v.history = Some(Rc::new(quote)),
                    Err(err) => v.history_error = Some(err.to_string()),
                }
                v.clear_hover();
                cx.notify();
            });
        }));
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading || self.cfg.symbols.is_empty() {
            return;
        }
        self.loading = true;
        self.fetch_error = None;
        let symbols = self.cfg.symbols.clone();
        let revision = self.revision;
        let client = self.quote_client.clone();
        let work = self
            .network
            .spawn(async move { fetch_quotes(&client, &symbols).await });
        self.quote_task = Some(cx.spawn(async move |view, cx| {
            let result = work.await;
            let _ = view.update(cx, |v, cx| {
                v.loading = false;
                if revision != v.revision {
                    v.refresh(cx);
                } else {
                    match result {
                        Ok(quotes) => {
                            let symbol = v.quotes.get(v.selected).map(|q| q.requested.as_str());
                            v.selected = symbol
                                .and_then(|s| quotes.iter().position(|q| q.requested == s))
                                .unwrap_or_else(|| v.selected.min(quotes.len().saturating_sub(1)));
                            v.quotes = quotes.into_iter().map(Rc::new).collect();
                            v.clear_hover();
                            v.updated = Some(Local::now());
                            v.refresh_history(cx);
                        }
                        Err(err) => v.fetch_error = Some(err.to_string()),
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    fn save(&mut self, cx: &mut Context<Self>) {
        self.save_sequence += 1;
        let sequence = self.save_sequence;
        let completion = self.writer.save(&self.cfg);
        cx.spawn(async move |view, cx| {
            let result = completion
                .await
                .unwrap_or_else(|_| Err("Config save failed: writer stopped".into()));
            let _ = view.update(cx, |v, cx| {
                if sequence == v.save_sequence {
                    v.config_error = result.err();
                    cx.notify();
                }
            });
        })
        .detach();
    }
    fn add(&mut self, cx: &mut Context<Self>) {
        let raw = self.input.update(cx, |input, cx| {
            let raw = input.content.to_string();
            input.reset();
            cx.notify();
            raw
        });
        let values = normalize_symbols(vec![raw]);
        if values.is_empty() {
            self.notice = "Enter at least one symbol.".into();
        } else {
            let added: Vec<_> = values
                .into_iter()
                .filter(|s| !self.cfg.symbols.contains(s))
                .collect();
            let needs_refresh = !added.is_empty() || self.quotes.is_empty();
            if added.is_empty() {
                self.notice = "Symbol already present.".into();
            } else {
                self.notice = format!("Added {}", added.join(", "));
                self.cfg.symbols.extend(added);
                self.cfg.symbols.sort();
                self.revision += 1;
            }
            self.save(cx);
            if needs_refresh {
                self.refresh(cx);
            }
        }
        cx.notify();
    }
    fn remove(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        if let Some(symbol) = self
            .quotes
            .get(self.selected)
            .map(|q| q.requested.clone())
            .or_else(|| self.cfg.symbols.get(self.selected).cloned())
        {
            self.cfg.symbols.retain(|s| *s != symbol);
            self.quotes.retain(|q| q.requested != symbol);
            self.select(self.selected, cx);
            self.menu = None;
            self.revision += 1;
            self.notice = format!("Removed {symbol}");
            self.save(cx);
            self.refresh(cx);
        } else {
            self.notice = "No symbol selected.".into();
        }
        cx.notify();
    }
}
fn main() {
    gpui_platform::application().run(|cx: &mut App| {
        cx.set_global(chrome::SystemLook::load());
        input::bind_keys(cx);
        // Native macOS menus display the first registered binding for an action.
        #[cfg(target_os = "macos")]
        cx.bind_keys([
            KeyBinding::new("cmd-r", Refresh, None),
            KeyBinding::new("cmd-g", ToggleChart, None),
            KeyBinding::new("cmd-shift-h", ToggleHours, None),
            KeyBinding::new("cmd-q", Close, None),
            KeyBinding::new("cmd-w", Close, None),
            KeyBinding::new("backspace", Remove, Some("Selector")),
        ]);
        cx.bind_keys([
            KeyBinding::new("f5", Refresh, None),
            KeyBinding::new("ctrl-r", Refresh, None),
            KeyBinding::new("ctrl-g", ToggleChart, None),
            KeyBinding::new("ctrl-h", ToggleHours, None),
            KeyBinding::new("delete", Remove, Some("Selector")),
            KeyBinding::new("enter", Add, Some("TextInput")),
            KeyBinding::new("ctrl-q", Close, None),
            KeyBinding::new("alt-f4", Close, None),
            KeyBinding::new("escape", Escape, None),
            KeyBinding::new("tab", NextFocus, None),
            KeyBinding::new("shift-tab", PrevFocus, None),
            KeyBinding::new("up", Previous, Some("Selector")),
            KeyBinding::new("down", Next, Some("Selector")),
        ]);
        #[cfg(target_os = "macos")]
        {
            cx.set_menus(vec![
                Menu {
                    name: "Tickers".into(),
                    disabled: false,
                    items: vec![MenuItem::action("Quit Tickers", Close)],
                },
                Menu {
                    name: "Edit".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Cut", input::Cut),
                        MenuItem::action("Copy", input::Copy),
                        MenuItem::action("Paste", input::Paste),
                        MenuItem::action("Select All", input::SelectAll),
                    ],
                },
                Menu {
                    name: "View".into(),
                    disabled: false,
                    items: vec![
                        MenuItem::action("Refresh", Refresh),
                        MenuItem::action("Toggle Chart Style", ToggleChart),
                        MenuItem::action("Toggle Extended Hours", ToggleHours),
                    ],
                },
            ]);
        }
        cx.on_window_closed(|cx, _window_id| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1400.), px(860.)), cx);
        let open = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Maximized(bounds)),
                // Some Wayland compositors leave all decoration drawing to the client.
                window_decorations: (cx.compositor_name() == "Wayland")
                    .then_some(WindowDecorations::Client),
                app_id: Some("com.belenko.tickers".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Tickers".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| Viewer::new(window, cx)),
        );
        cx.spawn(async move |cx| {
            open.await.expect("open Tickers window");
            cx.update(|cx| cx.activate(true));
        })
        .detach();
    });
}
