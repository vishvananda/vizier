//! The test of a whole answer (rule 608.2d). The validator reads it for a
//! proposed answer; no subset of the candidates is ever enumerated.
//!
//! Work: one pass over the chosen objects. One object for each group also
//! needs a matching of the chosen objects to the groups; there are never more
//! chosen objects than groups.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_rules::ObjectNumber;

use crate::game::evaluator::{RuntimeQueries, object_number};
use crate::game::query::RulesQuery;
use crate::state::{ObjectReference, ObjectSelectionInstruction, SelectionTest};

/// The most groups that one answer is matched against.
const MAXIMUM_GROUPS: usize = 32;

/// Whether the request states a test that the selection can hold.
pub(super) fn valid(request: &ObjectSelectionInstruction) -> bool {
    let Some(test) = &request.test else {
        return true;
    };
    !request.by_chance && bounded(test)
}

/// Whether one answer can be matched against this test.
pub(in crate::game) fn bounded(test: &SelectionTest) -> bool {
    match test {
        SelectionTest::DifferentNames
        | SelectionTest::DifferentControllers
        | SelectionTest::DifferentOwners
        | SelectionTest::DifferentNumber(_)
        | SelectionTest::TotalAtMost { .. }
        | SelectionTest::EmptyOrTotalAtLeast { .. }
        | SelectionTest::AtLeast(_) => true,
        SelectionTest::OneForEach(groups) => groups.len() <= MAXIMUM_GROUPS,
    }
}

/// The most objects that an answer can hold, up to `count`. A required
/// selection must hold as many of the printed number as the test allows
/// (rule 609.3). Work: one pass over the candidates and one sort.
pub(super) fn most(
    queries: RulesQuery<'_>,
    request: &ObjectSelectionInstruction,
    offered_candidates: &[ObjectId],
    count: u32,
) -> u32 {
    let candidates = &request.candidates;
    let offered = match &request.test {
        None | Some(SelectionTest::AtLeast(_)) => return count,
        Some(SelectionTest::EmptyOrTotalAtLeast { number, bound }) => {
            let values = offered_candidates
                .iter()
                .map(|object| object_number(&queries, &ObjectReference::Live(*object), *number));
            return if minimum_total_viable(
                values,
                usize::try_from(count).unwrap_or(usize::MAX),
                *bound,
            ) {
                count
            } else {
                0
            };
        }
        Some(SelectionTest::DifferentNames) => disjoint_names(queries, candidates),
        Some(SelectionTest::DifferentControllers) => distinct(candidates, |object| {
            RuntimeQueries::object_controller(&queries, object)
        }),
        Some(SelectionTest::DifferentOwners) => distinct(candidates, |object| {
            RuntimeQueries::object_owner(&queries, object)
        }),
        Some(SelectionTest::DifferentNumber(number)) => distinct(candidates, |object| {
            object_number(&queries, object, *number)
        }),
        Some(SelectionTest::TotalAtMost { number, bound }) => {
            smallest_within(&queries, *number, *bound, candidates)
        }
        Some(SelectionTest::OneForEach(groups)) => {
            groups.iter().filter(|group| !group.is_empty()).count()
        }
    };
    count.min(u32::try_from(offered).unwrap_or(u32::MAX))
}

/// The least objects that a required answer holds, when `most` is the most.
pub(super) fn least(request: &ObjectSelectionInstruction, most: u32) -> u32 {
    match &request.test {
        Some(SelectionTest::EmptyOrTotalAtLeast { .. }) => 0,
        // One object can stand for the only member of several groups.
        Some(SelectionTest::OneForEach(_)) => most.min(1),
        Some(SelectionTest::AtLeast(bound)) => {
            most.min(u32::try_from((*bound).max(0)).unwrap_or(u32::MAX))
        }
        None
        | Some(
            SelectionTest::DifferentNames
            | SelectionTest::DifferentControllers
            | SelectionTest::DifferentOwners
            | SelectionTest::DifferentNumber(_)
            | SelectionTest::TotalAtMost { .. },
        ) => most,
    }
}

fn distinct<T: Ord>(
    candidates: &[ObjectId],
    value: impl Fn(&ObjectReference) -> Option<T>,
) -> usize {
    candidates
        .iter()
        .filter_map(|object| value(&ObjectReference::Live(*object)))
        .collect::<BTreeSet<_>>()
        .len()
}

