//! Station counter gates compose with ordinary characteristic layers and grants.
use super::test_support::{change_power, object_in};
use super::{MagicEngine, combat_trigger_definitions};
use crate::game::evaluator::RuntimeQueries;
use crate::state::ZoneKind;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_content_magic::TriggerEventKind;
use vizier_core::{CheckedI64, MatchId, PlayerId};

pub(super) fn assert_counter_gated_animation_and_ability_grants() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000001801","name":"Generic Layered Station","layout":"normal","type_line":"Artifact — Spacecraft","oracle_text":"Station\n3+ | Flying, haste\nWhenever this creature attacks, it gets +1/+0 until end of turn.","power":"4","toughness":"5","keywords":["Station"]}
{"oracle_id":"00000000-0000-4000-8000-000000001802","name":"Generic Activated Station","layout":"normal","type_line":"Artifact","oracle_text":"Station\n2+ | {0}: Draw a card.","keywords":["Station"]}"#;
    let pack = CardPack::from_json_lines(source).expect("station pack");
    let first = "00000000-0000-4000-8000-000000001801";
    let second = "00000000-0000-4000-8000-000000001802";
    let creature = pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let flying = pack.catalog().registries.keywords.id_for("Flying").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId(*b"station-layers01"),
        [39; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: [first, second]
                .map(|oracle| PuzzleCard {
                    definition: pack.id_for_oracle(oracle).unwrap(),
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .into(),
        },
    )
    .unwrap();
    let ship = object_in(&engine, None, ZoneKind::Battlefield, first);
    let activated = object_in(&engine, None, ZoneKind::Battlefield, second);
    let set_charge = |engine: &mut MagicEngine, object, count| {
        engine
            .state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .counters
            .insert(super::CHARGE_COUNTER, CheckedI64::new(count));
    };
    for count in [0, 2, 3, 2] {
        set_charge(&mut engine, ship, count);
        let current = engine.current_characteristics(ship).unwrap();
        assert_eq!(current.type_line.card_types.contains(&creature), count >= 3);
        assert_eq!(current.keywords.contains(&flying), count >= 3);
        assert_eq!(
            current.power.map(CheckedI64::get),
            (count >= 3).then_some(4)
        );
        assert_eq!(
            engine
                .rules_query()
                .object_power(&crate::state::ObjectReference::Live(ship)),
            Some(if count >= 3 { 4 } else { 0 }),
            "undefined power is zero when used by a rule"
        );
        assert_eq!(
            combat_trigger_definitions::definitions(
                &engine,
                ship,
                TriggerEventKind::AttackersDeclared,
            )
            .unwrap()
            .len(),
            usize::from(count >= 3)
        );
    }
    set_charge(&mut engine, ship, 3);
    change_power(&mut engine, ship, 2);
    assert_eq!(
        engine
            .current_characteristics(ship)
            .unwrap()
            .power
            .unwrap()
            .get(),
        6,
        "animation base values precede later modifiers"
    );
    assert!(
        engine
            .effective_activated_ability_definition(activated, 1)
            .is_none()
    );
    set_charge(&mut engine, activated, 2);
    assert!(
        engine
            .effective_activated_ability_definition(activated, 1)
            .is_some()
    );
    set_charge(&mut engine, activated, 1);
    assert!(
        engine
            .effective_activated_ability_definition(activated, 1)
            .is_none()
    );
}
