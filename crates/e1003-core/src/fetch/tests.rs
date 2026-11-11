//! Tests of the fetch and cache format. Invented data only.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use proptest::prelude::*;

use super::*;

const EMPTY: &[u8] = br#"{"month": "2031-02", "events": []}"#;
const FEB: Month = Month {
    year: 2031,
    month: 2,
};
const SERVER: &str = "http://test.invalid:8080";

/// Gives one answer and keeps the asked URL.
struct Fake {
    answer: Result<Response, NetError>,
    asked: Vec<(String, usize)>,
}

impl Fake {
    fn ok(status: u16, body: &[u8]) -> Self {
        Self::ok_with_date(status, body, None)
    }

    fn ok_with_date(status: u16, body: &[u8], date: Option<&[u8]>) -> Self {
        Self {
            answer: Ok(Response {
                status,
                body: body.to_vec(),
                date: date.map(<[u8]>::to_vec),
            }),
            asked: Vec::new(),
        }
    }

    fn err(e: NetError) -> Self {
        Self {
            answer: Err(e),
            asked: Vec::new(),
        }
    }
}

impl HttpGet for Fake {
    fn get(&mut self, url: &str, max: usize) -> Result<Response, NetError> {
        self.asked.push((url.into(), max));
        self.answer.clone()
    }
}

#[test]
fn url_has_the_month_and_no_double_slash() {
    let want = "http://test.invalid:8080/data.json?month=2031-02";
    assert_eq!(data_url(SERVER, FEB), want);
    assert_eq!(data_url("http://test.invalid:8080/", FEB), want);
    assert_eq!(
        month_text(Month {
            year: 2031,
            month: 11
        }),
        "2031-11"
    );
}

#[test]
fn good_fetch_gives_data_and_body() {
    let mut http = Fake::ok(200, EMPTY);
    let (data, body, http_date) = fetch(&mut http, SERVER, FEB, 10).unwrap();
    assert_eq!(data.month, FEB);
    assert_eq!(body, EMPTY);
    assert!(http_date.is_none());
    assert_eq!(http.asked, vec![(data_url(SERVER, FEB), MAX_BODY)]);
}

#[test]
fn fetch_returns_parsed_http_date() {
    let header = b"Sun, 01 Feb 2031 10:00:00 GMT";
    let mut http = Fake::ok_with_date(200, EMPTY, Some(header));
    let (_, _, date) = fetch(&mut http, SERVER, FEB, 10).unwrap();
    assert_eq!(
        date,
        Some(crate::clock::DateTime {
            date: crate::contract::Date {
                year: 2031,
                month: 2,
                day: 1,
            },
            time: crate::contract::Time {
                hour: 10,
                minute: 0,
            },
            second: 0,
        })
    );
}

#[test]
fn errors_map_to_offline_or_stale() {
    let cases = [
        (
            Fake::err(NetError::Connect),
            FetchError::Net(NetError::Connect),
            true,
        ),
        (
            Fake::err(NetError::Timeout),
            FetchError::Net(NetError::Timeout),
            true,
        ),
        (
            Fake::err(NetError::TooLarge),
            FetchError::Net(NetError::TooLarge),
            false,
        ),
        (Fake::ok(404, b""), FetchError::Status(404), false),
        (Fake::ok(500, EMPTY), FetchError::Status(500), false),
        (
            Fake::ok(200, b"{"),
            FetchError::Contract(ContractError::Json { line: 1, column: 1 }),
            false,
        ),
    ];
    for (mut http, want, offline) in cases {
        let got = fetch(&mut http, SERVER, FEB, 0).unwrap_err();
        assert_eq!(got, want);
        assert_eq!(got.offline(), offline, "{got}");
    }
}

#[test]
fn other_month_is_rejected() {
    let mut http = Fake::ok(200, EMPTY);
    let march = Month {
        year: 2031,
        month: 3,
    };
    assert_eq!(
        fetch(&mut http, SERVER, march, 0).unwrap_err(),
        FetchError::WrongMonth
    );
}

#[test]
fn body_over_the_limit_is_rejected_even_from_a_bad_fake() {
    let big = vec![b' '; MAX_BODY + 1];
    let mut http = Fake::ok(200, &big);
    assert_eq!(
        fetch(&mut http, SERVER, FEB, 0).unwrap_err(),
        FetchError::Net(NetError::TooLarge)
    );
}

#[test]
fn cache_header_is_one_text_line() {
    let bytes = encode_cache(FEB, 1_927_000_000, EMPTY);
    let head = b"e1003 1 2031-02 1927000000\n";
    assert_eq!(bytes.get(..head.len()), Some(&head[..]));
    assert_eq!(bytes.get(head.len()..), Some(EMPTY));
}

#[test]
fn cache_round_trip() {
    let bytes = encode_cache(FEB, 42, EMPTY);
    let cached = decode_cache(&bytes).unwrap();
    assert_eq!(
        cached,
        Cached {
            month: FEB,
            last_good: 42,
            body: EMPTY
        }
    );
    assert!(contract::parse(cached.body).is_ok());
}

#[test]
fn bad_cache_is_rejected() {
    let cases: [(&[u8], CacheError); 9] = [
        (b"", CacheError::NoHeader),
        (b"e1003 1 2031-02 42", CacheError::NoHeader),
        (b"other 1 2031-02 42\n{}", CacheError::NoHeader),
        (b"e1003 2 2031-02 42\n{}", CacheError::Version),
        (b"e1003 x 2031-02 42\n{}", CacheError::BadField),
        (b"e1003 1 2031-13 42\n{}", CacheError::BadField),
        (b"e1003 1 2031-02 -1\n{}", CacheError::BadField),
        (b"e1003 1 2031-02 42 9\n{}", CacheError::BadField),
        (b"e1003 1 2031-02\n{}", CacheError::BadField),
    ];
    for (bytes, want) in cases {
        assert_eq!(decode_cache(bytes), Err(want), "{bytes:?}");
    }
}

#[test]
fn long_first_line_is_no_header() {
    let mut bytes = vec![b'a'; 200];
    bytes.push(b'\n');
    assert_eq!(decode_cache(&bytes), Err(CacheError::NoHeader));
}

#[test]
fn cache_body_over_the_limit_is_rejected() {
    let bytes = encode_cache(FEB, 1, &vec![b' '; MAX_BODY + 1]);
    assert_eq!(decode_cache(&bytes), Err(CacheError::TooLarge));
}

proptest! {
    #[test]
    fn any_cache_round_trips(
        year in 2000u16..=2099,
        month in 1u8..=12,
        last_good: u64,
        body in proptest::collection::vec(any::<u8>(), 0..=256),
    ) {
        let m = Month { year, month };
        let bytes = encode_cache(m, last_good, &body);
        let cached = decode_cache(&bytes).unwrap();
        prop_assert_eq!(cached, Cached { month: m, last_good, body: &body });
    }

    #[test]
    fn decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..=128)) {
        let _ = decode_cache(&bytes);
    }
}
