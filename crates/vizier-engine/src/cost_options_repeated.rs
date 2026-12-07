use super::{CombinationRules, combine};
/// Combine an elected additional cost once per repetition, preserving choice order.
/// Zero repetitions retain the original options. Each repetition uses the same
/// choices but can select a different one; omitted branches and fatal errors
/// retain the contract of `combine`. The caller supplies its declared count.
/// # Errors
/// Returns the first combination error without returning partial costs.
pub fn combine_repeated<R: CombinationRules>(
    rules: &R,
    mut bases: Vec<R::Cost>,
    choices: &[R::Choice],
    count: u32,
) -> Result<Vec<R::Cost>, R::Error> {
    for _ in 0..count {
        bases = combine(rules, bases, choices)?;
        if bases.is_empty() {
            break;
        }
    }
    Ok(bases)
}
