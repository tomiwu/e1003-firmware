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

/// Lower-widget view for `nav:` logs (issue #206).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavView {
    /// Quote of the day.
    Quote,
    /// Icon-only clothes view.
    Clothes,
    /// Hourly meteogram.
    Meteogram,
}

/// Why the lower widget changed (issue #206).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavChangeReason {
    /// User tapped a control.
    Tap,
    /// Timer wake after a data fetch.
    TimerRefresh,
    /// Cold start or boot paint.
    Boot,
    /// Home button or idle return.
    Home,
    /// No dress set; the meteogram opened instead.
    NoDress,
    /// No hourly weather; the view returned to the quote.
    NoWeather,
}

impl From<LowerWidgetResetReason> for NavChangeReason {
    fn from(value: LowerWidgetResetReason) -> Self {
        match value {
            LowerWidgetResetReason::Tap => Self::Tap,
            LowerWidgetResetReason::TimerRefresh => Self::TimerRefresh,
            LowerWidgetResetReason::Boot => Self::Boot,
            LowerWidgetResetReason::Home => Self::Home,
        }
    }
}

impl LowerWidgetView {
    /// The `nav:` view name for this lower choice.
    #[must_use]
    pub const fn nav_view(self) -> NavView {
        match self {
            Self::Quote => NavView::Quote,
            Self::Clothes => NavView::Clothes,
            Self::Meteogram => NavView::Meteogram,
        }
    }
}

/// Log text when the lower widget view changes.
#[must_use]
pub const fn nav_view_log(view: NavView, reason: NavChangeReason) -> &'static str {
    match (view, reason) {
        (NavView::Quote, NavChangeReason::Tap) => "nav: view quote (reason tap)",
        (NavView::Quote, NavChangeReason::TimerRefresh) => "nav: view quote (reason timer-refresh)",
        (NavView::Quote, NavChangeReason::Boot) => "nav: view quote (reason boot)",
        (NavView::Quote, NavChangeReason::Home) => "nav: view quote (reason home)",
        (NavView::Quote, NavChangeReason::NoDress) => "nav: view quote (reason no-dress)",
        (NavView::Quote, NavChangeReason::NoWeather) => "nav: view quote (reason no-weather)",
        (NavView::Clothes, NavChangeReason::Tap) => "nav: view clothes (reason tap)",
        (NavView::Clothes, NavChangeReason::TimerRefresh) => {
            "nav: view clothes (reason timer-refresh)"
        }
        (NavView::Clothes, NavChangeReason::Boot) => "nav: view clothes (reason boot)",
        (NavView::Clothes, NavChangeReason::Home) => "nav: view clothes (reason home)",
        (NavView::Clothes, NavChangeReason::NoDress) => "nav: view clothes (reason no-dress)",
        (NavView::Clothes, NavChangeReason::NoWeather) => "nav: view clothes (reason no-weather)",
        (NavView::Meteogram, NavChangeReason::Tap) => "nav: view meteogram (reason tap)",
        (NavView::Meteogram, NavChangeReason::TimerRefresh) => {
            "nav: view meteogram (reason timer-refresh)"
        }
        (NavView::Meteogram, NavChangeReason::Boot) => "nav: view meteogram (reason boot)",
        (NavView::Meteogram, NavChangeReason::Home) => "nav: view meteogram (reason home)",
        (NavView::Meteogram, NavChangeReason::NoDress) => "nav: view meteogram (reason no-dress)",
        (NavView::Meteogram, NavChangeReason::NoWeather) => {
            "nav: view meteogram (reason no-weather)"
        }
    }
}

/// Log text when the lower widget resets to the quote.
#[must_use]
pub fn lower_widget_log_line(reason: LowerWidgetResetReason) -> &'static str {
    nav_view_log(NavView::Quote, reason.into())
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
