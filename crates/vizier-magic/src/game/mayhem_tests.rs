use super::*;
use crate::game::test_support::{Driver, FOREST, object_in, recipient_truth};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection,
};
use vizier_core::MatchId;
const SUBJECT: &str = "00000000-0000-4000-8000-000000018703";
const DEVICE: &str = "00000000-0000-4000-8000-000000018704";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000018703","name":"Generic Mayhem Subject","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature","oracle_text":"Mayhem {G}","keywords":["Mayhem"],"power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000018704","name":"Generic Discard Device","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Discard a card: This creature gets +0/+4 until end of turn.","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","produced_mana":["G"]}"#,
);
pub(crate) fn discarded_incarnation_casts_for_alternative_cost_with_recipient_roots_and_replay() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (SUBJECT, ZoneKind::Hand),
            (SUBJECT, ZoneKind::Graveyard),
            (DEVICE, ZoneKind::Battlefield),
            (FOREST, ZoneKind::Battlefield),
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
    let mut engine = MagicEngine::new_puzzle(MatchId([187; 16]), [187; 32], pack, &setup).unwrap();
    let initial = engine.state.clone();
    let old_graveyard = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT);
    assert!(!can_play(&engine, old_graveyard, PlayerId(1)));
    let source = object_in(&engine, None, ZoneKind::Battlefield, DEVICE);
    let hand = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let mut driver = Driver::new();
    let result = driver.submit(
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
    let MagicOutcome::SuspendedPayment(pending) = result else {
        panic!("{result:?}");
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sacrifices: vec![hand],
                ..Default::default()
            }),
        },
    );
    driver.resolve(&mut engine);
    let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))));
    let subject = *graveyard.iter().find(|id| **id != old_graveyard).unwrap();
    assert!(can_play(&engine, subject, PlayerId(1)));
    assert!(!can_play(&engine, subject, PlayerId(2)));
    assert!(!can_play(&engine, old_graveyard, PlayerId(1)));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([188; 16]),
            [188; 32],
            engine.pack.clone(),
            &graph,
            &recipient_truth(&engine, &graph),
        )
        .unwrap();
        let restored = root
            .objects_in(root.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .copied()
            .filter(|id| can_play(&root, *id, PlayerId(1)))
            .collect::<Vec<_>>();
        assert_eq!(restored.len(), 1);
        assert!(cost_id(&root, restored[0], PlayerId(1)).is_some());
    }
    let result = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: subject },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(pending) = result else {
        panic!("Mayhem cost: {result:?}");
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: vec![pending.sources[0]],
                ..Default::default()
            }),
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))),
        &[old_graveyard]
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}
