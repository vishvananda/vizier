//! Ordered text comparison and coverage, with game-owned normalization policy.
use std::convert::Infallible;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextUnit<M> {
    /// Kind, placement, reminder or other facts that normalization must not erase.
    pub metadata: M,
    pub text: String,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mismatch {
    UnitCount,
    Metadata,
    Text,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Exact,
    Equivalent,
    Different { unit: usize, reason: Mismatch },
    Incomplete,
    MissingSource,
    MissingOutput,
}
impl Comparison {
    #[must_use]
    pub const fn matches(self) -> bool {
        matches!(self, Self::Exact | Self::Equivalent)
    }
    #[must_use]
    pub const fn complete(self) -> bool {
        matches!(
            self,
            Self::Exact | Self::Equivalent | Self::Different { .. }
        )
    }
}
/// Compare complete rendered units in their declared order. Metadata and unit
/// counts are exact; only text may use the game's normalization policy.
/// # Errors
/// Propagates policy errors, even when the original strings are identical.
pub fn compare<M: PartialEq, E>(
    expected: &[TextUnit<M>],
    actual: &[TextUnit<M>],
    mut normalize: impl FnMut(&str) -> Result<String, E>,
) -> Result<Comparison, E> {
    if expected.len() != actual.len() {
        return Ok(Comparison::Different {
            unit: 0,
            reason: Mismatch::UnitCount,
        });
    }
    let mut exact = true;
    for (unit, (expected, actual)) in expected.iter().zip(actual).enumerate() {
        if expected.metadata != actual.metadata {
            return Ok(Comparison::Different {
                unit,
                reason: Mismatch::Metadata,
            });
        }
        // Keep actual-before-source evaluation: a rendering-policy failure must
        // not disappear merely because the source is also invalid.
        if normalize(&actual.text)? != normalize(&expected.text)? {
            return Ok(Comparison::Different {
                unit,
                reason: Mismatch::Text,
            });
        }
        exact &= actual.text == expected.text;
    }
    Ok(if exact {
        Comparison::Exact
    } else {
        Comparison::Equivalent
    })
}
#[must_use]
pub fn compare_exact<M: PartialEq>(expected: &[TextUnit<M>], actual: &[TextUnit<M>]) -> Comparison {
    match compare(expected, actual, |text| {
        Ok::<_, Infallible>(text.to_owned())
    }) {
        Ok(comparison) => comparison,
        Err(never) => match never {},
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoundTripReport<I> {
    pub entries: Vec<(I, Comparison)>,
}
impl<I> Default for RoundTripReport<I> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}
impl<I> RoundTripReport<I> {
    pub fn record(&mut self, identity: I, comparison: Comparison) {
        self.entries.push((identity, comparison));
    }
    #[must_use]
    pub fn complete(&self) -> usize {
        self.entries
            .iter()
            .filter(|(_, comparison)| comparison.complete())
            .count()
    }
    #[must_use]
    pub fn exact(&self) -> usize {
        self.entries
            .iter()
            .filter(|(_, comparison)| *comparison == Comparison::Exact)
            .count()
    }
    #[must_use]
    pub fn matched(&self) -> usize {
        self.entries
            .iter()
            .filter(|(_, comparison)| comparison.matches())
            .count()
    }
    #[must_use]
    pub fn passes(&self) -> bool {
        self.matched() == self.entries.len()
    }
}
