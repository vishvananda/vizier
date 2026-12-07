use super::*;
use crate::{MagicCommand, VisibleTriggerOrderCandidate};
use vizier_content_magic::AbilityDefId;
use vizier_core::{DecisionId, PlayerId, StateRevision};

fn request(count: usize) -> PendingTriggerOrderDecision {
    PendingTriggerOrderDecision {
        id: DecisionId(7),
        player: PlayerId(1),
        authority: PlayerId(1),
        expected_revision: StateRevision(9),
        candidates: (0..count).map(|i| TriggerId(100 + i as u64 * 7)).collect(),
    }
}

fn visible(request: &PendingTriggerOrderDecision) -> VisibleTriggerOrderDecision {
    VisibleTriggerOrderDecision {
        id: request.id,
        revision: request.expected_revision,
        subject: request.player,
        authority: request.authority,
        candidates: request
            .candidates
            .iter()
            .enumerate()
            .map(|(i, _)| VisibleTriggerOrderCandidate {
                id: u32::try_from(i).unwrap() + 1,
                source: Some(123),
                ability: Some(AbilityDefId::from_index(9)),
                rules_text: vec![],
                rules_text_complete: true,
            })
            .collect(),
    }
}

#[test]
fn trigger_permutations_match_production_choice_validation() {
    for count in 2..=4 {
        let request = request(count);
        // Enumerate all sequences, including repeated entries, and let the
        // production request validator define the accepted permutation set.
        let mut frontier = vec![vec![]];
        for _ in 0..count {
            frontier = frontier
                .into_iter()
                .flat_map(|prefix| {
                    request.candidates.iter().map(move |id| {
                        let mut next = prefix.clone();
                        next.push(*id);
                        next
                    })
                })
                .collect();
        }
        let expected = frontier
            .into_iter()
            .filter(|order| request.choose(order.clone()).is_some())
            .collect::<BTreeSet<_>>();
        let domain = request.bounded_orders(1024).unwrap();
        assert!(domain.complete);
        assert_eq!(
            domain.choices.iter().cloned().collect::<BTreeSet<_>>(),
            expected
        );
        let projected = visible(&request).bounded_orders(1024).unwrap();
        assert!(projected.complete);
        for (native, order) in domain.choices.iter().zip(&projected.choices) {
            assert_eq!(
                request.choose(native.clone()),
                Some(MagicCommand::ChooseTriggerOrder {
                    decision_id: request.id,
                    decision_revision: request.expected_revision,
                    order: order.clone(),
                })
            );
        }
        for limit in 0..=domain.choices.len() + 1 {
            let prefix = request.bounded_orders(limit).unwrap();
            assert_eq!(
                prefix.choices,
                domain.choices[..limit.min(domain.choices.len())]
            );
            assert_eq!(prefix.complete, limit >= domain.choices.len());
        }
    }
}

#[test]
fn trigger_order_limits_precede_expansion_and_reject_invalid_occurrences() {
    for count in [0, 1] {
        assert_eq!(
            request(count).bounded_orders(1),
            Err(DecisionEnumerationError::InvalidRequest)
        );
    }
    for invalid in [TriggerId(0), TriggerId(100)] {
        let mut request = request(2);
        request.candidates[1] = invalid;
        assert_eq!(
            request.bounded_orders(1),
            Err(DecisionEnumerationError::InvalidRequest)
        );
    }
    assert_eq!(
        request(65).bounded_orders(0),
        Err(DecisionEnumerationError::Limit)
    );
    assert_eq!(
        request(2).bounded_orders(1025),
        Err(DecisionEnumerationError::Limit)
    );
    let bounded = request(64).bounded_orders(2).unwrap();
    assert_eq!(bounded.choices.len(), 2);
    assert!(!bounded.complete);
    for order in bounded.choices {
        assert!(request(64).choose(order).is_some());
    }
    let mut projected = visible(&request(2));
    projected.candidates[1].id = 1;
    assert_eq!(
        projected.bounded_orders(0),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    projected.candidates[1].id = 0;
    assert_eq!(
        projected.bounded_orders(0),
        Err(DecisionEnumerationError::InvalidRequest)
    );
    assert_eq!(
        visible(&request(65)).bounded_orders(0),
        Err(DecisionEnumerationError::Limit)
    );
}

#[test]
fn identical_trigger_presentations_remain_distinct_order_options() {
    let mut projected = visible(&request(3));
    let original = projected.bounded_orders(10).unwrap();
    assert_eq!(original.choices.len(), 6);
    projected.candidates.reverse();
    let reversed = projected.bounded_orders(10).unwrap();
    assert_eq!(
        original.choices.into_iter().collect::<BTreeSet<_>>(),
        reversed.choices.into_iter().collect::<BTreeSet<_>>()
    );
    // Prefixes follow declared candidate order, not source/definition sorting.
    assert_eq!(
        projected.bounded_orders(1).unwrap().choices,
        vec![vec![3, 2, 1]]
    );
}
