//! Turn structure: the ordered parts of a turn as a game module declares them.
//!
//! A part is a phase and, for phases divided into steps, a step. The kernel
//! keeps the order and answers successor and position questions; the game
//! module owns what happens on entering each part and which parts grant
//! priority. Magic declares five phases and eleven steps; another game
//! declares its own, and the same scheduling code reads both.

/// One part of a turn: a phase, with its step when the phase has steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TurnPart<P, S> {
    pub phase: P,
    pub step: Option<S>,
}

impl<P, S> TurnPart<P, S> {
    #[must_use]
    pub const fn new(phase: P, step: Option<S>) -> Self {
        Self { phase, step }
    }
}

/// The ordered parts of one ordinary turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnStructure<P: 'static, S: 'static> {
    parts: &'static [TurnPart<P, S>],
}

impl<P: PartialEq + Copy, S: PartialEq + Copy> TurnStructure<P, S> {
    /// Declares a turn from its parts in order. The slice must be nonempty
    /// and hold each part once; a game module asserts that in its tests.
    #[must_use]
    pub const fn new(parts: &'static [TurnPart<P, S>]) -> Self {
        Self { parts }
    }

    #[must_use]
    pub const fn parts(&self) -> &'static [TurnPart<P, S>] {
        self.parts
    }

    /// The position of a part in the turn, or `None` for a part this turn
    /// does not contain.
    #[must_use]
    pub fn position(&self, part: TurnPart<P, S>) -> Option<usize> {
        self.parts.iter().position(|candidate| *candidate == part)
    }

    /// The part after `part` within the same turn, or `None` after the last
    /// part, where the next turn begins.
    #[must_use]
    pub fn successor(&self, part: TurnPart<P, S>) -> Option<TurnPart<P, S>> {
        self.position(part)
            .and_then(|index| self.parts.get(index + 1))
            .copied()
    }

    /// The first part of a turn.
    #[must_use]
    pub fn first(&self) -> Option<TurnPart<P, S>> {
        self.parts.first().copied()
    }

    /// The last part of a turn.
    #[must_use]
    pub fn last(&self) -> Option<TurnPart<P, S>> {
        self.parts.last().copied()
    }

    /// Whether every part occurs once, which a game module checks once.
    #[must_use]
    pub fn parts_are_distinct(&self) -> bool {
        self.parts
            .iter()
            .enumerate()
            .all(|(index, part)| self.parts[..index].iter().all(|earlier| earlier != part))
    }
}

#[cfg(test)]
#[path = "turn_tests.rs"]
mod tests;
