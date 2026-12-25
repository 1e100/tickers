use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result, anyhow};
use chrono::{DateTime, Local, TimeZone, Utc};
use futures_util::{StreamExt, stream};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tokio::sync::Semaphore;
pub(crate) const DEFAULT_REFRESH: Duration = Duration::from_secs(15);
const YAHOO_CHART_URL: &str = "https://query1.finance.yahoo.com/v8/finance/chart";
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChartRange {
    Day,
    FiveDays,
    Month,
    SixMonths,
    YearToDate,
    Year,
}

impl ChartRange {
    pub const ALL: [Self; 6] = [
        Self::Day,
        Self::FiveDays,
        Self::Month,
        Self::SixMonths,
        Self::YearToDate,
        Self::Year,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => "1D",
            Self::FiveDays => "5D",
            Self::Month => "1M",
            Self::SixMonths => "6M",
            Self::YearToDate => "YTD",
            Self::Year => "1Y",
        }
    }
    fn query(self) -> (&'static str, &'static str) {
        match self {
            Self::Day => ("1d", INTRADAY_INTERVAL),
            Self::FiveDays => ("5d", "5m"),
            Self::Month => ("1mo", "1d"),
            Self::SixMonths => ("6mo", "1d"),
            Self::YearToDate => ("ytd", "1d"),
            Self::Year => ("1y", "1d"),
        }
    }
}
pub(crate) const INTRADAY_INTERVAL: &str = "1m";
#[derive(Debug, Clone)]
pub(crate) struct AppConfig {
    pub symbols: Vec<String>,
    pub refresh: Duration,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DiskConfig {
    #[serde(default)]
    symbols: Vec<String>,
    #[serde(default)]
    refresh: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Quote {
    pub requested: String,
    pub symbol: String,
    pub instrument_type: String,
    pub exchange: String,
    pub regular_market_price: f64,
    pub regular_market_change: f64,
    pub regular_market_percent: f64,
    pub post_market_price: Option<f64>,
    pub post_market_change: Option<f64>,
    pub post_market_percent: Option<f64>,
    pub post_market_time: Option<DateTime<Utc>>,
    pub previous_close: f64,
    pub open: f64,
    pub day_high: f64,
    pub day_low: f64,
    pub fifty_two_week_high: f64,
    pub fifty_two_week_low: f64,
    pub volume: i64,
    pub market_time: Option<DateTime<Utc>>,
    pub regular_start: Option<DateTime<Utc>>,
    pub regular_end: Option<DateTime<Utc>>,
    pub currency: String,
    pub intraday: Vec<PricePoint>,
    pub range: ChartRange,
    pub error: Option<String>,
}

impl Quote {
    /// A zeroed placeholder for a symbol whose quote request failed. The UI
    /// renders placeholder values wherever `error` is set.
    fn failed(requested: &str, error: String) -> Self {
        Self {
            requested: requested.into(),
            symbol: requested.into(),
            instrument_type: String::new(),
            exchange: String::new(),
            regular_market_price: 0.0,
            regular_market_change: 0.0,
            regular_market_percent: 0.0,
            post_market_price: None,
            post_market_change: None,
            post_market_percent: None,
            post_market_time: None,
            previous_close: 0.0,
            open: 0.0,
            day_high: 0.0,
            day_low: 0.0,
            fifty_two_week_high: 0.0,
            fifty_two_week_low: 0.0,
            volume: 0,
            market_time: None,
            regular_start: None,
            regular_end: None,
            currency: String::new(),
            intraday: Vec::new(),
            range: ChartRange::Day,
            error: Some(error),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct PricePoint {
    pub time: DateTime<Utc>,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChartMode {
    Line,
    Candles,
}

impl ChartMode {
    pub fn next(self) -> Self {
        match self {
            Self::Line => Self::Candles,
            Self::Candles => Self::Line,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Line",
            Self::Candles => "Candles",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ChartHoursMode {
    MarketSession,
    FullDay,
}

impl ChartHoursMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::MarketSession => "Market session",
            Self::FullDay => "Full day",
        }
    }
}

#[derive(Debug, Deserialize)]
struct ChartResponse {
    chart: ChartEnvelope,
}

#[derive(Debug, Deserialize)]
struct ChartEnvelope {
    #[serde(default)]
    result: Vec<ChartResult>,
    error: Option<ChartError>,
}

#[derive(Debug, Deserialize)]
struct ChartError {
    code: String,
    description: String,
}

#[derive(Debug, Deserialize)]
struct ChartResult {
    meta: ChartMeta,
    #[serde(default)]
    timestamp: Vec<i64>,
    indicators: ChartIndicators,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TradingPeriods {
    regular: Option<TradingPeriod>,
}

#[derive(Debug, Default, Deserialize)]
struct TradingPeriod {
    start: i64,
    end: i64,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ChartMeta {
    #[serde(default)]
    currency: String,
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    exchange_name: String,
    #[serde(default)]
    full_exchange_name: String,
    #[serde(default)]
    instrument_type: String,
    #[serde(default)]
    regular_market_time: i64,
    #[serde(default)]
    regular_market_price: f64,
    #[serde(default)]
    chart_previous_close: f64,
    #[serde(default)]
    previous_close: f64,
    #[serde(default)]
    fifty_two_week_high: f64,
    #[serde(default)]
    fifty_two_week_low: f64,
    #[serde(default)]
    regular_market_day_high: f64,
    #[serde(default)]
    regular_market_day_low: f64,
    #[serde(default)]
    regular_market_volume: i64,
    #[serde(default)]
    regular_market_change: f64,
    #[serde(default)]
    regular_market_change_percent: f64,
    #[serde(default)]
    current_trading_period: TradingPeriods,
    #[serde(default)]
    post_market_time: Option<i64>,
    #[serde(default)]
    post_market_price: Option<f64>,
    #[serde(default)]
    post_market_change: Option<f64>,
    #[serde(default)]
    post_market_change_percent: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
struct ChartIndicators {
    #[serde(default)]
    quote: Vec<ChartQuote>,
}

#[derive(Debug, Default, Deserialize)]
struct ChartQuote {
    #[serde(default)]
    open: Vec<Option<f64>>,
    #[serde(default)]
    close: Vec<Option<f64>>,
    #[serde(default)]
    high: Vec<Option<f64>>,
    #[serde(default)]
    low: Vec<Option<f64>>,
    #[serde(default)]
    volume: Vec<Option<i64>>,
}
pub(crate) fn can_trade_at_fidelity(quote: &Quote) -> bool {
    if quote.error.is_some() {
        return false;
    }
    let instrument_type = quote.instrument_type.to_ascii_uppercase();
    let symbol = quote.symbol.to_ascii_uppercase();
    !matches!(
        instrument_type.as_str(),
        "CRYPTOCURRENCY" | "CRYPTO" | "FUTURE" | "FUTURES"
    ) && !symbol.ends_with("=F")
        && !symbol.ends_with("-USD")
}

pub(crate) fn price_css_class(price: f64, open: f64) -> &'static str {
    if open <= 0.0 || price <= 0.0 {
        "price-flat"
    } else if price > open {
        "price-up"
    } else if price < open {
        "price-down"
    } else {
        "price-flat"
    }
}

pub(crate) fn percent_css_class(percent: f64) -> &'static str {
    if percent > 0.0 {
        "price-up"
    } else if percent < 0.0 {
        "price-down"
    } else {
        "price-flat"
    }
}

/// Shared connection pool and request budget for quotes and chart history.
#[derive(Clone)]
pub(crate) struct QuoteClient {
    client: reqwest::Client,
    chart_url: Url,
    permits: Arc<Semaphore>,
}

impl QuoteClient {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .user_agent(concat!("Mozilla/5.0 tickers/", env!("CARGO_PKG_VERSION")))
                .build()?,
            chart_url: Url::parse(YAHOO_CHART_URL)?,
            permits: Arc::new(Semaphore::new(4)),
        })
    }
}

pub(crate) async fn fetch_quotes(client: &QuoteClient, symbols: &[String]) -> Result<Vec<Quote>> {
    // Preserve watchlist order while keeping both active requests and queued
    // futures bounded. History requests share the same four-request budget.
    let results: Vec<_> = stream::iter(symbols.to_vec())
        .map(|symbol| {
            let client = client.clone();
            async move { fetch_chart_quote(&client, &symbol).await }
        })
        .buffered(4)
        .collect()
        .await;
    let mut quotes = Vec::with_capacity(symbols.len());
    for (symbol, result) in symbols.iter().zip(results) {
        match result {
            Ok(quote) => quotes.push(quote),
            Err(err) => quotes.push(Quote::failed(symbol, err.to_string())),
        }
    }
    Ok(quotes)
}

async fn fetch_chart_quote(client: &QuoteClient, symbol: &str) -> Result<Quote> {
    Ok(chart_to_quote(
        symbol,
        fetch_chart(client, symbol, ChartRange::Day).await?,
    ))
}

pub(crate) async fn fetch_history(
    client: &QuoteClient,
    quote: &Quote,
    range: ChartRange,
) -> Result<Quote> {
    let result = fetch_chart(client, &quote.requested, range).await?;
    let bars = result
        .indicators
        .quote
        .into_iter()
        .next()
        .unwrap_or_default();
    let mut history = quote.clone();
    history.intraday = intraday_points(&result.timestamp, &bars);
    history.range = range;
    Ok(history)
}

async fn fetch_chart(client: &QuoteClient, symbol: &str, range: ChartRange) -> Result<ChartResult> {
    let mut url = client.chart_url.clone();
    url.path_segments_mut()
        .map_err(|_| anyhow!("invalid yahoo chart base url"))?
        .push(symbol);
    url.query_pairs_mut()
        .append_pair("range", range.query().0)
        .append_pair("interval", range.query().1)
        .append_pair(
            "includePrePost",
            if range == ChartRange::Day {
                "true"
            } else {
                "false"
            },
        )
        .append_pair("events", "history");

    let _permit = client.permits.acquire().await?;
    let response = client.client.get(url).send().await?;
    let status = response.status();
    if !status.is_success() {
        let body = response.text().await.unwrap_or_default();
        if status.as_u16() == 429 {
            return Err(anyhow!("rate limited by yahoo"));
        }
        return Err(anyhow!(
            "yahoo chart returned {}: {}",
            status,
            truncate_plain(body.trim(), 512)
        ));
    }

    let decoded: ChartResponse = response.json().await?;
    if let Some(err) = decoded.chart.error {
        return Err(anyhow!("{}: {}", err.code, err.description));
    }
    let result = decoded
        .chart
        .result
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("not found"))?;
    Ok(result)
}

fn chart_to_quote(requested: &str, result: ChartResult) -> Quote {
    let bars = result
        .indicators
        .quote
        .into_iter()
        .next()
        .unwrap_or_default();
    let (day_high, day_low, volume) = last_bar(&bars);
    let price = first_non_zero(&[result.meta.regular_market_price, last_close(&bars)]);
    let previous = first_non_zero(&[result.meta.chart_previous_close, result.meta.previous_close]);
    let mut change = price - previous;
    let mut change_percent = if previous > 0.0 {
        change / previous * 100.0
    } else {
        0.0
    };
    if result.meta.regular_market_change != 0.0 {
        change = result.meta.regular_market_change;
    }
    if result.meta.regular_market_change_percent != 0.0 {
        change_percent = result.meta.regular_market_change_percent;
    }

    let market_time = if result.meta.regular_market_time > 0 {
        Utc.timestamp_opt(result.meta.regular_market_time, 0)
            .single()
    } else {
        result
            .timestamp
            .last()
            .and_then(|timestamp| Utc.timestamp_opt(*timestamp, 0).single())
    };
    let post_market_time = result
        .meta
        .post_market_time
        .and_then(|timestamp| Utc.timestamp_opt(timestamp, 0).single());
    let regular_start = result
        .meta
        .current_trading_period
        .regular
        .as_ref()
        .and_then(|period| Utc.timestamp_opt(period.start, 0).single());
    let regular_end = result
        .meta
        .current_trading_period
        .regular
        .as_ref()
        .and_then(|period| Utc.timestamp_opt(period.end, 0).single());
    let intraday = intraday_points(&result.timestamp, &bars);
    let derived_post_market = market_time.and_then(|market_time| {
        intraday
            .iter()
            .rev()
            .find(|point| point.time > market_time && point.close > 0.0)
    });
    let post_market_price = positive_option(result.meta.post_market_price)
        .or_else(|| derived_post_market.map(|point| point.close));
    let post_market_time = post_market_time.or_else(|| derived_post_market.map(|point| point.time));
    let post_market_change = result.meta.post_market_change.or_else(|| {
        post_market_price.and_then(|post_price| (price > 0.0).then_some(post_price - price))
    });
    let post_market_percent = result.meta.post_market_change_percent.or_else(|| {
        post_market_change
            .and_then(|post_change| (price > 0.0).then_some(post_change / price * 100.0))
    });

    Quote {
        requested: requested.into(),
        symbol: first_string(&[&result.meta.symbol, requested]).to_uppercase(),
        instrument_type: result.meta.instrument_type,
        exchange: first_string(&[&result.meta.full_exchange_name, &result.meta.exchange_name])
            .to_string(),
        regular_market_price: price,
        regular_market_change: change,
        regular_market_percent: change_percent,
        post_market_price,
        post_market_change,
        post_market_percent,
        post_market_time,
        previous_close: previous,
        open: first_open(&bars),
        day_high: first_non_zero(&[result.meta.regular_market_day_high, day_high]),
        day_low: first_non_zero(&[result.meta.regular_market_day_low, day_low]),
        fifty_two_week_high: result.meta.fifty_two_week_high,
        fifty_two_week_low: result.meta.fifty_two_week_low,
        volume: first_non_zero_i64(&[result.meta.regular_market_volume, volume]),
        market_time,
        regular_start,
        regular_end,
        currency: result.meta.currency,
        intraday,
        range: ChartRange::Day,
        error: None,
    }
}

pub(crate) fn default_config_path() -> Result<PathBuf> {
    // Explicit app override works on every platform; otherwise retain native defaults.
    if let Some(dir) = std::env::var_os("TICKERS_CONFIG_DIR").filter(|dir| !dir.is_empty()) {
        return Ok(PathBuf::from(dir).join("tickers.yaml"));
    }
    let dir = dirs::config_dir().ok_or_else(|| anyhow!("could not determine config directory"))?;
    Ok(dir.join("tickers").join("tickers.yaml"))
}

pub(crate) fn load_config(path: &Path) -> Result<AppConfig> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(AppConfig {
                symbols: Vec::new(),
                refresh: DEFAULT_REFRESH,
            });
        }
        Err(err) => return Err(err.into()),
    };
    let disk: DiskConfig = serde_yaml::from_str(&text)?;
    Ok(AppConfig {
        symbols: normalize_symbols(disk.symbols),
        refresh: disk
            .refresh
            .as_deref()
            .map(parse_duration)
            .transpose()
            .map_err(|err| anyhow!(err))?
            .unwrap_or(DEFAULT_REFRESH),
    })
}

