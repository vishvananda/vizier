use super::*;
use crate::{ObjectGroupChoiceKind, PendingObjectGroupDecision};
use vizier_core::DecisionId;
use vizier_core::{PlayerId, StateRevision};

fn request(count: usize, minimum: u32, maximum: u32, ordered: bool) -> PendingObjectGroupDecision {
    PendingObjectGroupDecision {
        id: DecisionId(7),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: None,
        expected_revision: StateRevision(9),
        kind: ObjectGroupChoiceKind::LibrarySelection,
        minimum,
        maximum,
        ordered,
        candidates: (0..count)
            .map(|i| ObjectId::from_parts(u32::try_from(i).unwrap() + 1, 1))
            .collect(),
    }
}

fn brute(request: &PendingObjectGroupDecision) -> BTreeSet<Vec<ObjectId>> {
    let mut result = BTreeSet::new();
    let mut frontier = vec![Vec::new()];
    for size in 0..=request.candidates.len() {
        for selection in &frontier {
            if request.choose(selection.clone()).is_some() {
                let mut selection = selection.clone();
                if !request.ordered {
                    selection.sort();
                }
                result.insert(selection);
            }
        }
        if size == request.candidates.len() {
            break;
        }
        frontier = frontier
            .into_iter()
            .flat_map(|selection| {
                request.candidates.iter().filter_map(move |object| {
                    if selection.contains(object) {
                        return None;
                    }
                    let mut next = selection.clone();
                    next.push(*object);
                    Some(next)
                })
            })
            .collect();
    }
    result
}

#[test]
fn object_domains_match_exhaustive_production_legal_selections_and_prefixes() {
    crate::game::bolster::tests::least_toughness_retains_every_tie_and_handles_empty_and_negative_values();
    crate::game::bolster::tests::life_gain_precedes_choice_and_checkpoint_resume_adds_counters_once(
    );
    crate::game::bolster::tests::no_creature_finishes_bolster_and_preserves_prior_life_gain();
    crate::game::bolster::tests::repeated_activation_preserves_resolution_selection_among_new_ties(
    );
    super::super::types::proliferate::tests::mixed_selection_accepts_empty_and_distinct_subsets_only();
    for count in 0..=4 {
        for minimum in 0..=count + 1 {
            for maximum in minimum..=count + 1 {
                for ordered in [false, true] {
                    let request = request(
                        count,
                        u32::try_from(minimum).unwrap(),
                        u32::try_from(maximum).unwrap(),
                        ordered,
                    );
                    let all = request.bounded_selections(1024).unwrap();
                    assert!(all.complete);
                    let unique = all.choices.iter().cloned().collect::<BTreeSet<_>>();
                    assert_eq!(unique.len(), all.choices.len());
                    assert_eq!(unique, brute(&request));
                    for limit in [0, 1, 3, all.choices.len()] {
                        let prefix = request.bounded_selections(limit).unwrap();
                        assert_eq!(prefix.choices, all.choices[..limit.min(all.choices.len())]);
                        assert_eq!(prefix.complete, all.choices.len() <= limit);
                    }
                }
            }
        }
    }
}

#[test]
fn object_domains_preflight_bounds_and_reject_duplicate_candidates() {
    assert_eq!(
        request(1025, 0, 1, false).bounded_selections(1),
        Err(DecisionEnumerationError::Limit)
    );
    assert_eq!(
        request(65, 0, 65, false).bounded_selections(1),
        Err(DecisionEnumerationError::Limit)
    );
    assert_eq!(
        request(1, 0, 1, false).bounded_selections(1025),
        Err(DecisionEnumerationError::Limit)
    );
    assert_eq!(
        request(1, 2, 1, false).bounded_selections(1),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    let mut duplicate = request(2, 0, 1, false);
    duplicate.candidates[1] = duplicate.candidates[0];
    assert_eq!(
        duplicate.bounded_selections(1),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    let large_maximum = request(1, 0, u32::MAX, false)
        .bounded_selections(3)
        .unwrap();
    assert!(large_maximum.complete);
    assert_eq!(large_maximum.choices.len(), 2);
}

#[test]
fn amass_choice_rejects_other_objects_and_requires_one_army() {
    crate::game::amass::assert_amass_selection_requires_a_controlled_army();
}
