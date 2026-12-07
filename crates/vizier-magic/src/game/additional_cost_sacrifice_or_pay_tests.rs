use super::*;
use crate::game::test_support::object_in;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const HOST: &str = "00000000-0000-4000-8000-0000000000a1";
const CREATURE: &str = "00000000-0000-4000-8000-0000000000a2";
const ENCHANTMENT: &str = "00000000-0000-4000-8000-0000000000a3";
const LAND: &str = "00000000-0000-4000-8000-0000000000a4";

fn fixture() -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Alternative Cost","layout":"normal","mana_cost":"{1}{B}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, sacrifice a creature or enchantment or pay {2}.\nGeneric Alternative Cost deals 5 damage to target creature. If that creature would die this turn, exile it instead."}),
        serde_json::json!({"oracle_id":CREATURE,"name":"Generic Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":ENCHANTMENT,"name":"Generic Enchantment Creature","layout":"normal","mana_cost":"{0}","type_line":"Enchantment Creature","power":"1","toughness":"2","oracle_text":""}),
        serde_json::json!({"oracle_id":LAND,"name":"Generic Land","layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":""}),
    ]
    .iter()
    .map(ToString::to_string)
    .collect::<Vec<_>>()
    .join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [
        (HOST, PlayerId(1), ZoneKind::Hand),
        (CREATURE, PlayerId(1), ZoneKind::Battlefield),
        (ENCHANTMENT, PlayerId(1), ZoneKind::Battlefield),
        (LAND, PlayerId(1), ZoneKind::Battlefield),
        (CREATURE, PlayerId(2), ZoneKind::Battlefield),
    ]
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    MagicEngine::new_puzzle(
        MatchId([0xa1; 16]),
        [0xa1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(in crate::game) fn sacrifice_or_pay_offers_only_legal_permanents_and_selects_the_matching_payment()
 {
    let engine = fixture();
    let player = PlayerId(1);
    let host = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
    let subject = InFlightSubject::Cast(host);
    let creature = object_in(&engine, None, ZoneKind::Battlefield, CREATURE);
    let enchantment = object_in(&engine, None, ZoneKind::Battlefield, ENCHANTMENT);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    let foreign_creature = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(PlayerId(2)))
        .unwrap();

    let choices = StackChoices::default();
    let offered = engine.pending_sacrifice_objects(player, subject, &choices);
    assert!(offered.contains(&creature));
    assert!(offered.contains(&enchantment));
    assert!(!offered.contains(&land));
    assert!(!offered.contains(&foreign_creature));
    assert_eq!(surcharge(&engine, subject, &choices), 2);
    assert_eq!(
        surcharge(
            &engine,
            subject,
            &preflight_choices(&engine, player, subject, &choices)
        ),
        0
    );

    let mut sacrifice = StackChoices::default();
    sacrifice
        .ordered_objects
        .push(ObjectReference::Live(creature));
    assert!(engine.additional_costs_satisfied(player, subject, &sacrifice));
    assert_eq!(surcharge(&engine, subject, &sacrifice), 0);
    assert!(engine.additional_costs_satisfied(player, subject, &choices));
}