pub(crate) fn save_config(path: &Path, cfg: &AppConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let disk = DiskConfig {
        symbols: normalize_symbols(cfg.symbols.clone()),
        refresh: Some(format_duration(cfg.refresh)),
    };
    let text = serde_yaml::to_string(&disk)?;
    fs::write(path, text).with_context(|| format!("failed to write {}", path.display()))
}

pub(crate) fn normalize_symbols(values: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut symbols = Vec::new();
    for value in values {
        for part in value.split(',') {
            let symbol = part.trim().to_uppercase();
            if symbol.is_empty() || !seen.insert(symbol.clone()) {
                continue;
            }
            symbols.push(symbol);
        }
    }
    symbols.sort();
    symbols
}

fn parse_duration(value: &str) -> Result<Duration, String> {
    let value = value.trim();
    if value.is_empty() {
        return Err("duration cannot be empty".to_string());
    }
    let split_at = value
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split_at);
    let number: f64 = number
        .parse()
        .map_err(|_| format!("invalid duration: {value}"))?;
    let seconds = match unit {
        "" | "s" => number,
        "ms" => number / 1000.0,
        "m" => number * 60.0,
        "h" => number * 3600.0,
        _ => return Err(format!("unsupported duration unit in {value}")),
    };
    if seconds <= 0.0 {
        return Err("duration must be positive".to_string());
    }
    Ok(Duration::from_secs_f64(seconds))
}

