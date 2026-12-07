//! Static and value-bearing suffixes share one precedence and progress contract.
use super::{Selection, SelectorDialect};

pub(super) fn next<'a, D: SelectorDialect>(
    dialect: &D,
    text: &'a str,
) -> Option<(&'a str, Selection<D::Vocabulary>)> {
    let fixed = crate::grammar::longest_suffix(dialect.trailing(), text)
        .map(|(before, value)| (before, value.clone()));
    let dynamic = dialect
        .trailing_predicate(text)
        .filter(|(before, _)| before.len() < text.len() && text.starts_with(*before));
    match (fixed, dynamic) {
        (Some(fixed), Some(dynamic)) => {
            // A shorter prefix means a longer suffix. Static rows win ties.
            Some(if dynamic.0.len() < fixed.0.len() {
                dynamic
            } else {
                fixed
            })
        }
        (Some(value), None) | (None, Some(value)) => Some(value),
        (None, None) => None,
    }
}
