//! Entire-hand activation costs are paid in a single cost batch.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{DiscardCause, MagicEventKind, ObjectRole, ZoneKind, ZoneMoveReason};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000d701";
const FOREST: &str = "00000000-0000-4000-8000-00000000d702";
const PLAYER: PlayerId = PlayerId(1);

fn game(hand_count: usize) -> (MagicEngine, Driver) {
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Discard Hand Probe","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard your hand: Draw a card.","keywords":[]});
    let forest = serde_json::json!({"oracle_id":FOREST,"name":"Basic Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"","keywords":[],"produced_mana":["G"]});
    let pack = node_fixture_pack(&format!("{source}\n{forest}"));
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(SOURCE, ZoneKind::Battlefield),
        card(FOREST, ZoneKind::Battlefield),
        card(FOREST, ZoneKind::Battlefield),
        card(FOREST, ZoneKind::Library),
    ];
    cards.extend((0..hand_count).map(|_| card(FOREST, ZoneKind::Hand)));
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe2; 16]),
        [0xe2; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

#[test]
fn activation_discards_empty_or_entire_hand_after_mana_and_restores() {
    for hand_count in [0, 2] {
        let (mut engine, mut driver) = game(hand_count);
        let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
        let activation = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        };
        let outcome = driver.submit(&mut engine, PLAYER, activation, String::new());
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("expected mana payment: {outcome:?}")
        };
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
                .is_empty()
        );
        let batches = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .filter_map(|event| match &event.kind {
                MagicEventKind::ZoneChanged(batch) => Some(batch),
                _ => None,
            })
            .filter(|batch| {
                batch.transitions.iter().any(|transition| {
                    transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost)
                })
            })
            .collect::<Vec<_>>();
        assert_eq!(batches.len(), usize::from(hand_count > 0));
        if let Some(batch) = batches.first() {
            assert_eq!(batch.transitions.len(), hand_count);
        }
        assert!(
            matches!(&engine.state.objects().get(source).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
        );
        assert_recipient_roots(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
                .len(),
            1
        );
        assert_recipient_roots(&engine);
    }
}

#[test]
fn madness_replaces_a_discard_as_cost_without_preventing_payment() {
    const MAD: &str = "00000000-0000-4000-8000-00000000d703";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Discard Hand Probe","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard your hand: Draw a card.","keywords":[]});
    let forest = serde_json::json!({"oracle_id":FOREST,"name":"Basic Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"","keywords":[],"produced_mana":["G"]});
    let madness = serde_json::json!({"oracle_id":MAD,"name":"Madness Probe","layout":"normal","mana_cost":"{1}","type_line":"Instant","oracle_text":"Draw a card.\nMadness {0}","keywords":["Madness"]});
    let pack = node_fixture_pack(&format!("{source}\n{forest}\n{madness}"));
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(SOURCE, ZoneKind::Battlefield),
        card(FOREST, ZoneKind::Battlefield),
        card(FOREST, ZoneKind::Battlefield),
        card(MAD, ZoneKind::Hand),
        card(FOREST, ZoneKind::Hand),
        card(FOREST, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe3; 16]),
        [0xe3; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected mana payment: {outcome:?}")
    };
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    object_in(&engine, None, ZoneKind::Exile, MAD);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .len(),
        0
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PLAYER)))
            .len(),
        1
    );
    let batches = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .filter(|batch| {
            batch
                .transitions
                .iter()
                .any(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost))
        })
        .collect::<Vec<_>>();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].transitions.len(), 2);
    assert!(
        batches[0]
            .transitions
            .iter()
            .all(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost))
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
}

#[test]
fn mana_source_returned_to_hand_is_included_in_the_discard_cost() {
    const MANA: &str = "00000000-0000-4000-8000-00000000d704";
    const AURA: &str = "00000000-0000-4000-8000-00000000d705";
    let source = serde_json::json!({"oracle_id":SOURCE,"name":"Discard Hand Probe","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard your hand: Draw a card.","keywords":[]});
    let creature = serde_json::json!({"oracle_id":MANA,"name":"Mana Creature Probe","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":"Sacrifice this creature: Add {C}{C}.","keywords":[]});
    let aura = serde_json::json!({"oracle_id":AURA,"name":"Return Aura Probe","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nCreatures you control that are enchanted get +1/+1.\nIf a creature you control that's enchanted would die, return it to its owner's hand instead.","keywords":[]});
    let forest = serde_json::json!({"oracle_id":FOREST,"name":"Basic Forest Probe","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"","keywords":[],"produced_mana":["G"]});
    let pack = super::test_support::oracle_fixture_pack(&format!(
        "{source}\n{creature}\n{aura}\n{forest}"
    ));
    let card = |id, zone, attached_to| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    };
    let cards = vec![
        card(SOURCE, ZoneKind::Battlefield, None),
        card(MANA, ZoneKind::Battlefield, None),
        card(AURA, ZoneKind::Battlefield, Some(1)),
        card(FOREST, ZoneKind::Hand, None),
        card(FOREST, ZoneKind::Library, None),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe4; 16]),
        [0xe4; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected mana payment: {outcome:?}")
    };
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PLAYER)))
            .is_empty()
    );
    object_in(&engine, Some(PLAYER), ZoneKind::Graveyard, MANA);
    let batches = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(batch),
            _ => None,
        })
        .filter(|batch| {
            batch
                .transitions
                .iter()
                .any(|transition| transition.reason == ZoneMoveReason::Discard(DiscardCause::Cost))
        })
        .collect::<Vec<_>>();
    assert_eq!(batches.len(), 1);
    assert_eq!(batches[0].transitions.len(), 2);
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
}