fn format_duration(duration: Duration) -> String {
    if duration.as_millis().is_multiple_of(1000) {
        format!("{}s", duration.as_secs())
    } else {
        format!("{}ms", duration.as_millis())
    }
}

fn first_string<'a>(values: &[&'a str]) -> &'a str {
    values
        .iter()
        .copied()
        .find(|value| !value.is_empty())
        .unwrap_or("")
}

fn first_non_zero(values: &[f64]) -> f64 {
    values
        .iter()
        .copied()
        .find(|value| *value != 0.0)
        .unwrap_or(0.0)
}

fn first_non_zero_i64(values: &[i64]) -> i64 {
    values
        .iter()
        .copied()
        .find(|value| *value != 0)
        .unwrap_or(0)
}

fn positive_option(value: Option<f64>) -> Option<f64> {
    value.filter(|value| *value > 0.0)
}

fn option_f64(values: &[Option<f64>], idx: usize) -> f64 {
    values.get(idx).copied().flatten().unwrap_or(0.0)
}

fn option_i64(values: &[Option<i64>], idx: usize) -> i64 {
    values.get(idx).copied().flatten().unwrap_or(0)
}

fn last_bar(bars: &ChartQuote) -> (f64, f64, i64) {
    let max_len = bars.high.len().max(bars.low.len()).max(bars.volume.len());
    for idx in (0..max_len).rev() {
        let high = option_f64(&bars.high, idx);
        let low = option_f64(&bars.low, idx);
        let volume = option_i64(&bars.volume, idx);
        if high > 0.0 || low > 0.0 || volume > 0 {
            return (high, low, volume);
        }
    }
    (0.0, 0.0, 0)
}

