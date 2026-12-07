//! Exact numeric counter payments, independent of a game's cost vocabulary.
use super::CounterCostRules;
use std::collections::BTreeMap;

/// Group numeric counter choices without expanding a quantity into repeated objects.
/// Zero still validates the selected identity; it commits no counter mutation.
/// Refuse stale identities, overflow, underpayment and overdraw before committing.
#[must_use]
pub fn plan_quantities<'a, R: CounterCostRules>(
    rules: &R,
    choices: impl IntoIterator<Item = (&'a R::Choice, u64)>,
    minimum: u64,
    maximum: u64,
) -> Option<Vec<(R::Object, u64)>>
where
    R::Choice: 'a,
{
    let mut total = 0_u64;
    let mut quantities = BTreeMap::<R::Object, u64>::new();
    for (choice, count) in choices {
        let (object, available) = rules.available(choice)?;
        total = total.checked_add(count)?;
        let amount = quantities.entry(object).or_default();
        *amount = amount.checked_add(count)?;
        if *amount > available || total > maximum {
            return None;
        }
    }
    (total >= minimum).then(|| {
        quantities
            .into_iter()
            .filter(|(_, count)| *count != 0)
            .collect()
    })
}
