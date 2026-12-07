#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClauseCursor<'a> {
    remaining: &'a str,
}

impl<'a> ClauseCursor<'a> {
    #[must_use]
    pub const fn new(source: &'a str) -> Self {
        Self { remaining: source }
    }

    pub fn take(&mut self, literal: &str) -> bool {
        if !self.remaining.starts_with(literal) {
            return false;
        }
        self.remaining = &self.remaining[literal.len()..];
        true
    }

    pub fn take_until(&mut self, delimiter: &str) -> Option<&'a str> {
        let (value, remaining) = self.remaining.split_once(delimiter)?;
        self.remaining = remaining;
        Some(value)
    }

    pub fn take_remaining(&mut self) -> &'a str {
        let remaining = self.remaining;
        self.remaining = "";
        remaining
    }

    #[must_use]
    pub const fn remaining(&self) -> &'a str {
        self.remaining
    }

    #[must_use]
    pub const fn is_finished(&self) -> bool {
        self.remaining.is_empty()
    }
}
