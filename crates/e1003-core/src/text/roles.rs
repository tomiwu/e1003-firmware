//! Font roles of UI spec v6.0, section 2: face, pixel size and the characters each role needs.
//!
//! `xtask fonts` reads [`ROLES`] and rasterises one strike for each face and size.

/// A font file and weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    /// IBM Plex Serif Bold 700.
    SerifBold,
    /// DM Sans Regular 400.
    SansRegular,
    /// DM Sans semi-bold 600.
    SansSemiBold,
    /// DM Sans Bold 700.
    SansBold,
}

/// A text role on the screen. Each role has one face and one pixel size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FontId {
    /// Month name above the grid.
    MonthTitle,
    /// Label of the "today" button.
    ButtonToday,
    /// Header of another day.
    DayHeader,
    /// Quote text.
    Quote,
    /// Opening quote mark.
    QuoteMark,
    /// Bio title.
    BioTitle,
    /// Weekday column headers.
    Weekday,
    /// Day numbers in the grid.
    Day,
    /// Today's day number.
    DayToday,
    /// Event start time.
    TimeStart,
    /// Event end time.
    TimeEnd,
    /// Event title.
    EventTitle,
    /// Reserved atlas strike (day list all-day rows use [`FontId::TimeStart`]).
    AllDay,
    /// Calendar badge letter and the `!` of the exam badge.
    Badge,
    /// Quote author.
    Author,
    /// Bio text.
    BioBody,
    /// Temperature in the top bar.
    TempTop,
    /// Hours (`HH:00`) under the weather chart.
    ChartHour,
    /// Min and max at their hours in the weather chart.
    ChartMinmax,
    /// Wind speed.
    Wind,
    /// Now temperature in the full home weather block.
    WeatherNowFull,
    /// Now temperature in the compact home weather block.
    WeatherNowCompact,
    /// Now temperature in the line home weather block.
    WeatherNowLine,
    /// Payment name.
    PayName,
    /// Payment due date.
    PayDue,
    /// Payment amount.
    PayAmount,
    /// Payment counter in the preview.
    PayCount,
    /// Title on the QR card.
    CardTitle,
    /// Title on the full QR card.
    CardTitleFull,
    /// Amount on the QR card.
    CardAmount,
    /// Amount on the full QR card.
    CardAmountFull,
    /// Recipient on the QR card.
    CardSub,
    /// Recipient on the full QR card.
    CardSubFull,
    /// Date next to the status icon on the QR card.
    CardDate,
    /// Kicker above a collapsed payment (`Do zapłaty`).
    PayLabel,
    /// Label of the "paid" button.
    ButtonPaid,
}

/// Face, pixel size and characters of one role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    /// The role.
    pub id: FontId,
    /// The font file and weight.
    pub face: Face,
    /// Pixel size (em height).
    pub px: u16,
    /// The characters that the role can draw.
    pub chars: &'static str,
}

/// Letters of the Polish alphabet that are not in ASCII.
pub const POLISH: &str = "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ";
/// Printable ASCII.
pub const ASCII: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
/// Punctuation and signs outside ASCII.
pub const EXTRA: &str = "„”–—…·°−«»‹›";
/// Digits.
const DIGITS: &str = "0123456789";
/// Start-time digits and the all-day label in the time column (`Cały dzień`).
const TIME: &str = "0123456789:Cały dzień";
/// End times: times and the dash of the one-line form `10:00–11:30`.
const TIME_END: &str = "0123456789:–";
/// Temperatures.
const TEMP: &str = "0123456789-−° ";
/// Amounts.
const AMOUNT: &str = "0123456789, zł";
/// Due dates in words (issue 217): digits, `dziś`, `jutro` and short month names.
const DATE: &str = "0123456789. acdegijklmoprstuwyzśź";
/// Text roles: [`ASCII`] + [`POLISH`] + [`EXTRA`].
const FULL: &str = concat!(
    " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~",
    "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ",
    "„”–—…·°−«»‹›"
);

const fn role(id: FontId, face: Face, px: u16, chars: &'static str) -> Role {
    Role {
        id,
        face,
        px,
        chars,
    }
}

/// All roles, in [`FontId`] order.
pub const ROLES: [Role; 36] = {
    use Face::{SansBold as B, SansRegular as R, SansSemiBold as S, SerifBold as P};
    use FontId as F;
    [
        role(F::MonthTitle, B, 60, FULL),
        role(F::ButtonToday, B, 48, FULL),
        role(F::DayHeader, P, 56, FULL),
        role(F::Quote, B, 56, FULL),
        role(F::QuoteMark, B, 120, "„"),
        role(F::BioTitle, B, 44, FULL),
        role(F::Weekday, B, 44, "PWŚCSN"),
        role(F::Day, R, 48, DIGITS),
        role(F::DayToday, B, 48, DIGITS),
        role(F::TimeStart, B, 52, TIME),
        role(F::TimeEnd, B, 44, TIME_END),
        role(F::EventTitle, R, 52, FULL),
        role(F::AllDay, S, 44, FULL),
        role(F::Badge, B, 36, "MAT!"),
        role(F::Author, S, 40, FULL),
        role(F::BioBody, R, 44, FULL),
        role(F::TempTop, B, 60, TEMP),
        role(F::ChartHour, B, 48, "0123456789:"),
        role(F::ChartMinmax, R, 40, "0123456789-−° m."),
        role(F::Wind, B, 48, "0123456789 km/h"),
        role(F::WeatherNowFull, B, 72, TEMP),
        role(F::WeatherNowCompact, B, 56, TEMP),
        role(F::WeatherNowLine, B, 40, TEMP),
        role(F::PayName, S, 48, FULL),
        role(F::PayDue, R, 40, DATE),
        role(F::PayAmount, B, 52, AMOUNT),
        role(F::PayCount, B, 48, DIGITS),
        role(F::CardTitle, S, 52, FULL),
        role(F::CardTitleFull, S, 60, FULL),
        role(F::CardAmount, B, 68, AMOUNT),
        role(F::CardAmountFull, B, 84, AMOUNT),
        role(F::CardSub, R, 36, FULL),
        role(F::CardSubFull, R, 40, FULL),
        role(F::CardDate, R, 48, DATE),
        role(F::PayLabel, B, 48, FULL),
        role(F::ButtonPaid, B, 44, "Zapłacone"),
    ]
};