fn last_close(bars: &ChartQuote) -> f64 {
    bars.close
        .iter()
        .rev()
        .filter_map(|value| *value)
        .find(|value| *value > 0.0)
        .unwrap_or(0.0)
}

fn first_open(bars: &ChartQuote) -> f64 {
    bars.open
        .iter()
        .filter_map(|value| *value)
        .find(|value| *value > 0.0)
        .unwrap_or(0.0)
}

fn intraday_points(timestamps: &[i64], bars: &ChartQuote) -> Vec<PricePoint> {
    timestamps
        .iter()
        .enumerate()
        .filter_map(|(idx, timestamp)| {
            let close = bars.close.get(idx).copied().flatten()?;
            if *timestamp <= 0 || close <= 0.0 {
                return None;
            }
            let open = option_f64(&bars.open, idx);
            let high = option_f64(&bars.high, idx);
            let low = option_f64(&bars.low, idx);
            Some(PricePoint {
                time: Utc.timestamp_opt(*timestamp, 0).single()?,
                open: first_non_zero(&[open, close]),
                high: first_non_zero(&[high, open, close]),
                low: first_non_zero(&[low, open, close]),
                close,
                volume: option_i64(&bars.volume, idx),
            })
        })
        .collect()
}

fn price_range(points: &[PricePoint]) -> (f64, f64) {
    let mut min_y = f64::MAX;
    let mut max_y = f64::MIN;
    for point in points {
        if point.close <= 0.0 {
            continue;
        }
        min_y = min_y.min(point.low.min(point.close));
        max_y = max_y.max(point.high.max(point.close));
    }
    if min_y == f64::MAX {
        (0.0, 0.0)
    } else {
        (min_y, max_y)
    }
}

