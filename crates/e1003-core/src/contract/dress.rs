//! The optional server `dress` block (issue #147 contract shape, calendar #81).

use alloc::string::String;
use alloc::vec::Vec;

use serde::Deserialize;
use serde_json::Value;

use super::Date;
use super::raw::scaled;

/// Most clothing icons in one payload.
pub const MAX_DRESS_ITEMS: usize = 12;

/// One icon from the calendar #84 set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DressIcon {
    Jacket,
    Hat,
    Gloves,
    Umbrella,
    Raincoat,
    Scarf,
    Boots,
    Sunglasses,
    Layer,
    Shorts,
    Tshirt,
    Backpack,
}

impl DressIcon {
    /// Parses one server icon id. Unknown ids are `None`.
    #[must_use]
    pub fn parse(id: &str) -> Option<Self> {
        match id {
            "jacket" => Some(Self::Jacket),
            "hat" => Some(Self::Hat),
            "gloves" => Some(Self::Gloves),
            "umbrella" => Some(Self::Umbrella),
            "raincoat" => Some(Self::Raincoat),
            "scarf" => Some(Self::Scarf),
            "boots" => Some(Self::Boots),
            "sunglasses" => Some(Self::Sunglasses),
            "layer" => Some(Self::Layer),
            "shorts" => Some(Self::Shorts),
            "tshirt" => Some(Self::Tshirt),
            "backpack" => Some(Self::Backpack),
            _ => None,
        }
    }
}

/// One row in the dress icon set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DressItem {
    /// Which picture to draw.
    pub icon: DressIcon,
    /// True when the item is recommended (filled card).
    pub take: bool,
}

/// Parsed `dress` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dress {
    /// The day the set is for.
    pub date: Date,
    /// Temperature shown in the view, in whole °C.
    pub temp_c: i16,
    /// Icons in server order.
    pub items: Vec<DressItem>,
}

#[derive(Deserialize)]
struct DressBlock {
    date: String,
    #[serde(default)]
    temp_c: Option<f64>,
    items: Vec<DressItemBlock>,
}

#[derive(Deserialize)]
struct DressItemBlock {
    icon: String,
    take: bool,
}

/// The dress block when it is for `today` and has at least one item.
#[must_use]
pub fn for_today(dress: Option<&Dress>, today: Date) -> Option<&Dress> {
    let dress = dress?;
    if dress.date != today || dress.items.is_empty() {
        return None;
    }
    Some(dress)
}

/// Parses the optional top-level `dress` value.
#[must_use]
pub fn parse(value: Option<Value>, warnings: &mut u8) -> Option<Dress> {
    let block = value?;
    let Ok(block) = serde_json::from_value::<DressBlock>(block) else {
        *warnings = warnings.saturating_add(1);
        return None;
    };
    let Some(date) = Date::parse(&block.date) else {
        *warnings = warnings.saturating_add(1);
        return None;
    };
    let temp_c = block
        .temp_c
        .and_then(|t| scaled(t, 1.0, -99.0, 99.0))
        .unwrap_or(0);
    let mut items = Vec::new();
    for row in block.items {
        let Some(icon) = DressIcon::parse(&row.icon) else {
            *warnings = warnings.saturating_add(1);
            continue;
        };
        if items.len() >= MAX_DRESS_ITEMS {
            break;
        }
        items.push(DressItem {
            icon,
            take: row.take,
        });
    }
    if items.is_empty() {
        *warnings = warnings.saturating_add(1);
        return None;
    }
    Some(Dress {
        date,
        temp_c,
        items,
    })
}

#[cfg(test)]
#[path = "dress/tests.rs"]
mod tests;
