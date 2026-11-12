//! Dress contract parse tests. Invented data only.

use super::{DressIcon, DressItem};
use crate::contract::{Date, parse as parse_body};

const TODAY: Date = Date {
    year: 2031,
    month: 3,
    day: 10,
};

#[test]
fn fixture_parses_four_dress_items() {
    let body = include_bytes!("../../../tests/fixtures/valid/dress-four.json");
    let data = parse_body(body).unwrap();
    let dress = data.dress.as_ref().expect("dress block");
    assert_eq!(dress.date, TODAY);
    assert_eq!(dress.temp_c, 3);
    assert_eq!(dress.items.len(), 4);
    assert_eq!(
        dress.items,
        [
            DressItem {
                icon: DressIcon::Jacket,
                take: true
            },
            DressItem {
                icon: DressIcon::Hat,
                take: true
            },
            DressItem {
                icon: DressIcon::Gloves,
                take: false
            },
            DressItem {
                icon: DressIcon::Umbrella,
                take: false
            },
        ]
    );
}

#[test]
fn body_without_dress_still_parses() {
    let data = parse_body(br#"{"v":1,"month":"2031-03","events":[]}"#).unwrap();
    assert_eq!(data.dress, None);
}

#[test]
fn wrong_date_is_stored_but_not_for_today() {
    let data = parse_body(
        br#"{"v":1,"month":"2031-03","events":[],"dress":{"date":"2031-03-11","items":[{"icon":"hat","take":true}]}}"#,
    )
    .unwrap();
    let dress = data.dress.as_ref().unwrap();
    assert_eq!(dress.date.day, 11);
    assert!(super::for_today(data.dress.as_ref(), TODAY).is_none());
}