pub(crate) fn line_baseline(quote: &Quote) -> Option<f64> {
    if quote.range != ChartRange::Day {
        return quote.intraday.first().map(|p| p.close);
    }
    [quote.previous_close, quote.open]
        .into_iter()
        .find(|price| price.is_finite() && *price > 0.0)
}

pub(crate) fn padded_price_range(points: &[PricePoint], baseline: Option<f64>) -> (f64, f64) {
    let (mut min_y, mut max_y) = price_range(points);
    if let Some(price) = baseline {
        min_y = min_y.min(price);
        max_y = max_y.max(price);
    }
    if min_y == max_y {
        (min_y - 1.0, max_y + 1.0)
    } else {
        let pad = (max_y - min_y) * 0.06;
        (min_y - pad, max_y + pad)
    }
}

pub(crate) fn time_label(points: &[PricePoint], x: f64, range: ChartRange) -> String {
    if points.is_empty() {
        return String::new();
    }
    let idx = x.round().clamp(0.0, (points.len() - 1) as f64) as usize;
    points[idx]
        .time
        .with_timezone(&Local)
        .format(if range == ChartRange::Day {
            "%H:%M"
        } else {
            "%b %d"
        })
        .to_string()
}

pub(crate) fn chart_points(quote: &Quote, hours_mode: ChartHoursMode) -> &[PricePoint] {
    if quote.range == ChartRange::Day
        && chart_uses_market_hours(hours_mode)
        && let Some((start, end)) = regular_session_index_bounds(quote)
    {
        return &quote.intraday[start..=end];
    }
    &quote.intraday
}

fn chart_uses_market_hours(hours_mode: ChartHoursMode) -> bool {
    match hours_mode {
        ChartHoursMode::MarketSession => true,
        ChartHoursMode::FullDay => false,
    }
}

fn regular_session_index_bounds(quote: &Quote) -> Option<(usize, usize)> {
    if quote.intraday.len() < 2 {
        return None;
    }

    let metadata_start = quote.regular_start.and_then(|regular_start| {
        quote
            .intraday
            .iter()
            .position(|point| point.time >= regular_start)
    });
    let metadata_end = quote.regular_end.and_then(|regular_end| {
        quote
            .intraday
            .iter()
            .rposition(|point| point.time <= regular_end)
    });
    let volume_start = first_regular_volume_index(quote);
    let volume_end = last_regular_volume_index(quote);

    let start = match (metadata_start, volume_start) {
        (Some(metadata), Some(volume)) => metadata.max(volume),
        (Some(metadata), None) => metadata,
        (None, Some(volume)) => volume,
        (None, None) => return None,
    };
    let end = match (metadata_end, volume_end) {
        (Some(metadata), Some(volume)) => metadata.min(volume),
        (Some(metadata), None) => metadata,
        (None, Some(volume)) => volume,
        (None, None) => quote.intraday.len() - 1,
    };

    (end > start).then_some((start, end))
}

fn first_regular_volume_index(quote: &Quote) -> Option<usize> {
    quote.intraday.iter().position(|point| point.volume > 0)
}

fn last_regular_volume_index(quote: &Quote) -> Option<usize> {
    quote.intraday.iter().rposition(|point| point.volume > 0)
}

fn local_hms(time: Option<DateTime<Utc>>) -> String {
    time.map(|time| {
        time.with_timezone(&Local)
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    })
    .unwrap_or_else(|| "--".to_string())
}

pub(crate) fn price_with_currency(quote: &Quote) -> String {
    let mut price = money(quote.regular_market_price);
    if !quote.currency.is_empty() && price != "--" {
        price.push(' ');
        price.push_str(&quote.currency);
    }
    price
}

fn post_market_price_with_currency(quote: &Quote) -> String {
    let mut price = money(quote.post_market_price.unwrap_or(0.0));
    if !quote.currency.is_empty() && price != "--" {
        price.push(' ');
        price.push_str(&quote.currency);
    }
    price
}

fn has_active_post_market(quote: &Quote) -> bool {
    if quote.regular_end.is_none_or(|end| Utc::now() <= end) {
        return false;
    }
    has_post_market_quote(quote)
}

pub(crate) fn has_post_market_quote(quote: &Quote) -> bool {
    let Some(post_time) = quote.post_market_time else {
        return false;
    };
    let Some(post_price) = quote.post_market_price else {
        return false;
    };
    post_price > 0.0
        && quote
            .market_time
            .is_none_or(|market_time| post_time > market_time)
}

pub(crate) fn money(value: f64) -> String {
    if value == 0.0 {
        "--".to_string()
    } else {
        format!("{value:.2}")
    }
}

