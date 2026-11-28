# Tickers

A single-window GPUI watchlist for Linux with Yahoo Finance intraday prices, candlestick and line charts, volume, and extended-hours data. It reads and writes the shared watchlist at `$XDG_CONFIG_HOME/tickers/tickers.yaml` (normally `~/.config/tickers/tickers.yaml`).

## Build and run

From this directory, with Rust and a Vulkan-capable X11 or Wayland desktop:

```sh
./install-build-deps.sh
cargo run --locked --release -p tickers
```

Enter comma-separated symbols and press Enter. Basic shows cards and sparklines. Detail shows the same selection in a resizable table. Drag the vertical separator to adjust the selector width. Hover a chart for the local time, OHLC and volume. Right-click an eligible quote for the Fidelity trade link.

| Shortcut | Action |
|---|---|
| F5 or Ctrl+R | Refresh |
| Ctrl+G | Switch between Candles and Line |
| Ctrl+H | Switch between Market session and Full day |
| Delete in the selector | Remove the selected symbol |
| Ctrl+Q or Alt+F4 | Close |

The refresh interval defaults to 15 seconds. To try the app with an empty watchlist, launch it with a temporary config directory.

```sh
XDG_CONFIG_HOME="$(mktemp -d)" target/release/tickers
```

## Debian package

```sh
cargo install cargo-deb
cargo deb -p tickers
./reinstall-deb.sh
```

The package installs `tickers` and the Tickers desktop launcher (desktop ID `com.belenko.tickers`). It replaces the older `tickers-gtk` package, which is removed when this one is installed.
