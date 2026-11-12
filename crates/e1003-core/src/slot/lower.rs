//! Lower widget view state (issue 190).

/// What the user chose for the lower widget below the day list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LowerWidgetView {
    /// Quote of the day (default).
    #[default]
    Quote,
    /// "Jak się ubrać" (when the contract provides it).
    Clothes,
    /// 24 h meteogram opened from the top bar.
    Meteogram,
}

impl LowerWidgetView {
    /// True when the 24 h meteogram is the selected lower widget.
    #[must_use]
    pub const fn is_meteogram(self) -> bool {
        matches!(self, Self::Meteogram)
    }

    /// True when the dress view is the selected lower widget.
    #[must_use]
    pub const fn is_clothes(self) -> bool {
        matches!(self, Self::Clothes)
    }

    /// True when clothes or the meteogram is open (issue #193).
    #[must_use]
    pub const fn is_weather_view(self) -> bool {
        matches!(self, Self::Clothes | Self::Meteogram)
    }
}

/// Why the lower widget returned to the quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowerWidgetResetReason {
    /// Close control or default-view tap.
    Tap,
    /// Timer wake after a data fetch.
    TimerRefresh,
    /// Cold start or boot paint.
    Boot,
    /// Home button or idle return.
    Home,
}

/// Log text when the lower widget resets to the quote.
#[must_use]
pub const fn lower_widget_log_line(reason: LowerWidgetResetReason) -> &'static str {
    match reason {
        LowerWidgetResetReason::Tap => "lower widget: quote (reason tap)",
        LowerWidgetResetReason::TimerRefresh => "lower widget: quote (reason timer-refresh)",
        LowerWidgetResetReason::Boot => "lower widget: quote (reason boot)",
        LowerWidgetResetReason::Home => "lower widget: quote (reason home)",
    }
}

/// Sets the lower widget to [`LowerWidgetView::Quote`]. Returns `true` when it changed.
#[must_use]
pub fn reset_lower_to_quote(lower: &mut LowerWidgetView, _reason: LowerWidgetResetReason) -> bool {
    if *lower == LowerWidgetView::Quote {
        return false;
    }
    *lower = LowerWidgetView::Quote;
    true
}
