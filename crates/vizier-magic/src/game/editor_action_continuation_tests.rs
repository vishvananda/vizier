use super::*;
use std::collections::BTreeMap;

#[test]
fn normal_payment_choices_spend_real_mana_only_in_the_action_candidate() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    draft
        .apply(
            0,
            &[
                PositionEdit::Add {
                    definition: source.pack.id_for_name("Forest").unwrap(),
                    owner: PlayerId(1),
                    destination: EditorZone::Battlefield,
                    placement: RegionPlacement::Top,
                },
                PositionEdit::Add {
                    definition: source.pack.id_for_name("Grizzly Bears").unwrap(),
                    owner: PlayerId(1),
                    destination: EditorZone::Hand(PlayerId(1)),
                    placement: RegionPlacement::Top,
                },
            ],
        )
        .unwrap();
    let before = draft.engine().serialization_record();
    for cancel in [true, false] {
        let mut action = draft.begin_action(1).unwrap();
        let bear = object(action.engine(), "Grizzly Bears");
        let outcome = action
            .submit(
                meta(action.engine()),
                MagicCommand::CastSpell { object: bear },
            )
            .unwrap();
        let MagicOutcome::SuspendedPayment(pending) = outcome else {
            panic!("payment: {outcome:?}");
        };
        let outcome = action
            .submit(
                meta(action.engine()),
                MagicCommand::ChoosePayment {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    choice: if cancel {
                        crate::ManaPaymentChoice::Cancel
                    } else {
                        crate::ManaPaymentChoice::auto_pay()
                    },
                },
            )
            .unwrap();
        if cancel {
            assert!(
                matches!(outcome, MagicOutcome::DecisionAborted),
                "{outcome:?}"
            );
            assert_eq!(action.status(), EditorActionStatus::Cancelled);
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
            assert_eq!(action.status(), EditorActionStatus::Complete);
            assert_eq!(action.engine().stack_objects().len(), 1);
            let tapped = action
                .engine()
                .state
                .active_objects()
                .filter(
                    |(_, card)| matches!(&card.role, ObjectRole::Permanent(state) if state.tapped),
                )
                .count();
            assert_eq!(tapped, 2);
            assert!(action.engine().player(PlayerId(1)).unwrap().mana.is_empty());
        }
        drop(action);
        assert_eq!(
            draft.engine().serialization_record(),
            before,
            "discard restores even a paid action"
        );
    }
}

#[test]
fn sacrificed_source_restores_for_both_independent_recipients_and_checkpoint() {
    let source = source();
    let mut draft = source.begin_position_edit().unwrap();
    let mut action = draft.begin_action(0).unwrap();
    targeted(&mut action, "Mogg Fanatic");
    draft.accept_action(action).unwrap();
    let fork = draft.fork(1, MatchId([121; 16])).unwrap();
    let restored =
        MagicEngine::from_serialization_record(fork.pack.clone(), fork.serialization_record())
            .unwrap();
    let resolved = resolve(fork.clone());
    assert_eq!(resolved.state, resolve(restored).state);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = fork.semantic_reference_graph(viewer).unwrap();
        let empty = BTreeMap::from([(PlayerId(1), vec![]), (PlayerId(2), vec![])]);
        let hands = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| {
                (
                    player,
                    if player == viewer {
                        graph
                            .recipient_hand
                            .iter()
                            .map(|card| card.definition)
                            .collect()
                    } else {
                        fork.objects_in(fork.location(ZoneKind::Hand, Some(player)))
                            .iter()
                            .map(|object| fork.card_definition(*object).unwrap())
                            .collect()
                    },
                )
            })
            .collect();
        let mut hypothesis = crate::SemanticRootHypothesis {
            libraries: empty.clone(),
            hands,
            outside_game: empty,
            rights: fork.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        // A departed occurrence needs an explicit successor hypothesis. The
        // recipient does not infer physical identity from snapshot handles.
        for snapshot in &graph.snapshots {
            if matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            ) {
                let candidates = graph
                    .zones
                    .iter()
                    .flat_map(|zone| &zone.cards)
                    .filter(|row| {
                        row.owner == snapshot.owner
                            && row.representation.card_definition()
                                == snapshot.representation.card_definition()
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    candidates.len(),
                    1,
                    "one public sacrificed source in this fixture"
                );
                hypothesis
                    .successors
                    .insert(snapshot.handle, candidates[0].handle);
            }
        }
        let independent = MagicEngine::from_semantic_graph(
            MatchId([122; 16]),
            [123; 32],
            fork.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(independent.semantic_reference_graph(viewer).unwrap(), graph);
        assert_eq!(
            resolve(independent)
                .semantic_reference_graph(viewer)
                .unwrap(),
            resolved.semantic_reference_graph(viewer).unwrap()
        );
    }
}
