//! Status tokens in event titles (e1003-calendar `docs/data-contract.md`, title rules).
//!
//! The server keeps each status token in `title`: text in square brackets with no `:`, for
//! example `[ODWOŁANA]`. There is no separate field. [`parse`] removes the tokens and gives
//! the clean title and the statuses, so the day list shows a status by style, not by text.
#[cfg(test)]
mod tests;

use alloc::string::String;
use alloc::vec::Vec;

/// Token words (upper case) that mean "cancelled".
const CANCELLED_WORDS: [&str; 4] = ["ODWOŁANA", "ODWOŁANE", "ODWOŁANY", "ODWOŁANO"];

/// The meaning of one status token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// `ODWOŁANA`, `ODWOŁANE`, `ODWOŁANY` or `ODWOŁANO` in any case.
    Cancelled,
    /// Any other token, without the brackets and the outer spaces.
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
    /// The clean title: no tokens, one space between words, no space at the ends.
    pub text: String,
    /// The statuses of the tokens, in title order.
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
    let mut rest = title;
    while let Some((before, token, after)) = next_token(rest) {
        text.push_str(before);
        text.push(' ');
        statuses.push(Status::of(token));
        rest = after;
    }
    text.push_str(rest);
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

/// The text before the first token of `s`, the token (trimmed), and the text after it.
fn next_token(s: &str) -> Option<(&str, &str, &str)> {
    s.match_indices('[').find_map(|(open, _)| token_at(s, open))
}

/// The token whose `[` is at byte `open` of `s`, if the bracket opens a token.
fn token_at(s: &str, open: usize) -> Option<(&str, &str, &str)> {
    let inside = s.get(open + 1..)?;
    let close = inside.find(']')?;
    let token = inside.get(..close)?.trim();
    let valid = !token.is_empty() && !token.contains([':', '[']);
    valid.then_some((s.get(..open)?, token, inside.get(close + 1..)?))
}
