//! Deterministic dependency ordering within game-declared layers.
//!
//! The game supplies layer order, tie breakers and the dependency relation. This
//! algorithm explicitly chooses stable base-order fallback for unresolved cycles;
//! calling it is the game's choice of cycle policy, not a universal rules rule.

/// Order each layer by dependency, breaking ties by `base_order`. On a cycle,
/// retain every remaining item in that base order. Dependencies across layers
/// have no effect. Equal base keys retain their input order.
#[must_use]
pub fn order_with_cycle_fallback<T: Copy, L: Ord, K: Ord>(
    mut values: Vec<T>,
    layer: impl Fn(&T) -> L,
    base_order: impl Fn(&T) -> K,
    depends_on: impl Fn(&T, &T) -> bool,
) -> Vec<T> {
    values.sort_by_key(|value| (layer(value), base_order(value)));
    let mut ordered = Vec::with_capacity(values.len());
    let mut start = 0;
    while start < values.len() {
        let current_layer = layer(&values[start]);
        let end = values[start..]
            .iter()
            .position(|value| layer(value) != current_layer)
            .map_or(values.len(), |offset| start + offset);
        order_layer(&values[start..end], &mut ordered, &depends_on);
        start = end;
    }
    ordered
}

fn order_layer<T: Copy>(values: &[T], ordered: &mut Vec<T>, depends_on: &impl Fn(&T, &T) -> bool) {
    let mut remaining = vec![true; values.len()];
    let mut remaining_count = values.len();
    while remaining_count > 0 {
        let ready = (0..values.len()).find(|candidate| {
            remaining[*candidate]
                && !(0..values.len()).any(|predecessor| {
                    remaining[predecessor]
                        && predecessor != *candidate
                        && depends_on(&values[*candidate], &values[predecessor])
                })
        });
        let Some(ready) = ready else {
            ordered.extend(
                values
                    .iter()
                    .enumerate()
                    .filter_map(|(index, value)| remaining[index].then_some(*value)),
            );
            return;
        };
        remaining[ready] = false;
        remaining_count -= 1;
        ordered.push(values[ready]);
    }
}

/// Whether two ascending dependency-key lists share a key. Callers validate
/// ordering before using this allocation-free scan; repeated keys are allowed.
#[must_use]
pub fn sorted_intersects<T: Ord>(left: &[T], right: &[T]) -> bool {
    let (mut left_index, mut right_index) = (0, 0);
    while left_index < left.len() && right_index < right.len() {
        match left[left_index].cmp(&right[right_index]) {
            std::cmp::Ordering::Less => left_index += 1,
            std::cmp::Ordering::Greater => right_index += 1,
            std::cmp::Ordering::Equal => return true,
        }
    }
    false
}

#[cfg(test)]
#[path = "effect_order_tests.rs"]
mod tests;
