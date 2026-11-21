#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

const CANCELLED_WORDS: [&str; 4] = ["ODWOŁANA", "ODWOŁANE", "ODWOŁANY", "ODWOŁANO"];

/// The meaning of one status token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    Cancelled,
    Other(String),
}

impl Status {
    fn of(token: &str) -> Self {
        let upper = token.to_uppercase();
        if CANCELLED_WORDS.contains(&upper.as_str()) {
            Self::Cancelled
        } else {
            Self::Other(String::from(token))
        }
    }
}

/// A title with its status tokens removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    pub text: String,
    pub statuses: Vec<Status>,
}

impl Title {
    /// True when a token means "cancelled".
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.statuses.contains(&Status::Cancelled)
    }

    /// The [`Status::Other`] tokens, in title order.
    pub fn tags(&self) -> impl Iterator<Item = &str> {
        self.statuses.iter().filter_map(|s| match s {
            Status::Other(token) => Some(token.as_str()),
            Status::Cancelled => None,
        })
    }
}

/// Removes the status tokens from `title`.
#[must_use]
pub fn parse(title: &str) -> Title {
    let mut text = String::new();
    let mut statuses = Vec::new();
    for chunk in title.split_inclusive(']') {
        if let Some((before, token)) = split_token(chunk) {
            text.push_str(before);
            text.push(' ');
            statuses.push(Status::of(token));
        } else {
            text.push_str(chunk);
        }
    }
    Title {
        text: text.split_whitespace().collect::<Vec<_>>().join(" "),
        statuses,
    }
}

/// True when `title` has a "cancelled" token.
#[must_use]
pub fn is_cancelled(title: &str) -> bool {
    parse(title).is_cancelled()
}

fn split_token(chunk: &str) -> Option<(&str, &str)> {
    let (before, inside) = chunk.strip_suffix(']')?.rsplit_once('[')?;
    Some((before, inside.trim())).filter(|&(_, token)| is_token(token))
}

fn is_token(inside: &str) -> bool {
    !inside.is_empty() && !inside.contains(':')
}
