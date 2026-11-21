/// What the user chose for the lower widget below the day list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LowerWidgetView {
    #[default]
    Quote,
    Clothes,
    Meteogram,
}

impl LowerWidgetView {
    #[must_use]
    pub const fn is_meteogram(self) -> bool {
        matches!(self, Self::Meteogram)
    }

    #[must_use]
    pub const fn is_clothes(self) -> bool {
        matches!(self, Self::Clothes)
    }

    #[must_use]
    pub const fn is_weather_view(self) -> bool {
        matches!(self, Self::Clothes | Self::Meteogram)
    }
}

/// Why the lower widget returned to the quote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LowerWidgetResetReason {
    Tap,
    TimerRefresh,
    Boot,
    Home,
}

/// Lower-widget view for `nav:` logs (issue #206).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavView {
    Quote,
    Clothes,
    Meteogram,
}

/// Why the lower widget changed (issue #206).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavChangeReason {
    Tap,
    TimerRefresh,
    Boot,
    Home,
    NoDress,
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
    #[must_use]
    pub const fn nav_view(self) -> NavView {
        match self {
            Self::Quote => NavView::Quote,
            Self::Clothes => NavView::Clothes,
            Self::Meteogram => NavView::Meteogram,
        }
    }
}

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
