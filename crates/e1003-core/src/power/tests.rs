use proptest::prelude::*;

use super::*;

const TODAY: Date = Date {
    year: 2031,
    month: 2,
    day: 14,
};
const NOW: u64 = 1_928_838_605;
const HASH: u64 = 0x1234_5678_9abc_def0;

fn input() -> BootInput {
    BootInput {
        wake: Wake::Timer,
        today: Some(TODAY),
        now: NOW,
        cache: Some(CacheInfo {
            month: TODAY.month(),
            last_good: NOW - 60,
        }),
        state_hash: HASH,
        counters: RefreshCounters {
            partials: 3,
            last_init_day: Some(TODAY),
            shown_hash: Some(HASH),
        },
    }
}

#[test]
fn boot_phase_order_matches_issue_105() {
    for plan in [
        BootAction::WaitForNetwork,
        BootAction::DrawCache,
        BootAction::TouchOnly,
    ] {
        let phases = boot_phases(plan);
        assert!(wifi_off_before_draw_after_fetch(phases), "{plan:?}");
        assert!(draw_cache_before_wifi(phases), "{plan:?}");
        let off = phases
            .iter()
            .position(|&p| p == BootPhase::WifiOff)
            .unwrap();
        let idle = phases.iter().position(|&p| p == BootPhase::Idle).unwrap();
        assert!(off < idle, "{plan:?}");
    }
    let wait = boot_phases(BootAction::WaitForNetwork);
    assert!(wait.contains(&BootPhase::DrawAfterFetch));
    assert!(wifi_off_before_draw_after_fetch(wait));
}

#[test]
fn ota_comes_after_the_boot_draw_issue_119() {
    for plan in [
        BootAction::WaitForNetwork,
        BootAction::DrawCache,
        BootAction::TouchOnly,
    ] {
        let phases = boot_phases(plan);
        assert!(phases.contains(&BootPhase::Ota), "{plan:?}");
        assert!(ota_after_draw(phases), "{plan:?}");
        let ota = phases.iter().position(|&p| p == BootPhase::Ota).unwrap();
        let idle = phases.iter().position(|&p| p == BootPhase::Idle).unwrap();
        assert!(ota < idle, "{plan:?}");
    }
    assert!(!ota_after_draw(&[
        BootPhase::WifiUse,
        BootPhase::Ota,
        BootPhase::WifiOff,
        BootPhase::DrawAfterFetch,
    ]));
    assert!(!ota_after_draw(&[BootPhase::Ota, BootPhase::DrawCache]));
}

#[test]
fn draw_cache_changed_hash_inserts_draw_after_fetch_issue_126() {
    let phases = boot_phases_for(BootAction::DrawCache, true);
    assert!(phases.contains(&BootPhase::DrawAfterFetch));
    assert!(wifi_off_before_draw_after_fetch(phases));
    assert!(ota_after_draw(phases));
    let off = phases
        .iter()
        .position(|&p| p == BootPhase::WifiOff)
        .unwrap();
    let draw = phases
        .iter()
        .position(|&p| p == BootPhase::DrawAfterFetch)
        .unwrap();
    let ota = phases.iter().position(|&p| p == BootPhase::Ota).unwrap();
    assert!(off < draw, "DrawAfterFetch after Wi-Fi off");
    assert!(draw < ota, "DrawAfterFetch before Ota");
}

#[test]
fn draw_cache_same_hash_skips_draw_after_fetch_issue_126() {
    let phases = boot_phases_for(BootAction::DrawCache, false);
    assert!(!phases.contains(&BootPhase::DrawAfterFetch));
    assert!(ota_after_draw(phases));
    assert_eq!(phases, boot_phases(BootAction::DrawCache));
}

#[test]
fn body_changed_flag_only_affects_draw_cache_issue_126() {
    assert_eq!(
        boot_phases_for(BootAction::WaitForNetwork, true),
        boot_phases_for(BootAction::WaitForNetwork, false)
    );
    assert_eq!(
        boot_phases_for(BootAction::TouchOnly, true),
        boot_phases_for(BootAction::TouchOnly, false)
    );
}

#[test]
fn fetch_body_changed_compares_both_hashes_issue_126() {
    assert!(fetch_body_changed(Some(HASH), Some(HASH + 1)));
    assert!(!fetch_body_changed(Some(HASH), Some(HASH)));
    assert!(!fetch_body_changed(Some(HASH), None));
    assert!(!fetch_body_changed(None, Some(HASH)));
}

#[test]
fn needs_draw_after_fetch_follows_the_boot_plan_issue_126() {
    assert!(needs_draw_after_fetch(
        BootAction::WaitForNetwork,
        Wake::Button,
        Some(HASH),
        Some(HASH)
    ));
    assert!(needs_draw_after_fetch(
        BootAction::DrawCache,
        Wake::Button,
        Some(HASH),
        Some(HASH + 1)
    ));
    assert!(!needs_draw_after_fetch(
        BootAction::DrawCache,
        Wake::Button,
        Some(HASH),
        Some(HASH)
    ));
    assert!(!needs_draw_after_fetch(
        BootAction::TouchOnly,
        Wake::Button,
        Some(HASH),
        Some(HASH + 1)
    ));
}

#[test]
fn timer_wake_always_draws_after_fetch_issue_190() {
    assert!(needs_draw_after_fetch(
        BootAction::TouchOnly,
        Wake::Timer,
        Some(HASH),
        Some(HASH)
    ));
    assert!(needs_draw_after_fetch(
        BootAction::DrawCache,
        Wake::Timer,
        Some(HASH),
        Some(HASH)
    ));
}

