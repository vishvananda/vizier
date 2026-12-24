//! Two piles of 1,000 objects (rule 700.3): the separation is one choice of
//! any number of them, the choice of a pile is one choice of two, and only the
//! objects of the chosen pile are affected.
use super::test_support::{Driver, crowded_engine, object_in};
use super::*;
use crate::CardPack;
use crate::game::resolution_evaluation::piles;
use crate::state::ZoneKind;

const SPELL: &str = "00000000-0000-4000-8000-00000000d111";
const GRUNT: &str = "00000000-0000-4000-8000-00000000d112";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d111","name":"Generic Sorting","layout":"normal","type_line":"Sorcery","mana_cost":"{0}","oracle_text":"Separate all creatures target player controls into two piles. Destroy all creatures in the pile of that player's choice. They can't be regenerated.","keywords":[]}
{"oracle_id":"00000000-0000-4000-8000-00000000d112","name":"Generic Grunt","layout":"normal","type_line":"Creature — Soldier","mana_cost":"{0}","oracle_text":"","keywords":[],"power":"1","toughness":"1"}"#;

#[test]
fn two_piles_of_a_thousand_creatures() {
    const CREATURES: usize = 1_000;
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let groups = [
        (SPELL, ZoneKind::Hand, 1),
        (GRUNT, ZoneKind::Battlefield, CREATURES),
    ]
    .map(|(oracle, zone, count)| (pack.id_for_oracle(oracle).unwrap(), zone, count));
    let mut engine = crowded_engine(vizier_core::MatchId([83; 16]), pack, &groups);
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        spell,
        crate::Target::Player(PlayerId(1)),
    );
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    let separation = engine.pending_object_group_decision().unwrap();
    assert_eq!(separation.player, PlayerId(1));
    assert_eq!(
        (separation.minimum, separation.maximum),
        (0, u32::try_from(CREATURES).unwrap())
    );
    assert!(piles::separating(&engine));
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseObjectGroup {
            decision_id: separation.id,
            decision_revision: separation.expected_revision,
            objects: separation.candidates[..300].to_vec(),
        },
        String::new(),
    );
    let MagicOutcome::SuspendedValueChoice(choice) = outcome else {
        panic!("pile choice: {outcome:?}");
    };
    assert_eq!(choice.player, PlayerId(1));
    assert_eq!(choice.candidates.len(), 2);
    assert_eq!(
        piles::label(&engine, 0).as_deref(),
        Some("First pile (Generic Grunt x300)")
    );
    assert_eq!(
        piles::label(&engine, 1).as_deref(),
        Some("Second pile (Generic Grunt x700)")
    );
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: choice.candidates[1],
        },
    );
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    assert_eq!(engine.objects_in(battlefield).len(), 300);
}
