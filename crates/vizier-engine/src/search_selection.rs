//! Ordered choices from an inspected hidden region, without exposing its order.
#[must_use]
pub fn remaining<T: Copy + PartialEq>(
    candidates: &[T],
    chosen: &[T],
    maximum: usize,
) -> Option<Vec<T>> {
    let maximum = maximum.min(candidates.len());
    if chosen.len() > maximum
        || chosen
            .iter()
            .enumerate()
            .any(|(index, item)| !candidates.contains(item) || chosen[..index].contains(item))
    {
        return None;
    }
    Some(if chosen.len() == maximum {
        Vec::new()
    } else {
        candidates
            .iter()
            .copied()
            .filter(|item| !chosen.contains(item))
            .collect()
    })
}
#[must_use]
pub fn can_finish<T: Copy + PartialEq>(
    candidates: &[T],
    chosen: &[T],
    minimum: usize,
    maximum: usize,
) -> bool {
    minimum <= maximum
        && chosen.len() >= minimum.min(candidates.len())
        && remaining(candidates, chosen, maximum).is_some()
}
/// Game hooks determine eligibility; the kernel materializes each identity once.
pub trait SelectionRules<T> {
    type Error;
    /// # Errors
    /// Propagates a failed eligibility query instead of silently excluding the item.
    fn eligible(&self, object: T) -> Result<bool, Self::Error>;
}

/// Filter a region without retaining its hidden order, then sort and deduplicate.
/// # Errors
/// Refuses failed game queries without returning a partial candidate domain.
pub fn candidates<T: Copy + Ord, R: SelectionRules<T>>(
    rules: &R,
    objects: impl IntoIterator<Item = T>,
) -> Result<Vec<T>, R::Error> {
    let mut selected = Vec::new();
    for object in objects {
        if rules.eligible(object)? {
            selected.push(object);
        }
    }
    selected.sort_unstable();
    selected.dedup();
    Ok(selected)
}

/// Sort by permitted definition, then identity; never by the hidden region's order.
pub fn order<T: Ord, K: Ord>(candidates: &mut [T], definition: impl Fn(&T) -> K) {
    candidates.sort_unstable_by(|a, b| (definition(a), a).cmp(&(definition(b), b)));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_search_choices_reject_duplicates_and_foreign_members() {
        assert!(!can_finish(&[1, 2], &[], 1, 1));
        assert!(can_finish(&[1, 2], &[], 0, 1));
        assert!(can_finish::<u8>(&[], &[], 1, 1));
        assert_eq!(remaining(&[1, 2], &[1], 2), Some(vec![2]));
        assert_eq!(remaining(&[1, 2], &[1, 1], 2), None);
        assert_eq!(remaining(&[1, 2], &[3], 2), None);
    }
}