/// A number of candidates that share no name. A card with two names is taken
/// after the cards with one, so the number is one that an answer can reach.
fn disjoint_names(queries: RulesQuery<'_>, candidates: &[ObjectId]) -> usize {
    let mut named = candidates
        .iter()
        .filter_map(|object| queries.object_card_names(&ObjectReference::Live(*object)))
        .map(|names| names.into_iter().flatten().collect::<BTreeSet<_>>())
        .filter(|names| !names.is_empty())
        .collect::<Vec<_>>();
    named.sort_by_key(BTreeSet::len);
    let mut seen = BTreeSet::new();
    let mut taken = 0;
    for names in named {
        if names.is_disjoint(&seen) {
            seen.extend(names);
            taken += 1;
        }
    }
    taken
}

/// The most candidates whose numbers add up to the bound at most.
fn smallest_within(
    queries: &dyn RuntimeQueries,
    number: ObjectNumber,
    bound: i64,
    candidates: &[ObjectId],
) -> usize {
    let mut values = candidates
        .iter()
        .filter_map(|object| object_number(queries, &ObjectReference::Live(*object), number))
        .collect::<Vec<_>>();
    values.sort_unstable();
    let mut sum = 0_i64;
    let mut most = 0;
    for (index, value) in values.into_iter().enumerate() {
        sum = sum.saturating_add(value);
        if sum <= bound {
            most = index + 1;
        }
    }
    most
}

pub(super) fn accepts(
    queries: RulesQuery<'_>,
    request: &ObjectSelectionInstruction,
    selected: &[ObjectId],
) -> bool {
    request.test.as_ref().is_none_or(|test| {
        let required = request.policy.require_count;
        meets(queries, test, required, request.candidates.len(), selected)
    })
}

/// Whether the answer meets the test. A required selection from `offered`
/// candidates also takes what the test demands of it.
pub(in crate::game) fn meets(
    queries: RulesQuery<'_>,
    test: &SelectionTest,
    required: bool,
    offered: usize,
    selected: &[ObjectId],
) -> bool {
    match test {
        SelectionTest::DifferentNames => different_names(queries, selected),
        SelectionTest::DifferentControllers => {
            distinct(selected, |object| {
                RuntimeQueries::object_controller(&queries, object)
            }) == selected.len()
        }
        SelectionTest::DifferentOwners => {
            distinct(selected, |object| {
                RuntimeQueries::object_owner(&queries, object)
            }) == selected.len()
        }
        SelectionTest::AtLeast(bound) => {
            !required
                || selected.len()
                    >= offered.min(usize::try_from((*bound).max(0)).unwrap_or(usize::MAX))
        }
        SelectionTest::DifferentNumber(number) => different_numbers(&queries, *number, selected),
        SelectionTest::TotalAtMost { number, bound } => {
            total(&queries, *number, selected).is_some_and(|total| total <= *bound)
        }
        SelectionTest::EmptyOrTotalAtLeast { number, bound } => empty_or_total_at_least(
            selected
                .iter()
                .map(|object| object_number(&queries, &ObjectReference::Live(*object), *number)),
            *bound,
        ),
        SelectionTest::OneForEach(groups) => {
            (!required || covers(groups, selected)) && distinct_groups(groups, selected)
        }
    }
}

fn different_names(queries: RulesQuery<'_>, selected: &[ObjectId]) -> bool {
    let mut seen = BTreeSet::new();
    selected.iter().all(|object| {
        let Some(names) = queries.object_card_names(&ObjectReference::Live(*object)) else {
            return false;
        };
        let names = names.into_iter().flatten().collect::<BTreeSet<_>>();
        !names.is_empty() && names.into_iter().all(|name| seen.insert(name))
    })
}

fn different_numbers(
    queries: &dyn RuntimeQueries,
    number: ObjectNumber,
    selected: &[ObjectId],
) -> bool {
    let mut seen = BTreeSet::new();
    selected.iter().all(|object| {
        object_number(queries, &ObjectReference::Live(*object), number)
            .is_some_and(|value| seen.insert(value))
    })
}

fn total(queries: &dyn RuntimeQueries, number: ObjectNumber, selected: &[ObjectId]) -> Option<i64> {
    selected.iter().try_fold(0_i64, |sum, object| {
        sum.checked_add(object_number(
            queries,
            &ObjectReference::Live(*object),
            number,
        )?)
    })
}

