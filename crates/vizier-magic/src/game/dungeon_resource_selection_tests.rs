//! A distinct payment leaves every permanent on the battlefield until selection is complete.
use super::venture_proofs::dungeon_room_effect_tests::{DEVICE, answer, enter};
use crate::game::test_support::{self, Driver};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicOutcome};
use vizier_core::{MatchId, PlayerId};

const SACRIFICE: &str = "Discard a card and sacrifice a creature, an artifact, and a land.";
const HYBRID: &str = "00000000-0000-4000-8000-00000000d024";
const HYBRID_SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000d024","name":"Generic Artifact Creature","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature","power":"1","toughness":"1"}"#;

#[test]
fn distinct_room_sacrifices_only_after_all_permanents_are_chosen() {
    use crate::state::{MagicEventKind, ZoneMoveReason};
    const EXTRA: &str = "00000000-0000-4000-8000-00000000d023";
    let dungeon = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000d021","name":"Generic Resource Dungeon","layout":"normal","type_line":"Dungeon","oracle_text":format!("Entry — {SACRIFICE} (Leads to: Bottom)\nBottom — You gain 1 life.")});
    let device = serde_json::json!({"oracle_id":DEVICE,"name":"Generic Venture Artifact","layout":"normal","type_line":"Artifact","oracle_text":"{0}: Venture into the dungeon."});
    let extra = serde_json::json!({"oracle_id":EXTRA,"name":"Generic Extra Artifact","layout":"normal","type_line":"Artifact","oracle_text":"Indestructible"});
    let pack = CardPack::from_json_lines(&format!(
        "{}\n{dungeon}\n{device}\n{extra}\n{HYBRID_SOURCE}",
        test_support::CARDS,
    ))
    .unwrap();
    let (mut engine, _, mut driver, objects, _) = test_support::setup_battlefield_with_pack(
        MatchId([79; 16]),
        pack,
        &[DEVICE, EXTRA, HYBRID],
        &[],
    );
    enter(&mut engine, &mut driver, objects[0]);
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(first) = driver.pass_holder(&mut engine) else {
        panic!("issued distinct sacrifice choice");
    };
    let MagicOutcome::SuspendedObjectGroup(second) =
        answer(&mut engine, &mut driver, &first, vec![objects[0]])
    else {
        panic!("issued second distinct choice");
    };
    assert!(second.candidates.contains(&objects[2]));
    assert!(!second.candidates.contains(&objects[1]));
    let MagicOutcome::SuspendedObjectGroup(third) =
        answer(&mut engine, &mut driver, &second, vec![objects[2]])
    else {
        panic!("issued third distinct choice");
    };
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    for object in &objects {
        assert!(engine.objects_in(battlefield).contains(object));
    }
    let land = third.candidates[0];
    assert!(matches!(
        answer(&mut engine, &mut driver, &third, vec![land]),
        MagicOutcome::Committed(_)
    ));
    let sacrifice = engine
        .batches()
        .last()
        .unwrap()
        .events
        .iter()
        .find_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch)
                if batch
                    .transitions
                    .iter()
                    .any(|entry| entry.reason == ZoneMoveReason::Sacrifice) =>
            {
                Some(batch)
            }
            _ => None,
        })
        .expect("one simultaneous sacrifice");
    assert!(sacrifice.simultaneous);
    let mut sacrificed = sacrifice
        .transitions
        .iter()
        .map(|entry| entry.old_object)
        .collect::<Vec<_>>();
    sacrificed.sort_unstable();
    let mut expected = [objects[0], objects[2], land];
    expected.sort_unstable();
    assert_eq!(sacrificed, expected);
    assert!(engine.objects_in(battlefield).contains(&objects[1]));
}

#[test]
fn distinct_spell_sacrifice_rebuilds_both_recipient_roots() {
    const SPELL: &str = "00000000-0000-4000-8000-00000000d025";
    let source = serde_json::json!({"oracle_id":SPELL,"name":"Generic Sacrifice Spell","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":SACRIFICE});
    let mut engine = test_support::engine_with_card_source_and_opening(
        MatchId([80; 16]),
        &format!("{}\n{HYBRID_SOURCE}\n{source}", test_support::CARDS),
        &[test_support::FOREST, test_support::FOREST, HYBRID, SPELL],
        &[test_support::FOREST; 4],
        4,
    );
    let mut driver = Driver::new();
    let player = PlayerId(1);
    test_support::play_land(&mut engine, &mut driver, player, test_support::FOREST);
    let cast = |engine: &mut crate::MagicEngine, driver: &mut Driver, oracle| {
        let object = test_support::object_in(engine, Some(player), ZoneKind::Hand, oracle);
        driver.commit(engine, player, MagicCommand::CastSpell { object });
    };
    cast(&mut engine, &mut driver, HYBRID);
    driver.resolve(&mut engine);
    cast(&mut engine, &mut driver, SPELL);
    driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedObjectGroup(discard) = driver.pass_holder(&mut engine) else {
        panic!("issued spell discard choice");
    };
    let MagicOutcome::SuspendedObjectGroup(first) = answer(
        &mut engine,
        &mut driver,
        &discard,
        discard.candidates.clone(),
    ) else {
        panic!("issued spell sacrifice choice");
    };
    let hybrid = test_support::object_in(&engine, None, ZoneKind::Battlefield, HYBRID);
    let land = test_support::object_in(&engine, None, ZoneKind::Battlefield, test_support::FOREST);
    let MagicOutcome::SuspendedObjectGroup(second) =
        answer(&mut engine, &mut driver, &first, vec![hybrid])
    else {
        panic!("issued spell land choice");
    };
    assert_eq!(second.candidates, [land]);
    assert!(matches!(
        answer(&mut engine, &mut driver, &second, vec![land]),
        MagicOutcome::Committed(_)
    ));
}