#[test]
fn shown_and_fresh_waits_for_touch() {
    assert_eq!(boot_plan(&input()), BootAction::TouchOnly);
}

#[test]
fn no_clock_or_no_cache_waits_for_network() {
    assert_eq!(
        boot_plan(&BootInput {
            today: None,
            ..input()
        }),
        BootAction::WaitForNetwork
    );
    assert_eq!(
        boot_plan(&BootInput {
            cache: None,
            ..input()
        }),
        BootAction::WaitForNetwork
    );
    let never = Some(CacheInfo {
        month: TODAY.month(),
        last_good: 0,
    });
    assert_eq!(
        boot_plan(&BootInput {
            cache: never,
            ..input()
        }),
        BootAction::WaitForNetwork
    );
}

#[test]
fn cache_of_another_month_waits_for_network() {
    let jan = Some(CacheInfo {
        month: Month {
            year: 2031,
            month: 1,
        },
        last_good: NOW - 60,
    });
    assert_eq!(
        boot_plan(&BootInput {
            cache: jan,
            ..input()
        }),
        BootAction::WaitForNetwork
    );
}

#[test]
fn other_hash_or_old_cache_draws_the_cache() {
    assert_eq!(
        boot_plan(&BootInput {
            state_hash: HASH + 1,
            ..input()
        }),
        BootAction::DrawCache
    );
    let unknown = RefreshCounters {
        shown_hash: None,
        ..input().counters
    };
    assert_eq!(
        boot_plan(&BootInput {
            counters: unknown,
            ..input()
        }),
        BootAction::DrawCache
    );
    let old = Some(CacheInfo {
        month: TODAY.month(),
        last_good: NOW - FRESH_S,
    });
    assert_eq!(
        boot_plan(&BootInput {
            cache: old,
            ..input()
        }),
        BootAction::DrawCache
    );
}

#[test]
fn power_on_always_draws() {
    assert_eq!(
        boot_plan(&BootInput {
            wake: Wake::PowerOn,
            ..input()
        }),
        BootAction::DrawCache
    );
    assert_eq!(
        boot_plan(&BootInput {
            wake: Wake::Button,
            ..input()
        }),
        BootAction::TouchOnly
    );
}

#[test]
fn freshness_edges() {
    assert!(cache_fresh(NOW - FRESH_S + 1, NOW));
    assert!(!cache_fresh(NOW - FRESH_S, NOW));
    assert!(cache_fresh(NOW, NOW));
    assert!(!cache_fresh(NOW + 1, NOW), "fetch time in the future");
    assert!(!cache_fresh(0, NOW));
}

#[test]
fn ext1_wake_reason_maps_gpio4_bit() {
    assert_eq!(ext1_wake_reason(ASK_WAKE_MASK), Ext1WakeReason::AskButton);
    assert_eq!(
        ext1_wake_log_line(Ext1WakeReason::AskButton),
        Some("wake: ask-button")
    );
}

#[test]
fn ext1_wake_reason_none_when_mask_empty() {
    assert_eq!(ext1_wake_reason(0), Ext1WakeReason::None);
    assert_eq!(ext1_wake_log_line(Ext1WakeReason::None), None);
}

#[test]
fn ext1_wake_reason_unknown_for_other_bits() {
    assert_eq!(ext1_wake_reason(1 << 3), Ext1WakeReason::Unknown);
    assert_eq!(ext1_wake_log_line(Ext1WakeReason::Unknown), None);
}

#[test]
fn sleep_after_idle_time() {
    assert!(!sleep_due(1000, 1000 + IDLE_S * 1000 - 1));
    assert!(sleep_due(1000, 1000 + IDLE_S * 1000));
    assert!(!sleep_due(5000, 1000), "input after now");
    assert_eq!(WAKE_EVERY_S, 1800);
}

#[test]
fn state_round_trip_and_layout() {
    let c = input().counters;
    let bytes = encode_state(&c);
    assert_eq!(
        bytes.get(..8),
        Some(&[0xE1, 3, 3, 0xEF, 0x07, 2, 14, 0][..])
    );
    assert_eq!(decode_state(&bytes), c);
    assert_eq!(
        decode_state(&encode_state(&RefreshCounters::default())),
        RefreshCounters::default()
    );
}

#[test]
fn bad_state_is_cold_boot() {
    let mut bytes = encode_state(&input().counters);
    assert_eq!(
        decode_state(bytes.get(..15).unwrap()),
        RefreshCounters::default()
    );
    assert_eq!(decode_state(&[]), RefreshCounters::default());
    if let Some(m) = bytes.first_mut() {
        *m = 0;
    }
    assert_eq!(decode_state(&bytes), RefreshCounters::default());
}

#[test]
fn bad_day_in_state_is_dropped() {
    let mut bytes = encode_state(&input().counters);
    if let Some(day) = bytes.get_mut(6) {
        *day = 30; // 30 February
    }
    let c = decode_state(&bytes);
    assert_eq!(c.last_init_day, None);
    assert_eq!(c.shown_hash, Some(HASH));
}

proptest! {
    #[test]
    fn any_counters_round_trip(
        partials: u8,
        day in proptest::option::of((2000u16..2100, 1u8..=12, 1u8..=28)),
        hash: Option<u64>,
    ) {
        let c = RefreshCounters {
            partials,
            last_init_day: day.map(|(year, month, day)| Date { year, month, day }),
            shown_hash: hash,
        };
        prop_assert_eq!(decode_state(&encode_state(&c)), c);
    }

    #[test]
    fn decode_never_panics(bytes in proptest::collection::vec(any::<u8>(), 0..=20)) {
        let _ = decode_state(&bytes);
    }
}