/// The largest values establish whether any nonempty answer can meet the
/// bound within the choice limit. Missing values cannot be chosen.
fn minimum_total_viable(
    values: impl Iterator<Item = Option<i64>>,
    maximum: usize,
    bound: i64,
) -> bool {
    let mut values = values.flatten().collect::<Vec<_>>();
    values.sort_unstable_by(|a, b| b.cmp(a));
    let mut sum = 0_i128;
    values.into_iter().take(maximum).any(|value| {
        sum += i128::from(value);
        sum >= i128::from(bound)
    })
}

/// A decline is empty; otherwise every selected object contributes its signed value.
fn empty_or_total_at_least(mut values: impl Iterator<Item = Option<i64>>, bound: i64) -> bool {
    values
        .try_fold((false, 0_i128), |(_, sum), value| {
            Some((true, sum.checked_add(i128::from(value?))?))
        })
        .is_some_and(|(any, sum)| !any || sum >= i128::from(bound))
}

/// Every group that offers an object has a chosen one.
fn covers(groups: &[Vec<ObjectId>], selected: &[ObjectId]) -> bool {
    let selected = selected.iter().collect::<BTreeSet<_>>();
    groups
        .iter()
        .all(|group| group.is_empty() || group.iter().any(|object| selected.contains(object)))
}

/// Each chosen object stands for a group of its own.
fn distinct_groups(groups: &[Vec<ObjectId>], selected: &[ObjectId]) -> bool {
    if selected.len() > groups.len() {
        return false;
    }
    let members = groups
        .iter()
        .map(|group| group.iter().collect::<BTreeSet<_>>())
        .collect::<Vec<_>>();
    let mut holder = vec![None; groups.len()];
    (0..selected.len()).all(|object| {
        let mut tried = vec![false; groups.len()];
        place(&members, selected, object, &mut holder, &mut tried)
    })
}

/// One augmenting path of the matching.
fn place(
    members: &[BTreeSet<&ObjectId>],
    selected: &[ObjectId],
    object: usize,
    holder: &mut [Option<usize>],
    tried: &mut [bool],
) -> bool {
    for (group, objects) in members.iter().enumerate() {
        if tried[group] || !objects.contains(&selected[object]) {
            continue;
        }
        tried[group] = true;
        if holder[group].is_none_or(|other| place(members, selected, other, holder, tried)) {
            holder[group] = Some(object);
            return true;
        }
    }
    false
}

/// How many answers the generator builds. Each starts at another candidate.
const ANSWERS: usize = 16;

/// The part of one answer that is built, with what the test remembers of it.
#[derive(Default)]
struct Partial {
    taken: Vec<ObjectId>,
    names: BTreeSet<vizier_content_magic::CardNameId>,
    players: BTreeSet<vizier_core::PlayerId>,
    numbers: BTreeSet<i64>,
    sum: i64,
    holder: Vec<Option<usize>>,
}

impl Partial {
    /// Take the candidate if the answer with it still can meet the test.
    fn offer(
        &mut self,
        queries: RulesQuery<'_>,
        test: &SelectionTest,
        members: &[BTreeSet<&ObjectId>],
        candidate: ObjectId,
    ) {
        let reference = ObjectReference::Live(candidate);
        let taken = match test {
            SelectionTest::DifferentNames => queries
                .object_card_names(&reference)
                .map(|names| names.into_iter().flatten().collect::<BTreeSet<_>>())
                .filter(|names| !names.is_empty() && names.is_disjoint(&self.names))
                .map(|names| self.names.extend(names))
                .is_some(),
            SelectionTest::DifferentControllers => {
                RuntimeQueries::object_controller(&queries, &reference)
                    .is_some_and(|player| self.players.insert(player))
            }
            SelectionTest::DifferentOwners => RuntimeQueries::object_owner(&queries, &reference)
                .is_some_and(|player| self.players.insert(player)),
            SelectionTest::DifferentNumber(number) => object_number(&queries, &reference, *number)
                .is_some_and(|value| self.numbers.insert(value)),
            SelectionTest::TotalAtMost { number, bound } => {
                object_number(&queries, &reference, *number)
                    .and_then(|value| self.sum.checked_add(value))
                    .filter(|sum| sum <= bound)
                    .map(|sum| self.sum = sum)
                    .is_some()
            }
            // This test uses its own largest-first answer generator.
            SelectionTest::EmptyOrTotalAtLeast { .. } => false,
            SelectionTest::OneForEach(_) => {
                self.taken.push(candidate);
                let mut tried = vec![false; members.len()];
                let placed = place(
                    members,
                    &self.taken,
                    self.taken.len() - 1,
                    &mut self.holder,
                    &mut tried,
                );
                self.taken.pop();
                placed
            }
            SelectionTest::AtLeast(_) => true,
        };
        if taken {
            self.taken.push(candidate);
        }
    }
}

