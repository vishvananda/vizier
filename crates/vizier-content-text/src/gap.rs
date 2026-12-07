//! Where a clause stopped parsing, named by the grammatical component that failed.
//!
//! A form built on the shared grammar reports the first component it could not
//! read instead of refusing the whole clause, so missing pieces group by what
//! is missing (design/rules-text-grammar.md, "Diagnostics").

/// The part of a clause a gap is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Component {
    /// The frame around an ability: its trigger, cost or wrapper boundaries.
    Envelope,
    /// The event a triggered ability waits for.
    Trigger,
    /// The objects or players a clause applies to.
    Selector,
    /// What the clause does.
    Effect,
    /// A condition the clause depends on.
    Condition,
    /// How long the clause lasts.
    Duration,
    /// What must be paid.
    Cost,
}

impl Component {
    /// The stable lowercase name reports and planners key on.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Envelope => "envelope",
            Self::Trigger => "trigger",
            Self::Selector => "selector",
            Self::Effect => "effect",
            Self::Condition => "condition",
            Self::Duration => "duration",
            Self::Cost => "cost",
        }
    }
}

/// A component and the byte span of the text it could not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextGap {
    pub component: Component,
    pub start: usize,
    pub end: usize,
}

impl TextGap {
    #[must_use]
    pub const fn new(component: Component, start: usize, end: usize) -> Self {
        Self {
            component,
            start,
            end,
        }
    }

    /// The same gap in an enclosing text that starts `by` bytes earlier.
    #[must_use]
    pub const fn offset(self, by: usize) -> Self {
        Self {
            component: self.component,
            start: self.start + by,
            end: self.end + by,
        }
    }

    /// The unread text, or `None` when the span is not inside `text`.
    #[must_use]
    pub fn text<'a>(&self, text: &'a str) -> Option<&'a str> {
        text.get(self.start..self.end)
    }
}
