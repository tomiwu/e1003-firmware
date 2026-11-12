use super::*;

#[test]
fn normal_and_dense_splits_match_mockup_heights() {
    let few = right_column_layout(8, false);
    assert_eq!(few.split, RightColumnSplit::Normal);
    assert_eq!(few.list.h, LIST_NORMAL_H);
    assert_eq!(few.lower.h, LOWER_NORMAL_H);
    assert_eq!(
        few.list.y + few.list.h + few.lower.h,
        LIST_TOP + RIGHT_STACK_H
    );

    let dense = right_column_layout(9, false);
    assert_eq!(dense.split, RightColumnSplit::Dense);
    assert_eq!(dense.list.h, LIST_DENSE_H);
    assert_eq!(dense.lower.h, LOWER_DENSE_H);

    assert_eq!(few.split.label(), "2/3");
    assert_eq!(dense.split.label(), "3/4");
}

#[test]
fn threshold_is_named_and_nine_events_use_dense_split() {
    assert_eq!(DENSE_SPLIT_EVENT_THRESHOLD, 9);
    assert_eq!(
        right_column_layout(8, false).split,
        RightColumnSplit::Normal
    );
    assert_eq!(right_column_layout(9, false).split, RightColumnSplit::Dense);
    assert_eq!(
        right_column_layout(10, false).split,
        RightColumnSplit::Dense
    );
}

#[test]
fn slot_content_sits_below_the_rule_line() {
    let lower = right_column_layout(3, false).lower;
    let slot = slot_content_rect(lower);
    assert_eq!(slot.y, lower.y + 4);
    assert_eq!(slot.h, lower.h - 4);
}

#[test]
fn dense_day_quote_uses_three_quarters_split() {
    let col = right_column_layout(10, false);
    assert_eq!(col.split, RightColumnSplit::Dense);
    assert_eq!(col.list.h, LIST_DENSE_H);
    assert_eq!(col.lower.h, LOWER_DENSE_H);
}

#[test]
fn dense_day_with_weather_view_uses_two_thirds_split() {
    let col = right_column_layout(10, true);
    assert_eq!(col.split, RightColumnSplit::Normal);
    assert_eq!(col.list.h, LIST_NORMAL_H);
    assert_eq!(col.lower.h, LOWER_NORMAL_H);
}

#[test]
fn split_reason_and_log_lines() {
    assert_eq!(
        split_reason(10, false),
        SplitReason::DenseQuote,
        "dense day, quote"
    );
    assert_eq!(
        split_reason(10, true),
        SplitReason::DenseWeather,
        "dense day, weather"
    );
    assert_eq!(split_reason(5, false), SplitReason::Normal);
    assert_eq!(split_reason(5, true), SplitReason::Normal);
    assert_eq!(
        split_log_line(SplitReason::DenseQuote),
        "split 3/4 (reason dense-quote)"
    );
    assert_eq!(
        split_log_line(SplitReason::DenseWeather),
        "split 2/3 (reason dense-weather)"
    );
    assert_eq!(
        split_log_line(SplitReason::Normal),
        "split 2/3 (reason normal)"
    );
}
