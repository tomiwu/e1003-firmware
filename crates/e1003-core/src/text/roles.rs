/// A font file and weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Face {
    SerifBold,
    SansRegular,
    SansSemiBold,
    SansBold,
}

/// A text role on the screen. Each role has one face and one pixel size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FontId {
    MonthTitle,
    ButtonToday,
    DayHeader,
    Quote,
    QuoteMark,
    BioTitle,
    Weekday,
    Day,
    DayToday,
    TimeStart,
    TimeEnd,
    EventTitle,
    AllDay,
    Badge,
    Author,
    BioBody,
    TempTop,
    ChartHour,
    ChartMinmax,
    Wind,
    WeatherNowFull,
    WeatherNowCompact,
    WeatherNowLine,
    PayName,
    PayDue,
    PayAmount,
    PayCount,
    CardTitle,
    CardTitleFull,
    CardAmount,
    CardAmountFull,
    CardSub,
    CardSubFull,
    CardDate,
    PayLabel,
    ButtonPaid,
}

/// Face, pixel size and characters of one role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    pub id: FontId,
    pub face: Face,
    pub px: u16,
    pub chars: &'static str,
}

pub const POLISH: &str = "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ";
pub const ASCII: &str = " !\"#$%&'()*+,-./0123456789:;<=>?@ABCDEFGHIJKLMNOPQRSTUVWXYZ[\\]^_`abcdefghijklmnopqrstuvwxyz{|}~";
pub const EXTRA: &str = "„”–—…·°−«»‹›";
const DIGITS: &str = "0123456789";
const TIME: &str = "0123456789:Cały dzień";
const TIME_END: &str = "0123456789:–";
const TEMP: &str = "0123456789-−° ";
const AMOUNT: &str = "0123456789, zł";
const DATE: &str = "0123456789. acdegijklmoprstuwyzśź";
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