/// Generate bounded answers without enumerating subsets. The largest values
/// first find a nonempty payment whenever one fits within the maximum.
fn minimum_total_answers(
    candidates: &[ObjectId],
    minimum: usize,
    maximum: usize,
    bound: i64,
    value: impl Fn(ObjectId) -> Option<i64>,
) -> Vec<Vec<ObjectId>> {
    let mut order = candidates
        .iter()
        .filter_map(|object| value(*object).map(|value| (*object, value)))
        .collect::<Vec<_>>();
    order.sort_by_key(|(_, value)| std::cmp::Reverse(*value));
    let mut found = BTreeSet::new();
    if minimum == 0 {
        found.insert(Vec::new());
    }
    for first in 0..order.len().min(ANSWERS) {
        let mut answer = Vec::new();
        let mut sum = 0_i128;
        let mut saved_prefix = false;
        for offset in 0..order.len() {
            if answer.len() >= maximum {
                break;
            }
            let (object, value) = order[(first + offset) % order.len()];
            answer.push(object);
            sum += i128::from(value);
            if !saved_prefix && answer.len() >= minimum && sum >= i128::from(bound) {
                let mut prefix = answer.clone();
                prefix.sort_unstable();
                found.insert(prefix);
                saved_prefix = true;
            }
        }
        if !answer.is_empty() && answer.len() >= minimum && sum >= i128::from(bound) {
            answer.sort_unstable();
            found.insert(answer);
        }
    }
    found.into_iter().collect()
}

