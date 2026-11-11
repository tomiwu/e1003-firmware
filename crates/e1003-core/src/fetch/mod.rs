//! Data fetch and cache format (issue 021). Pure code: the firmware gives an [`HttpGet`].
//!
//! URL: `<server_url>/data.json?month=YYYY-MM`. The body may be at most [`MAX_BODY`] bytes.
//! The cache is one header line `e1003 1 <YYYY-MM> <last_good>` and then the body.
//! `last_good` is the Unix time (UTC seconds) of the fetch.

#[cfg(test)]
mod tests;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::clock;
use crate::contract::{self, ContractError, Data, Month};

/// Largest accepted body, in bytes.
pub const MAX_BODY: usize = 16_384;
/// Version of the cache format.
pub const CACHE_VERSION: u8 = 1;
/// First word of the cache header.
const CACHE_MAGIC: &str = "e1003";
/// Longest cache header line, without the line feed.
const MAX_HEADER: usize = 64;

/// The answer of an HTTP GET.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    /// HTTP status code.
    pub status: u16,
    /// Body; at most `max` bytes, see [`HttpGet::get`].
    pub body: Vec<u8>,
    /// Value of the HTTP `Date` response header, when the client captured it.
    pub date: Option<Vec<u8>>,
}

/// Network failures of an HTTP GET.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetError {
    /// No connection to the server.
    Connect,
    /// No answer in time.
    Timeout,
    /// The body has more than the limit.
    TooLarge,
}

/// HTTP GET. The firmware uses `EspHttpConnection`; tests use a fake.
pub trait HttpGet {
    /// GETs `url`. Reads at most `max` body bytes.
    ///
    /// # Errors
    /// [`NetError::TooLarge`] when the body has more than `max` bytes.
    fn get(&mut self, url: &str, max: usize) -> Result<Response, NetError>;
}

/// Why a fetch gave no new data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FetchError {
    /// Network failure.
    Net(NetError),
    /// The server answered with a status other than 200.
    Status(u16),
    /// The body is not valid contract JSON.
    Contract(ContractError),
    /// The body is for a different month.
    WrongMonth,
}

impl FetchError {
    /// True when the server was not reached: the status bar shows the offline icon.
    /// For all other errors the server answered, but the data is old: the cached data stays
    /// and the stale icon shows when it is older than `status::STALE_AFTER_S`.
    #[must_use]
    pub fn offline(&self) -> bool {
        matches!(self, Self::Net(NetError::Connect | NetError::Timeout))
    }
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Net(NetError::Connect) => f.write_str("no connection"),
            Self::Net(NetError::Timeout) => f.write_str("timeout"),
            Self::Net(NetError::TooLarge) => write!(f, "body larger than {MAX_BODY} B"),
            Self::Status(code) => write!(f, "HTTP status {code}"),
            Self::Contract(e) => write!(f, "bad data: {e}"),
            Self::WrongMonth => f.write_str("data for a different month"),
        }
    }
}

/// `YYYY-MM`.
#[must_use]
pub fn month_text(month: Month) -> String {
    format!("{:04}-{:02}", month.year, month.month)
}

/// The data URL for `month`. A slash at the end of `server_url` is removed.
#[must_use]
pub fn data_url(server_url: &str, month: Month) -> String {
    format!(
        "{}/data.json?month={}",
        server_url.trim_end_matches('/'),
        month_text(month)
    )
}

/// Parsed month GET: contract data, raw body, and optional HTTP `Date`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchResult {
    /// Parsed contract JSON.
    pub data: Data,
    /// Raw body (for the cache).
    pub body: Vec<u8>,
    /// Wall time from the response `Date` header, when present and valid.
    pub http_date: Option<clock::DateTime>,
}

/// GETs and parses the data of `month`.
///
/// # Errors
/// See [`FetchError`].
pub fn fetch(
    http: &mut impl HttpGet,
    server_url: &str,
    month: Month,
    fetch_hour: u8,
) -> Result<FetchResult, FetchError> {
    let response = http
        .get(&data_url(server_url, month), MAX_BODY)
        .map_err(FetchError::Net)?;
    if response.status != 200 {
        return Err(FetchError::Status(response.status));
    }
    if response.body.len() > MAX_BODY {
        return Err(FetchError::Net(NetError::TooLarge));
    }
    let data = contract::parse_with_fetch_hour(&response.body, Some(fetch_hour))
        .map_err(FetchError::Contract)?;
    if data.month != month {
        return Err(FetchError::WrongMonth);
    }
    let http_date = response.date.as_deref().and_then(clock::parse_http_date);
    Ok(FetchResult {
        data,
        body: response.body,
        http_date,
    })
}

/// A cache entry read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cached<'a> {
    /// Month of the data.
    pub month: Month,
    /// Unix time (UTC seconds) of the fetch.
    pub last_good: u64,
    /// The body as fetched.
    pub body: &'a [u8],
}

/// Problems with a cache entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheError {
    /// No header line or not an `e1003` cache.
    NoHeader,
    /// A different cache version.
    Version,
    /// A bad header field.
    BadField,
    /// The body is larger than [`MAX_BODY`].
    TooLarge,
}

/// Cache bytes for `body`.
#[must_use]
pub fn encode_cache(month: Month, last_good: u64, body: &[u8]) -> Vec<u8> {
    let header = format!(
        "{CACHE_MAGIC} {CACHE_VERSION} {} {last_good}\n",
        month_text(month)
    );
    let mut out = Vec::with_capacity(header.len() + body.len());
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(body);
    out
}

/// Reads cache bytes. The body is not parsed here.
///
/// # Errors
/// See [`CacheError`].
pub fn decode_cache(bytes: &[u8]) -> Result<Cached<'_>, CacheError> {
    let end = bytes
        .iter()
        .take(MAX_HEADER + 1)
        .position(|&b| b == b'\n')
        .ok_or(CacheError::NoHeader)?;
    let (header, rest) = bytes.split_at(end);
    let body = rest.get(1..).unwrap_or_default();
    let header = core::str::from_utf8(header).map_err(|_| CacheError::NoHeader)?;
    let mut words = header.split(' ');
    if words.next() != Some(CACHE_MAGIC) {
        return Err(CacheError::NoHeader);
    }
    let version: u8 = words
        .next()
        .and_then(|w| w.parse().ok())
        .ok_or(CacheError::BadField)?;
    if version != CACHE_VERSION {
        return Err(CacheError::Version);
    }
    let month = words
        .next()
        .and_then(Month::parse)
        .ok_or(CacheError::BadField)?;
    let last_good: u64 = words
        .next()
        .and_then(|w| w.parse().ok())
        .ok_or(CacheError::BadField)?;
    if words.next().is_some() {
        return Err(CacheError::BadField);
    }
    if body.len() > MAX_BODY {
        return Err(CacheError::TooLarge);
    }
    Ok(Cached {
        month,
        last_good,
        body,
    })
}