pub(crate) fn compact_int(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.abs();
    for (suffix, unit) in [
        ("T", 1_000_000_000_000_i64),
        ("B", 1_000_000_000_i64),
        ("M", 1_000_000_i64),
        ("K", 1_000_i64),
    ] {
        if value >= unit {
            return format!("{sign}{:.2}{suffix}", value as f64 / unit as f64);
        }
    }
    format!("{sign}{value}")
}

fn truncate_plain(value: &str, width: usize) -> String {
    if value.chars().count() <= width {
        value.to_string()
    } else {
        value.chars().take(width).collect()
    }
}

pub(crate) fn detail_rows(quote: &Quote) -> Vec<(&'static str, String, Option<&'static str>)> {
    let price_style = price_css_class(quote.regular_market_price, quote.open);
    let change_style = percent_css_class(quote.regular_market_percent);
    let mut rows = vec![
        ("Price", price_with_currency(quote), Some(price_style)),
        (
            "Change",
            format!(
                "{:+.2} ({:+.2}%)",
                quote.regular_market_change, quote.regular_market_percent
            ),
            Some(change_style),
        ),
        ("Open", money(quote.open), None),
        ("Previous", money(quote.previous_close), None),
        (
            "Day",
            format!("{} - {}", money(quote.day_low), money(quote.day_high)),
            None,
        ),
        (
            "52W",
            format!(
                "{} - {}",
                money(quote.fifty_two_week_low),
                money(quote.fifty_two_week_high)
            ),
            None,
        ),
        ("Volume", compact_int(quote.volume), None),
        ("Updated", local_hms(quote.market_time), None),
        (
            "Bars",
            format!("{} x {INTRADAY_INTERVAL}", quote.intraday.len()),
            None,
        ),
        ("Exchange", quote.exchange.clone(), None),
    ];
    if has_active_post_market(quote) {
        rows.insert(
            2,
            (
                "After Hours",
                format!(
                    "{}  {:+.2} ({:+.2}%)",
                    post_market_price_with_currency(quote),
                    quote.post_market_change.unwrap_or(0.0),
                    quote.post_market_percent.unwrap_or(0.0),
                ),
                Some(percent_css_class(quote.post_market_percent.unwrap_or(0.0))),
            ),
        );
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_requests_share_limit_and_preserve_order_and_errors() {
        use std::io::{BufRead, BufReader, Write};
        use std::net::TcpListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::Instant;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = Url::parse(&format!("http://{}/chart", listener.local_addr().unwrap())).unwrap();
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let server_peak = peak.clone();
        let server = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut workers = Vec::new();
            while workers.len() < 9 {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        let active = active.clone();
                        let peak = server_peak.clone();
                        workers.push(std::thread::spawn(move || {
                            socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                            let mut reader = BufReader::new(socket.try_clone().unwrap());
                            let mut request = String::new();
                            reader.read_line(&mut request).unwrap();
                            loop {
                                let mut line = String::new();
                                reader.read_line(&mut line).unwrap();
                                if line == "\r\n" || line.is_empty() { break; }
                            }
                            let count = active.fetch_add(1, Ordering::SeqCst) + 1;
                            peak.fetch_max(count, Ordering::SeqCst);
                            // Keep requests overlapping and finish the first quote last.
                            let delay = if request.contains("/SLOW?") { 80 } else { 20 };
                            std::thread::sleep(Duration::from_millis(delay));
                            let (status, body) = if request.contains("/BAD?") {
                                ("429 Too Many Requests", "limited")
                            } else {
                                ("200 OK", r#"{"chart":{"result":[{"meta":{"regularMarketPrice":123},"indicators":{}}]}}"#)
                            };
                            active.fetch_sub(1, Ordering::SeqCst);
                            write!(socket, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                        }));
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                        assert!(Instant::now() < deadline, "missing HTTP requests");
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err(error) => panic!("{error}"),
                }
            }
            for worker in workers {
                worker.join().unwrap();
            }
        });

        let mut client = QuoteClient::new().unwrap();
        client.chart_url = url;
        // Avoid machine proxy settings affecting a local transport test.
        client.client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(2))
            .build()
            .unwrap();
        let symbols: Vec<String> = ["SLOW", "BAD", "C", "D", "E", "F"].map(String::from).into();
        let quote = quote_with_points(Vec::new());
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let (quotes, histories) = runtime.block_on(async {
            futures_util::join!(
                fetch_quotes(&client, &symbols),
                futures_util::future::join_all((0..3).map(|_| fetch_history(
                    &client,
                    &quote,
                    ChartRange::Month
                )))
            )
        });
        server.join().unwrap();
        let quotes = quotes.unwrap();
        assert_eq!(
            quotes.iter().map(|q| &q.requested).collect::<Vec<_>>(),
            symbols.iter().collect::<Vec<_>>()
        );
        assert_eq!(quotes[1].error.as_deref(), Some("rate limited by yahoo"));
        for (index, quote) in quotes.iter().enumerate().filter(|(index, _)| *index != 1) {
            assert!(quote.error.is_none(), "quote {index}: {:?}", quote.error);
            assert_eq!(quote.regular_market_price, 123.);
        }
        assert!(
            histories
                .into_iter()
                .all(|result| result.unwrap().range == ChartRange::Month)
        );
        assert!((2..=4).contains(&peak.load(Ordering::SeqCst)));
    }

    #[test]
    fn historical_ranges_keep_all_sessions_and_use_starting_price() {
        for range in ChartRange::ALL
            .into_iter()
            .filter(|r| *r != ChartRange::Day)
        {
            let mut q = quote_with_points(vec![
                point(1, 90., 100),
                point(1441, 95., 200),
                point(2881, 100., 300),
            ]);
            q.range = range;
            q.regular_start = Some(utc(2880));
            q.regular_end = Some(utc(3000));
            assert_eq!(chart_points(&q, ChartHoursMode::MarketSession).len(), 3);
            assert_eq!(line_baseline(&q), Some(90.));
            assert_eq!(
                time_label(&q.intraday, 0., range),
                q.intraday[0]
                    .time
                    .with_timezone(&Local)
                    .format("%b %d")
                    .to_string()
            );
            assert!(crate::chart::chart_tooltip_text(&q, &q.intraday[0], "Price").contains("Nov"));
        }
    }

    #[test]
    fn market_session_fallback_skips_premarket_prefix() {
        let quote = quote_with_points(vec![
            point(1, 100.0, 0),
            point(2, 101.0, 0),
            point(3, 102.0, 500),
            point(4, 103.0, 600),
            point(5, 104.0, 700),
            point(6, 105.0, 0),
        ]);

        let market_points = chart_points(&quote, ChartHoursMode::MarketSession);
        assert_eq!(market_points.len(), 3);
        assert_eq!(market_points[0].time, utc(3));
        assert_eq!(market_points[2].time, utc(5));

        let full_day_points = chart_points(&quote, ChartHoursMode::FullDay);
        assert_eq!(full_day_points.len(), 6);
        assert_eq!(full_day_points[0].time, utc(1));
    }

    #[test]
    fn market_session_intersects_broad_metadata_with_volume_span() {
        let mut quote = quote_with_points(vec![
            point(1, 100.0, 0),
            point(2, 101.0, 0),
            point(3, 102.0, 500),
            point(4, 103.0, 600),
            point(5, 104.0, 700),
            point(6, 105.0, 0),
        ]);
        quote.regular_start = Some(utc(1));
        quote.regular_end = Some(utc(6));

        let market_points = chart_points(&quote, ChartHoursMode::MarketSession);
        assert_eq!(market_points.len(), 3);
        assert_eq!(market_points[0].time, utc(3));
        assert_eq!(market_points[2].time, utc(5));
    }

    #[test]
    fn fidelity_trade_menu_is_stock_only() {
        let mut quote = quote_with_points(Vec::new());
        quote.instrument_type = "EQUITY".to_string();
        assert!(can_trade_at_fidelity(&quote));

        quote.instrument_type = "CRYPTOCURRENCY".to_string();
        assert!(!can_trade_at_fidelity(&quote));

        quote.instrument_type = "FUTURE".to_string();
        assert!(!can_trade_at_fidelity(&quote));

        quote.instrument_type = String::new();
        quote.symbol = "ES=F".to_string();
        assert!(!can_trade_at_fidelity(&quote));

        quote.symbol = "BTC-USD".to_string();
        assert!(!can_trade_at_fidelity(&quote));
    }

    #[test]
    fn gap_up_line_uses_previous_close_even_when_price_is_below_open() {
        let mut quote = quote_with_points(vec![point(1, 103.0, 10), point(2, 104.0, 20)]);
        quote.open = 105.0;
        for (previous, expected) in [(100.0, 100.0), (0.0, 105.0)] {
            quote.previous_close = previous;
            let baseline = line_baseline(&quote);
            assert_eq!(baseline, Some(expected));
            let (low, high) = padded_price_range(&quote.intraday, baseline);
            assert!(low < expected && expected < high);
        }
    }

    #[test]
    fn fixed_quotes_render_in_both_modes_and_sessions() {
        use super::super::chart::draw_chart;
        use plotters_backend::{
            BackendColor, BackendCoord, BackendStyle, BackendTextStyle, DrawingBackend,
            DrawingErrorKind,
        };
        /// Records the colours of everything drawn.
        struct Recorder<'a>(&'a mut Vec<BackendColor>);
        type Outcome = std::result::Result<(), DrawingErrorKind<std::io::Error>>;
        impl DrawingBackend for Recorder<'_> {
            type ErrorType = std::io::Error;
            fn get_size(&self) -> (u32, u32) {
                (540, 280)
            }
            fn ensure_prepared(&mut self) -> Outcome {
                Ok(())
            }
            fn present(&mut self) -> Outcome {
                Ok(())
            }
            fn draw_pixel(&mut self, _: BackendCoord, color: BackendColor) -> Outcome {
                self.0.push(color);
                Ok(())
            }
            fn draw_rect<S: BackendStyle>(
                &mut self,
                _: BackendCoord,
                _: BackendCoord,
                style: &S,
                _: bool,
            ) -> Outcome {
                self.0.push(style.color());
                Ok(())
            }
            fn draw_text<T: BackendTextStyle>(
                &mut self,
                _: &str,
                _: &T,
                _: BackendCoord,
            ) -> Outcome {
                Ok(())
            }
            fn estimate_text_size<T: BackendTextStyle>(
                &self,
                text: &str,
                _: &T,
            ) -> std::result::Result<(u32, u32), DrawingErrorKind<std::io::Error>> {
                Ok((text.len() as u32 * 7, 10))
            }
        }
        for flat in [false, true] {
            let mut q = quote_with_points(
                (0..9)
                    .map(|i| {
                        point(
                            i,
                            if flat { 101. } else { 98. + i as f64 },
                            if flat { 0 } else { 100 * i },
                        )
                    })
                    .collect(),
            );
            q.regular_start = Some(utc(2));
            q.regular_end = Some(utc(7));
            for mode in [ChartMode::Line, ChartMode::Candles] {
                for hours in [ChartHoursMode::MarketSession, ChartHoursMode::FullDay] {
                    let mut colors = vec![];
                    draw_chart(Recorder(&mut colors), &q, mode, hours).unwrap();
                    // Something coloured, not just the grey background and grid.
                    assert!(colors.iter().any(|c| c.rgb.0 != c.rgb.2));
                }
            }
        }
    }

    #[test]
    fn shared_watchlist_round_trips_and_reports_save_failures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tickers/tickers.yaml");
        let mut cfg = load_config(&path).unwrap();
        assert_eq!(cfg.refresh, DEFAULT_REFRESH);
        cfg.symbols = vec![" msft, aapl,MSFT ".into()];
        cfg.refresh = Duration::from_millis(1500);
        save_config(&path, &cfg).unwrap();
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded.symbols, ["AAPL", "MSFT"]);
        assert_eq!(loaded.refresh, cfg.refresh);
        assert!(save_config(&path.join("invalid"), &cfg).is_err());
    }

    #[test]
    fn money_and_compact_int_format_values() {
        assert_eq!(money(0.0), "--");
        assert_eq!(money(1234.5), "1234.50");
        assert_eq!(money(-7.5), "-7.50");

        assert_eq!(compact_int(0), "0");
        assert_eq!(compact_int(999), "999");
        assert_eq!(compact_int(1000), "1.00K");
        assert_eq!(compact_int(1_500_000), "1.50M");
        assert_eq!(compact_int(2_300_000_000_000), "2.30T");
        assert_eq!(compact_int(-1500), "-1.50K");
    }

    #[test]
    fn parses_and_formats_durations() {
        for (text, seconds) in [
            ("15s", 15.0),
            ("90", 90.0),
            ("1500ms", 1.5),
            ("2m", 120.0),
            ("1.5h", 5400.0),
        ] {
            assert_eq!(
                parse_duration(text).unwrap().as_secs_f64(),
                seconds,
                "{text}"
            );
        }
        // format_duration normalises to whole seconds or milliseconds.
        assert_eq!(format_duration(Duration::from_secs(15)), "15s");
        assert_eq!(format_duration(Duration::from_millis(1500)), "1500ms");
        for invalid in ["", "abc", "0s", "-5s", "10x"] {
            assert!(parse_duration(invalid).is_err(), "{invalid}");
        }
    }

    fn quote_with_points(intraday: Vec<PricePoint>) -> Quote {
        Quote {
            requested: "TEST".into(),
            symbol: "TEST".to_string(),
            instrument_type: "EQUITY".to_string(),
            exchange: "NMS".to_string(),
            regular_market_price: 104.0,
            regular_market_change: 1.0,
            regular_market_percent: 0.97,
            post_market_price: None,
            post_market_change: None,
            post_market_percent: None,
            post_market_time: None,
            previous_close: 103.0,
            open: 102.0,
            day_high: 105.0,
            day_low: 100.0,
            fifty_two_week_high: 110.0,
            fifty_two_week_low: 90.0,
            volume: 1_800,
            market_time: Some(utc(5)),
            regular_start: None,
            regular_end: None,
            currency: "USD".to_string(),
            intraday,
            range: ChartRange::Day,
            error: None,
        }
    }

    fn point(minute: i64, close: f64, volume: i64) -> PricePoint {
        PricePoint {
            time: utc(minute),
            open: close,
            high: close,
            low: close,
            close,
            volume,
        }
    }

    fn utc(minute: i64) -> DateTime<Utc> {
        Utc.timestamp_opt(1_700_000_000 + minute * 60, 0)
            .single()
            .unwrap()
    }
}