/// Legal answers of a tested selection, built greedily and not by listing
/// subsets: from each of a few first candidates, take each further candidate
/// that the test still admits. The groups form a matching, so a greedy answer
/// is a largest one and covers every group. Work: a fixed number of passes
/// over the candidates.
pub(in crate::game) fn answers(
    queries: RulesQuery<'_>,
    test: &SelectionTest,
    required: bool,
    candidates: &[ObjectId],
    (minimum, maximum): (usize, usize),
) -> Vec<Vec<ObjectId>> {
    if let SelectionTest::EmptyOrTotalAtLeast { number, bound } = test {
        return minimum_total_answers(candidates, minimum, maximum, *bound, |object| {
            object_number(&queries, &ObjectReference::Live(object), *number)
        });
    }
    let mut order = candidates.to_vec();
    // The smallest numbers first give the largest answer under a total.
    if let SelectionTest::TotalAtMost { number, .. } = test {
        order.sort_by_cached_key(|object| {
            object_number(&queries, &ObjectReference::Live(*object), *number)
        });
    }
    let members = if let SelectionTest::OneForEach(groups) = test {
        groups
            .iter()
            .map(|group| group.iter().collect::<BTreeSet<_>>())
            .collect()
    } else {
        Vec::new()
    };
    let mut found = BTreeSet::new();
    if minimum == 0 {
        found.insert(Vec::new());
    }
    for first in 0..order.len().min(ANSWERS) {
        let mut partial = Partial {
            holder: vec![None; members.len()],
            ..Partial::default()
        };
        for offset in 0..order.len() {
            if partial.taken.len() >= maximum {
                break;
            }
            let candidate = order[(first + offset) % order.len()];
            partial.offer(queries, test, &members, candidate);
        }
        let mut answer = partial.taken;
        for length in [answer.len(), minimum.max(1)] {
            answer.truncate(length);
            if answer.len() >= minimum && meets(queries, test, required, candidates.len(), &answer)
            {
                let mut sorted = answer.clone();
                sorted.sort_unstable();
                found.insert(sorted);
            }
        }
    }
    found.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_object_of_two_groups_covers_both_and_stands_for_one() {
        let [both, artifact, creature] = [1, 2, 3].map(|slot| ObjectId::from_parts(slot, 1));
        let groups = vec![vec![both, artifact], vec![both, creature]];
        assert!(covers(&groups, &[both]) && distinct_groups(&groups, &[both]));
        assert!(distinct_groups(&groups, &[both, artifact]));
        assert!(!covers(&groups, &[artifact]));
        assert!(!distinct_groups(&groups, &[both, artifact, creature]));
    }

    #[test]
    fn a_minimum_is_the_least_answer_that_the_candidates_allow() {
        let request = ObjectSelectionInstruction {
            player: vizier_core::PlayerId(1),
            candidates: (1..=1_000)
                .map(|slot| ObjectId::from_parts(slot, 1))
                .collect(),
            library_owner: None,
            search: false,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count: true,
                ordered: false,
            },
            by_chance: false,
            test: Some(SelectionTest::AtLeast(3)),
            count: 1_000,
        };
        assert!(valid(&request));
        assert_eq!(least(&request, 1_000), 3);
        assert_eq!(least(&request, 2), 2);
    }

    #[test]
    fn empty_or_minimum_uses_every_signed_value() {
        let accepts = |values: &[Option<i64>]| empty_or_total_at_least(values.iter().copied(), 12);
        assert!(accepts(&[]));
        assert!(accepts(&[Some(12)]));
        assert!(accepts(&[Some(7), Some(5)]));
        assert!(accepts(&[Some(15), Some(-3)]));
        assert!(!accepts(&[Some(11)]));
        assert!(!accepts(&[Some(12), Some(-1)]));
        assert!(!accepts(&[Some(13), None]));
        assert!(accepts(&[Some(i64::MAX), Some(i64::MAX), Some(i64::MIN)]));
        assert!(!accepts(&[Some(i64::MIN), Some(i64::MIN), Some(i64::MAX)]));
    }

    #[test]
    fn minimum_total_viability_uses_the_best_bounded_nonempty_subset() {
        let values = [Some(-10), Some(7), None, Some(5)];
        assert!(minimum_total_viable(values.into_iter(), 2, 12));
        assert!(minimum_total_viable(values.into_iter(), 3, 12));
        assert!(!minimum_total_viable(values.into_iter(), 1, 12));
        assert!(!minimum_total_viable(values.into_iter(), 0, 12));
        assert!(!minimum_total_viable([None, Some(11)].into_iter(), 2, 12));
    }

    #[test]
    fn minimum_total_generator_finds_viable_prefix_and_respects_the_limit() {
        let [a, b, negative, missing] = [1, 2, 3, 4].map(|slot| ObjectId::from_parts(slot, 1));
        let candidates = [negative, b, missing, a];
        let value = |object| {
            if object == a {
                Some(7)
            } else if object == b {
                Some(5)
            } else if object == negative {
                Some(-1)
            } else {
                None
            }
        };
        let answers = minimum_total_answers(&candidates, 0, 3, 12, value);
        assert!(answers.contains(&vec![]));
        assert!(answers.contains(&vec![a, b]));
        assert!(!answers.iter().any(|answer| answer.contains(&missing)));
        assert!(!answers.iter().any(|answer| answer.contains(&negative)));
        let with_negative = minimum_total_answers(&[a, negative], 0, 2, 12, |object| {
            if object == a { Some(15) } else { Some(-3) }
        });
        assert!(with_negative.contains(&vec![a, negative]));
        assert_eq!(
            minimum_total_answers(&candidates, 0, 1, 12, value),
            vec![vec![]]
        );
        assert_eq!(
            minimum_total_answers(&candidates, 0, 0, 12, value),
            vec![vec![]]
        );
    }

    #[test]
    fn empty_or_minimum_always_allows_decline() {
        let request = ObjectSelectionInstruction {
            player: vizier_core::PlayerId(1),
            candidates: vec![],
            library_owner: None,
            search: false,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count: true,
                ordered: false,
            },
            by_chance: false,
            test: Some(SelectionTest::EmptyOrTotalAtLeast {
                number: ObjectNumber::Power,
                bound: 12,
            }),
            count: 3,
        };
        assert!(valid(&request));
        assert_eq!(least(&request, 3), 0);
        assert_eq!(least(&request, 0), 0);
    }

    #[test]
    fn a_thousand_candidates_are_checked_for_one_answer() {
        let objects = (1..=1_000)
            .map(|slot| ObjectId::from_parts(slot, 1))
            .collect::<Vec<_>>();
        let groups = objects
            .chunks(200)
            .map(<[ObjectId]>::to_vec)
            .collect::<Vec<_>>();
        let answer = groups.iter().map(|group| group[0]).collect::<Vec<_>>();
        assert!(covers(&groups, &answer) && distinct_groups(&groups, &answer));
        assert!(!distinct_groups(&groups, &objects));
    }
}
