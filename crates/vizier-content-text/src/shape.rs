//! Clause shapes whose words a dialect supplies.
//!
//! Each function finds the structure of one clause shape (an operand between an
//! opening and a closing phrase, two operands around an infix, a trigger event
//! around its subject) using the rows the calling game declares. Base names no
//! phrase; the game admits the operands (design/rules-text-grammar.md).

use crate::grammar::{Row, longest_prefix, longest_suffix};

/// `<opening><operand><closing>` with a non-empty operand: the opening row's
/// value, the operand and the closing row's value. The longest rows win.
#[must_use]
pub fn framed<'r, 'a, A, B>(
    text: &'a str,
    openings: &'r [Row<A>],
    closings: &'r [Row<B>],
) -> Option<(&'r A, &'a str, &'r B)> {
    let (opening, rest) = longest_prefix(openings, text)?;
    let (operand, closing) = longest_suffix(closings, rest)?;
    (!operand.is_empty()).then_some((opening, operand, closing))
}

/// `<left><infix><right>` at the first infix occurrence, both sides non-empty.
#[must_use]
pub fn infix<'r, 'a, T>(text: &'a str, rows: &'r [Row<T>]) -> Option<(&'a str, &'r T, &'a str)> {
    let (left, value, right) = crate::grammar::split_first(rows, text)?;
    (!left.is_empty() && !right.is_empty()).then_some((left, value, right))
}

/// `<name><infix><rest>` for a known name that may itself contain infix words.
#[must_use]
pub fn named_infix<'r, 'a, T>(
    text: &'a str,
    name: &str,
    rows: &'r [Row<T>],
) -> Option<(&'r T, &'a str)> {
    let (value, rest) = longest_prefix(rows, text.strip_prefix(name)?)?;
    (!rest.is_empty()).then_some((value, rest))
}

/// A trigger event around its subject: `<opening><subject><event><body>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventClause<'r, 'a, O, E> {
    pub opening: &'r O,
    pub subject: &'a str,
    pub event: &'r E,
    pub body: &'a str,
    /// Where `body` starts in the clause.
    pub body_start: usize,
}

/// An event clause whose subject is unknown: the first event phrase ends it.
#[must_use]
pub fn event_clause<'r, 'a, O, E>(
    text: &'a str,
    openings: &'r [Row<O>],
    events: &'r [Row<E>],
) -> Option<EventClause<'r, 'a, O, E>> {
    let (opening, rest) = longest_prefix(openings, text)?;
    let (subject, event, body) = infix(rest, events)?;
    Some(EventClause {
        opening,
        subject,
        event,
        body,
        body_start: text.len() - body.len(),
    })
}

/// An event clause about a known subject, which may contain event words.
#[must_use]
pub fn named_event_clause<'r, 'a, O, E>(
    text: &'a str,
    openings: &'r [Row<O>],
    subject: &str,
    events: &'r [Row<E>],
) -> Option<EventClause<'r, 'a, O, E>> {
    let (opening, rest) = longest_prefix(openings, text)?;
    let (event, body) = named_infix(rest, subject, events)?;
    Some(EventClause {
        opening,
        subject: &rest[..subject.len()],
        event,
        body,
        body_start: text.len() - body.len(),
    })
}
