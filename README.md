# Tickers

![Tickers on macOS showing the watchlist and AAPL’s one-day candlestick and volume charts](images/tickers.png)

A single-window GPUI watchlist for Linux and macOS with Yahoo Finance prices, candlestick and line charts, volume, and extended-hours data.

## Build and run

Tickers uses [GPUI v0.3.0](https://github.com/zed-industries/gpui/tree/v0.3.0) and requires Rust 1.100 or newer; rustup selects the pinned toolchain automatically.

On Linux, with Rust and a Vulkan-capable X11 or Wayland desktop:

```sh
./install-build-deps.sh
cargo run --locked --release -p tickers
```

On macOS, install Rust and full Xcode with its Metal Toolchain. If Metal is missing, run `xcodebuild -downloadComponent MetalToolchain`. Then:

```sh
./install-build-deps.sh  # Checks Xcode and Metal on macOS
cargo run --locked --release
```

macOS uses the native title bar and system font; Linux keeps its existing GNOME appearance settings and Wayland decorations. The content uses a dark palette on both platforms.

Enter comma-separated symbols and press Enter. Basic shows cards and sparklines. Detail shows the same selection in a resizable table. Drag the vertical separator to adjust the selector width. Choose 1D, 5D, 1M, 6M, YTD, or 1Y above the chart. The 1D view uses one-minute bars with Session / Full day options; 5D uses five-minute bars during regular hours, and longer ranges use daily bars. Watchlist prices and sparklines remain daily. Hover a chart for the date/time, OHLC and volume. Right-click an eligible quote for the Fidelity trade link.

| Linux shortcut | macOS shortcut | Action |
|---|---|---|
| F5 or Ctrl+R | Cmd+R | Refresh |
| Ctrl+G | Cmd+G | Switch between Candles and Line |
| Ctrl+H | Cmd+Shift+H | Switch between Market session and Full day |
| Delete in the selector | Delete (Backspace) in the selector | Remove the selected symbol |
| Ctrl+Q or Alt+F4 | Cmd+Q or Cmd+W | Close |
| Ctrl+A/C/X/V | Cmd+A/C/X/V | Select all / copy / cut / paste in the input |

macOS also provides Edit and View menus and Cmd+Left/Right to move to the beginning/end of the input. Existing Control shortcuts remain available.

## Configuration

The refresh interval defaults to 15 seconds. The watchlist is stored at:

- Linux: `$XDG_CONFIG_HOME/tickers/tickers.yaml` (normally `~/.config/tickers/tickers.yaml`).
- macOS: `~/Library/Application Support/tickers/tickers.yaml`.

Set `TICKERS_CONFIG_DIR` to override the watchlist directory on either platform. For example, to launch with an empty watchlist:

```sh
TICKERS_CONFIG_DIR="$(mktemp -d)" target/release/tickers
```

Existing Linux paths and files are unchanged. On macOS, `XDG_CONFIG_HOME` does not override the native default; use `TICKERS_CONFIG_DIR` instead.

## Build script

```sh
./build.sh          # release build
./build.sh debug    # faster development build
```

`build.sh` builds for the platform it runs on.

On macOS it produces `target/<profile>/Tickers.app`:

```sh
./build.sh
open target/release/Tickers.app
```

The bundle targets the build machine's architecture and can be copied to `/Applications`. It is ad-hoc signed for local use; distributing it requires Developer ID signing and notarization.

On Linux it produces `target/<profile>/tickers`. Release builds also produce a Debian package in `target/debian` when `cargo-deb` is installed.

## Debian package

```sh
cargo install cargo-deb
./build.sh          # or: cargo deb -p tickers
./reinstall-deb.sh
```

The package installs `tickers` and the Tickers desktop launcher (desktop ID `com.belenko.tickers`). It replaces the older `tickers-gtk` package, which is removed when this one is installed.
