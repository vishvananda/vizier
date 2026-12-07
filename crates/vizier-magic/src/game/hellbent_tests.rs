use super::test_support::move_to_zone;
use super::*;
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn empty_hand_death_trigger_survives_source_departure_and_rechecks_controller() {
    let cards = r#"{"oracle_id":"00000000-0000-4000-8000-000000004201","name":"Generic Hellbent Death","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Hellbent — When this creature dies, if you have no cards in hand, target creature gets -2/-1 until end of turn.","keywords":["Hellbent"]}
{"oracle_id":"00000000-0000-4000-8000-000000004202","name":"Generic Target","layout":"normal","type_line":"Creature","power":"4","toughness":"5","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000004203","name":"Generic Hand Card","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#;
    let pack = CardPack::from_json_lines(cards).unwrap();
    let source_def = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004201")
        .unwrap();
    let target_def = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004202")
        .unwrap();
    let prop_def = pack
        .id_for_oracle("00000000-0000-4000-8000-000000004203")
        .unwrap();
    let puzzle = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut engine = MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [1; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                puzzle(source_def, PlayerId(1), ZoneKind::Battlefield),
                puzzle(target_def, PlayerId(2), ZoneKind::Battlefield),
                puzzle(prop_def, PlayerId(1), ZoneKind::Library),
            ],
        },
    )
    .unwrap();
    let subject = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| engine.card_definition(*id) == Some(source_def))
        .unwrap();
    let ability = engine
        .pack
        .catalog()
        .abilities
        .iter()
        .find(|ability| ability.trigger.is_some())
        .unwrap()
        .clone();
    let program = engine
        .pack
        .catalog()
        .program(ability.trigger.as_ref().unwrap().condition_program.unwrap())
        .unwrap();
    assert_eq!(
        program.parameters.len(),
        1,
        "controller-only guard needs no live source"
    );
    assert!(
        super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &ObjectReference::Live(subject),
            PlayerId(1),
            &ability
        )
        .unwrap()
    );
    move_to_zone(
        &mut engine,
        subject,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        91,
    );
    assert!(
        engine.pending_target_decision().is_some(),
        "death trigger must request its target after source leaves"
    );
    let departed = ObjectReference::LastKnown(engine.state.last_known.iter().next().unwrap().0);
    assert!(
        super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &departed,
            PlayerId(1),
            &ability
        )
        .unwrap()
    );
    let card = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        92,
    );
    assert!(
        !super::trigger_condition::boundary_holds(
            engine.rules_query(),
            &departed,
            PlayerId(1),
            &ability
        )
        .unwrap(),
        "a refilled hand suppresses the captured trigger"
    );
}
