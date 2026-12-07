use super::scalars::{action, answer};
use super::*;
use crate::{SemanticDecisionKind, SemanticTriggerHandle, SimulationActionKind};

pub(super) fn initial(counter: u64) -> SemanticPosition {
    HypotheticalPosition::new(
        crate::game::tests::trigger_order::prepared_for_semantic(counter),
        97,
        BTreeMap::new(),
    )
    .into_semantic_position()
    .unwrap()
}

#[test]
fn semantic_trigger_occurrences_survive_real_order_placement() {
    let original = initial(1);
    let before = original.trigger_occurrences(PlayerId(1)).unwrap().clone();
    assert_eq!(
        before.order,
        vec![SemanticTriggerHandle(1), SemanticTriggerHandle(2)]
    );
    assert!(
        original
            .trigger_occurrences(PlayerId(2))
            .unwrap()
            .order
            .is_empty()
    );
    let domain = original.pending_answers(1024).unwrap();
    assert!(domain.complete);
    assert_eq!(domain.choices.len(), 2);
    for choice in domain.choices {
        let SemanticDecisionKind::TriggerOrder(expected) = &choice.kind else {
            panic!("order");
        };
        let placed = answer(&original, choice.kind.clone());
        let visible = placed.trigger_occurrences(PlayerId(1)).unwrap();
        assert!(visible.order.is_empty());
        assert_eq!(
            visible.stack.iter().map(|(_, id)| *id).collect::<Vec<_>>(),
            *expected
        );
        assert_eq!(
            placed.trigger_occurrences(PlayerId(2)).unwrap().stack.len(),
            2
        );
        assert!(placed.fork_after_answer(&choice, 4096).is_err());
        let mut resolved = placed;
        for _ in 0..24 {
            if resolved
                .trigger_occurrences(PlayerId(1))
                .unwrap()
                .stack
                .is_empty()
            {
                break;
            }
            if let Ok(domain) = resolved.pending_answers(1)
                && let Some(choice) = domain.choices.first()
            {
                resolved = answer(&resolved, choice.kind.clone());
                continue;
            }
            resolved = action(&resolved, SimulationActionKind::Pass);
        }
        assert!(
            resolved
                .trigger_occurrences(PlayerId(1))
                .unwrap()
                .stack
                .is_empty()
        );
        assert!(
            resolved
                .trigger_occurrences(PlayerId(2))
                .unwrap()
                .stack
                .is_empty()
        );
        assert_eq!(original.trigger_occurrences(PlayerId(1)).unwrap(), &before);
    }
}

#[test]
fn semantic_trigger_orders_ignore_private_allocator_gaps_and_bind_local_fences() {
    let first = initial(1);
    let second = initial(8000);
    assert_ne!(
        first
            .position
            .engine
            .pending_trigger_order_decision()
            .unwrap()
            .candidates,
        second
            .position
            .engine
            .pending_trigger_order_decision()
            .unwrap()
            .candidates
    );
    assert_eq!(
        first.trigger_occurrences(PlayerId(1)).unwrap(),
        second.trigger_occurrences(PlayerId(1)).unwrap()
    );
    assert_eq!(
        first.pending_answers(2).unwrap(),
        second.pending_answers(2).unwrap()
    );
    assert!(!first.pending_answers(0).unwrap().complete);
    assert!(!first.pending_answers(1).unwrap().complete);
    for kind in first
        .pending_answers(2)
        .unwrap()
        .choices
        .into_iter()
        .map(|answer| answer.kind)
    {
        let left = answer(&first, kind.clone());
        let right = answer(&second, kind);
        assert_eq!(
            left.trigger_occurrences(PlayerId(1)).unwrap(),
            right.trigger_occurrences(PlayerId(1)).unwrap()
        );
    }
    for order in [
        vec![],
        vec![SemanticTriggerHandle(1); 2],
        vec![SemanticTriggerHandle(0), SemanticTriggerHandle(2)],
        vec![SemanticTriggerHandle(999), SemanticTriggerHandle(2)],
        vec![SemanticTriggerHandle(1); 65],
    ] {
        let choice = SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::TriggerOrder(order),
        };
        assert!(first.fork_after_answer(&choice, 4096).is_err());
    }
    let mut wrong_player = first.pending_answers(1).unwrap().choices.remove(0);
    wrong_player.player = PlayerId(2);
    assert!(first.fork_after_answer(&wrong_player, 4096).is_err());
    assert!(first.trigger_occurrences(PlayerId(99)).is_err());
    assert!(matches!(
        first.fork_after_answer(&wrong_player, 0).unwrap(),
        SemanticTransition::WorkLimit { work_used: 0 }
    ));
}

#[test]
fn semantic_trigger_bindings_retire_and_do_not_reuse_handles() {
    let initial = initial(1);
    let bindings = initial.recipients[&PlayerId(1)].triggers.clone();
    let empty = super::engine();
    let (context, _) = Context::semantic_seed(&empty, &BTreeMap::new(), PlayerId(1)).unwrap();
    let retired = bindings.refresh(&empty, &context).unwrap();
    assert!(retired.visible.order.is_empty());
    let later = crate::game::tests::trigger_order::prepared_for_semantic(9000);
    let (context, _) = Context::semantic_seed(&later, &BTreeMap::new(), PlayerId(1)).unwrap();
    let rebound = retired.refresh(&later, &context).unwrap();
    assert_eq!(
        rebound.visible.order,
        vec![SemanticTriggerHandle(3), SemanticTriggerHandle(4)]
    );
    assert_eq!(
        bindings.visible.order,
        vec![SemanticTriggerHandle(1), SemanticTriggerHandle(2)]
    );
}

#[test]
fn semantic_trigger_bindings_retain_known_queued_occurrences_without_exposing_new_ones() {
    let original = initial(1);
    let engine = &original.position.engine;
    let (mut context, _) = Context::semantic_seed(engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    // Isolate the interval with no order request while queued occurrences remain.
    // This is a binding-lifecycle test, not a fabricated executable root.
    context.view.trigger_order = None;
    let prior = original.recipients[&PlayerId(1)]
        .triggers
        .refresh(engine, &context)
        .unwrap();
    let unseen = crate::game::analysis::semantic_triggers::Bindings::default()
        .refresh(engine, &context)
        .unwrap();
    assert!(prior.visible.order.is_empty() && unseen.visible.order.is_empty());
    let (context, _) = Context::semantic_seed(engine, &BTreeMap::new(), PlayerId(1)).unwrap();
    let returned = prior.refresh(engine, &context).unwrap();
    assert_eq!(
        returned.visible,
        *original.trigger_occurrences(PlayerId(1)).unwrap()
    );
}
