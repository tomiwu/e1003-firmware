//! HTTP GET for core `fetch` (issue 021), with `EspHttpConnection`. Plain HTTP, 10 s timeout.

use std::time::{Duration, Instant};

use e1003_core::fetch::{HttpGet, NetError, Response};
use esp_idf_svc::http::Method;
use esp_idf_svc::http::client::{Configuration, EspHttpConnection};

use crate::wifi_config::HTTP_TIMEOUT_S;

/// GETs with a new connection for each request.
pub struct EspGet;

fn timeout() -> Duration {
    Duration::from_secs(HTTP_TIMEOUT_S)
}

/// A failure before the timeout is a connection problem; at or after it, a timeout.
fn net_error(start: Instant) -> NetError {
    if start.elapsed() >= timeout() {
        NetError::Timeout
    } else {
        NetError::Connect
    }
}

impl HttpGet for EspGet {
    fn get(&mut self, url: &str, max: usize) -> Result<Response, NetError> {
        let start = Instant::now();
        let config = Configuration {
            timeout: Some(timeout()),
            ..Configuration::default()
        };
        let mut conn = EspHttpConnection::new(&config).map_err(|_| NetError::Connect)?;
        conn.initiate_request(Method::Get, url, &[])
            .map_err(|_| net_error(start))?;
        conn.initiate_response().map_err(|_| net_error(start))?;
        let status = conn.status();
        let date = conn.header("Date").map(|s| s.as_bytes().to_vec());
        let mut body = Vec::with_capacity(max.min(4096));
        let mut chunk = [0u8; 1024];
        loop {
            let n = conn.read(&mut chunk).map_err(|_| net_error(start))?;
            if n == 0 {
                break;
            }
            let part = chunk.get(..n).unwrap_or_default();
            if body.len() + part.len() > max {
                return Err(NetError::TooLarge);
            }
            body.extend_from_slice(part);
            if start.elapsed() >= timeout() {
                return Err(NetError::Timeout);
            }
        }
        Ok(Response { status, body, date })
    }
}
