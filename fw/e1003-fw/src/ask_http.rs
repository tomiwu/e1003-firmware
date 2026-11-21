//! The ask client transport (#288, PRD voice-ask section 10): core `AskTransport` on
//! `EspHttpConnection`. A `POST` without `Content-Length` sends a chunked body: each `write`
//! is one chunk, and `initiate_response` sends the zero-length chunk (the end-of-audio marker)
//! and reads the status line and headers. The response body is read in parts. The token never
//! goes into a log line; log `Stream::log_line` and `ClientError` only.

use std::time::{Duration, Instant};

use e1003_core::ask::client::{self, AskTransport, Net};
use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use esp_idf_svc::sys::{ESP_ERR_HTTP_EAGAIN, EspError};

use crate::wifi_config;

/// NVS key (namespace [`wifi_config::NAMESPACE`]) of the ask Bearer token (VA-D13).
pub const KEY_ASK_TOKEN: &str = "ask_token";
/// Longest wait of one socket call. A read waits in steps of this length until its deadline.
const IO_TIMEOUT: Duration = Duration::from_millis(500);

/// The server base URL and the ask token from NVS, when both are set and valid.
pub fn settings(nvs: &EspDefaultNvsPartition) -> Option<(String, String)> {
    let store = EspNvs::<NvsDefault>::new(nvs.clone(), wifi_config::NAMESPACE, false).ok()?;
    let mut url_buf = [0u8; wifi_config::MAX_SERVER_URL + 1];
    let url = store
        .get_str(wifi_config::KEY_SERVER_URL, &mut url_buf)
        .ok()??;
    let mut token_buf = [0u8; client::MAX_TOKEN + 1];
    let token = store.get_str(KEY_ASK_TOKEN, &mut token_buf).ok()??;
    (wifi_config::server_url_ok(url) && client::token_ok(token))
        .then(|| (url.to_owned(), token.to_owned()))
}

/// A random value for the `X-Ask-Id` (core `ask_id` makes the 8 hex digits).
#[allow(unsafe_code)] // A C call; see the SAFETY comment.
pub fn random() -> u32 {
    // SAFETY: `esp_random` has no arguments and only reads the hardware random number generator.
    unsafe { esp_idf_svc::sys::esp_random() }
}

/// One ask request on `EspHttpConnection`. A new `begin` opens a new connection (the retry).
pub struct EspAsk {
    epoch: Instant,
    conn: Option<EspHttpConnection>,
}

impl EspAsk {
    /// A transport whose clock counts ms from `epoch` (the clock of the session).
    pub fn new(epoch: Instant) -> Self {
        Self { epoch, conn: None }
    }

    fn conn(&mut self) -> Result<&mut EspHttpConnection, Net> {
        self.conn.as_mut().ok_or(Net::Failed)
    }
}

fn ms_since(epoch: Instant) -> u64 {
    u64::try_from(epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// A socket wait that ended without data (`ESP_ERR_HTTP_EAGAIN`, also as a negative code).
fn again(e: &EspError) -> bool {
    e.code() == ESP_ERR_HTTP_EAGAIN || e.code() == -ESP_ERR_HTTP_EAGAIN
}

impl AskTransport for EspAsk {
    fn begin(&mut self, url: &str, headers: &[(&str, &str)]) -> Result<(), Net> {
        self.conn = None;
        let config = Configuration {
            timeout: Some(IO_TIMEOUT),
            ..Configuration::default()
        };
        let mut conn = EspHttpConnection::new(&config).map_err(|_| Net::Failed)?;
        conn.initiate_request(Method::Post, url, headers)
            .map_err(|_| Net::Failed)?;
        self.conn = Some(conn);
        Ok(())
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), Net> {
        self.conn()?.write(chunk).map(drop).map_err(|_| Net::Failed)
    }

    fn finish(&mut self, deadline_ms: u64) -> Result<u16, Net> {
        let epoch = self.epoch;
        let conn = self.conn()?;
        match conn.initiate_response() {
            Ok(()) => Ok(conn.status()),
            Err(_) if ms_since(epoch) >= deadline_ms => Err(Net::Timeout),
            Err(_) => Err(Net::Failed),
        }
    }

    fn read(&mut self, buf: &mut [u8], deadline_ms: u64) -> Result<usize, Net> {
        let epoch = self.epoch;
        let conn = self.conn()?;
        loop {
            match conn.read(buf) {
                Ok(n) => return Ok(n),
                Err(_) if ms_since(epoch) >= deadline_ms => return Err(Net::Timeout),
                Err(e) if again(&e) => {}
                Err(_) => return Err(Net::Failed),
            }
        }
    }

    fn now_ms(&self) -> u64 {
        ms_since(self.epoch)
    }
}
