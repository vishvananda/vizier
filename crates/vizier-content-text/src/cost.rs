//! Additional-cost primitives over typed game selection and expression leaves.

/// Each object primitive consumes one selected object. Selection leaves encode
/// the game's legal objects and controller restrictions; they are not targets of
/// the resolving effect. Games retain payment and source-disposition procedures.
///
/// Separate leaf types let a game use `Infallible` for unavailable primitives
/// without admitting new costs. Compound or game-specific procedures remain
/// explicit extensions. This authoring structure is not proof of payment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdditionalCostSpec<S, E, T, L, X, K = std::convert::Infallible> {
    Sacrifice(S),
    Exile(E),
    Exhaust(T),
    PayLife(L),
    /// A selected participant gains the specified amount as a payment.
    GainLife {
        recipient: S,
        amount: L,
    },
    /// Remove at least this many counters, distributed among eligible objects.
    RemoveCounters {
        selection: S,
        counter: K,
        minimum: u16,
    },
    /// Remove an exact numeric quantity from the source as an announcement cost.
    RemoveSourceCounters {
        counter: K,
        count: L,
    },
    /// Place counters on the activating source as an announcement payment.
    PutSourceCounters {
        counter: K,
        count: u16,
    },
    Extension(X),
}

/// Preserve symbol spans in a cost list without assigning a game's resources.
#[must_use]
pub fn cost_symbols(text: &str, maximum: usize) -> Option<Vec<(usize, &str)>> {
    let mut result = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        if result.len() == maximum {
            return None;
        }
        let start = text.len() - rest.len();
        let end = rest.strip_prefix('{')?.find('}')? + 2;
        result.push((start, &rest[..end]));
        rest = &rest[end..];
        if !rest.is_empty() && !rest.starts_with('{') {
            rest = rest.strip_prefix(", ")?;
            if rest.is_empty() {
                return None;
            }
        }
    }
    (!result.is_empty()).then_some(result)
}
