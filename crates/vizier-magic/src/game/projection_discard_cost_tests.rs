use super::*;
use crate::game::test_support::{Driver, object_in, recipient_truth};
use crate::state::ZoneKind;
use crate::{AbilityActivation, CardPack, MagicCommand, MagicOutcome, SemanticIncarnation};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000000983";
const FODDER: &str = "00000000-0000-4000-8000-000000000984";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000983","name":"Chosen Discard Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Human","oracle_text":"Discard a card: This creature gets +0/+4 until end of turn.","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000984","name":"Chosen Discard Fodder","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#,
);

fn announced() -> (MagicEngine, Driver, LastKnownId, vizier_core::ObjectId) {
    announced_with_count(1)
}

fn announced_with_count(count: usize) -> (MagicEngine, Driver, LastKnownId, vizier_core::ObjectId) {
    let cards = if count == 2 {
        CARDS.replace("Discard a card:", "Discard two artifact cards:")
    } else {
        CARDS.to_owned()
    };
    let pack = CardPack::from_json_lines(&cards).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (SOURCE, ZoneKind::Battlefield),
            (FODDER, ZoneKind::Hand),
            (FODDER, ZoneKind::Hand),
            (FODDER, ZoneKind::Hand),
        ]
        .map(|(oracle, zone)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([99; 16]), [99; 32], pack, &setup).unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let fodder = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FODDER);
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let chosen = engine
        .state
        .objects()
        .iter()
        .filter_map(|(id, row)| (row.location == hand).then_some(id))
        .take(count)
        .collect();
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = outcome else {
        panic!("{outcome:?}")
    };
    for mut projection in [
        crate::ViewerProjection::new(PlayerId(1), 1),
        crate::ViewerProjection::for_player_view(PlayerId(1), 1),
        crate::ViewerProjection::for_search(PlayerId(1), 1),
    ] {
        let payment = engine.project_with(&mut projection).payment.unwrap();
        assert_eq!(payment.sacrifices.len(), 3);
        assert!(
            payment
                .sacrifices
                .iter()
                .all(|offer| offer.label == "Discard")
        );
    }
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: chosen,
                ..Default::default()
            }),
        },
    );
    let retained = engine.state.last_known.latest_for(fodder).unwrap();
    let stack = engine.stack_objects()[0];
    (engine, driver, retained, stack)
}

#[test]
fn announced_discard_cost_is_public_without_a_private_incarnation_alias() {
    let (mut engine, mut driver, retained, _) = announced();
    assert!(engine.public_discard_cost_snapshot(retained));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let discarded = graph
            .snapshots
            .iter()
            .find(|snapshot| {
                snapshot.representation.card_definition() == engine.pack.id_for_oracle(FODDER)
            })
            .unwrap();
        assert!(matches!(
            discarded.incarnation,
            SemanticIncarnation::Departed(_)
        ));
        assert!(graph.visible_other_hands.is_empty());
        assert!(engine.recipient_retained_state(viewer, retained).is_some());
    }
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.public_discard_cost_snapshot(retained));
    for viewer in [PlayerId(1), PlayerId(2)] {
        engine.semantic_reference_graph(viewer).unwrap();
    }
}

#[test]
fn undisclosed_or_modified_hand_captures_do_not_gain_a_discard_cost_grant() {
    let (engine, mut driver, retained, stack) = announced();
    for duplicate in [false, true] {
        let mut denied = engine.clone();
        let ObjectRole::StackAbility(ability) =
            &mut denied.state.objects_mut().get_mut(stack).unwrap().role
        else {
            panic!()
        };
        if duplicate {
            ability
                .choices
                .ordered_objects
                .push(ObjectReference::LastKnown(retained));
        } else {
            ability.activation_cost = None;
        }
        assert!(!denied.public_discard_cost_snapshot(retained));
        assert!(
            denied
                .recipient_retained_state(PlayerId(2), retained)
                .is_none()
        );
        assert!(denied.semantic_reference_graph(PlayerId(2)).is_err());
    }
    let mut modified = engine.clone();
    std::sync::Arc::make_mut(&mut modified.state.last_known).edit(retained, |snapshot| {
        snapshot.object.location = engine.location(ZoneKind::Battlefield, None);
    });
    assert!(!modified.public_discard_cost_snapshot(retained));
    let mut resolved = engine;
    driver.resolve(&mut resolved);
    let announcements = resolved
        .state
        .last_known
        .iter()
        .filter_map(|(id, snapshot)| {
            matches!(snapshot.object.role, ObjectRole::StackAbility(_)).then_some(id)
        })
        .collect::<Vec<_>>();
    for id in announcements {
        std::sync::Arc::make_mut(&mut resolved.state.last_known).edit(id, |snapshot| {
            snapshot.visibility = VisibilityScope::Private;
        });
    }
    assert!(!resolved.public_discard_cost_snapshot(retained));
    assert!(
        resolved
            .recipient_retained_state(PlayerId(2), retained)
            .is_none()
    );
}

#[test]
fn typed_discard_cost_discloses_each_paid_capture_and_builds_independent_roots() {
    let (mut engine, mut driver, retained, stack) = announced_with_count(2);
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("stack ability");
    };
    let selected = ability.choices.ordered_objects.clone();
    assert_eq!(selected.len(), 2);
    for reference in &selected {
        let ObjectReference::LastKnown(id) = reference else {
            panic!("paid capture");
        };
        assert!(engine.public_discard_cost_snapshot(*id));
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(
            graph
                .snapshots
                .iter()
                .filter(
                    |row| row.representation.card_definition() == engine.pack.id_for_oracle(FODDER)
                )
                .count(),
            2
        );
        let root = MagicEngine::from_semantic_graph(
            MatchId([101; 16]),
            [101; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(&engine, &graph),
        )
        .expect("independent typed discard root");
        assert_eq!(root.stack_objects().len(), 1);
    }
    for duplicate in [false, true] {
        let mut denied = engine.clone();
        let ObjectRole::StackAbility(ability) =
            &mut denied.state.objects_mut().get_mut(stack).unwrap().role
        else {
            panic!("stack ability");
        };
        if duplicate {
            ability.choices.ordered_objects[1] = ability.choices.ordered_objects[0].clone();
        } else {
            ability.choices.ordered_objects.pop();
        }
        assert!(!denied.public_discard_cost_snapshot(retained));
    }
    let mut wrong_type = engine.clone();
    let ObjectReference::LastKnown(second) = selected[1] else {
        panic!("capture");
    };
    std::sync::Arc::make_mut(&mut wrong_type.state.last_known).edit(second, |snapshot| {
        snapshot.characteristics.type_line.card_types.clear();
    });
    assert!(!wrong_type.public_discard_cost_snapshot(retained));
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    for reference in selected {
        let ObjectReference::LastKnown(id) = reference else {
            panic!("capture");
        };
        assert!(engine.public_discard_cost_snapshot(id));
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        engine.semantic_reference_graph(viewer).unwrap();
    }
}
