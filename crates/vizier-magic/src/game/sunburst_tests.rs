use super::*;
use crate::game::test_support::{CARDS, setup_battlefield};
use crate::state::{CopyState, derive_copiable_values};
use vizier_core::MatchId;

const CREATURE: &str = "00000000-0000-4000-8000-00000000a044";
const ARTIFACT: &str = "00000000-0000-4000-8000-00000000b044";
const ANIMATOR: &str = "00000000-0000-4000-8000-00000000c044";
const SOURCES: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000a044","name":"Generic Creature Sunburst","layout":"normal","type_line":"Artifact Creature","mana_cost":"{3}","oracle_text":"Sunburst","power":"1","toughness":"1"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000b044","name":"Generic Noncreature Sunburst","layout":"normal","type_line":"Artifact","mana_cost":"{3}","oracle_text":"Sunburst"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-00000000c044","name":"Generic Entry Animator","layout":"normal","type_line":"Enchantment","mana_cost":"{3}","oracle_text":"Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn."}"#,
);

pub(crate) fn incoming_copy_types_choose_counter_kind_without_mutating_the_game() {
    let (engine, _, _, subjects, _) = setup_battlefield(
        MatchId([44; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[CREATURE, ARTIFACT],
        &[],
    );
    let before = engine.serialization_record();
    for (object, target, expected) in [
        (subjects[0], subjects[1], CounterKind::Charge),
        (subjects[1], subjects[0], CounterKind::PlusOnePlusOne),
    ] {
        let copiable = derive_copiable_values(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            target,
        )
        .unwrap();
        let abilities = copiable.abilities.clone();
        let copy = CopyState {
            copied_from: ObjectReference::Live(target),
            creator: None,
            established_at: engine.state.next_timestamp,
            copiable,
            beneath: Vec::new(),
            other_face: None,
            other_face_nonmodal: false,
        };
        assert_eq!(
            entry_counter(&engine, object, PlayerId(1), &abilities, Some(&copy)).unwrap(),
            Some(expected)
        );
        let restored =
            MagicEngine::from_serialization_record(engine.card_pack().clone(), before.clone())
                .unwrap();
        assert_eq!(
            entry_counter(&restored, object, PlayerId(1), &abilities, Some(&copy)).unwrap(),
            Some(expected)
        );
    }
    assert_eq!(engine.serialization_record(), before);
}

pub(crate) fn entry_preview_respects_existing_ability_removal() {
    let (engine, _, _, subjects, _) = setup_battlefield(
        MatchId([45; 16]),
        &format!("{CARDS}\n{SOURCES}"),
        &[CREATURE, ARTIFACT, ANIMATOR],
        &[],
    );
    let id = engine.pack.id_for_oracle(ARTIFACT).unwrap();
    let abilities = engine
        .pack
        .abilities(id)
        .iter()
        .map(|ability| ability.id)
        .collect::<Vec<_>>();
    assert_eq!(
        entry_counter(&engine, subjects[1], PlayerId(1), &abilities, None).unwrap(),
        None
    );
}
