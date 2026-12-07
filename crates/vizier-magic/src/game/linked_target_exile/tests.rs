use crate::game::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};
const HOST: &str = "00000000-0000-4000-8000-00000000e601";
const LAND: &str = "00000000-0000-4000-8000-00000000e602";
const KILL: &str = "00000000-0000-4000-8000-00000000e603";

fn puzzle() -> MagicEngine {
    let source = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e601","name":"Generic Linked Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"When this creature enters, exile target land.\nWhen this creature leaves the battlefield, return the exiled card to the battlefield under its owner's control."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e602","name":"Generic Linked Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000e603","name":"Generic Host Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#,
    );
    let pack = CardPack::from_json_lines(source).unwrap();
    let cards = [
        (HOST, PlayerId(1), ZoneKind::Hand),
        (LAND, PlayerId(2), ZoneKind::Battlefield),
        (KILL, PlayerId(1), ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(id, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([60; 16]),
        [60; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(super) fn targeted_link_returns_only_after_the_leave_trigger_and_replays() {
    let mut engine = puzzle();
    let mut driver = Driver::new();
    let host = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, HOST);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: host },
    );
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::Suspended(decision) => break decision,
            MagicOutcome::Committed(_) => {
                if let Some(decision) = engine.pending_target_decision() {
                    break decision;
                }
            }
            outcome => panic!("entry target: {outcome:?}"),
        }
    };
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose_single(Target::Object(land)).unwrap(),
    );
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert_eq!(
        engine.state.active_effects().count(),
        1,
        "{:?}",
        engine.state.active_effects().collect::<Vec<_>>()
    );
    driver.checkpoint(&engine);
    let host = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let kill = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, KILL);
    driver.cast_target(&mut engine, PlayerId(1), kill, Target::Object(host));
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1,
        "effects {:?}",
        engine.state.active_effects().collect::<Vec<_>>()
    );
    driver.checkpoint(&engine);
    driver.pass_window(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .is_empty(),
        "effects {:?}",
        engine.state.active_effects().collect::<Vec<_>>()
    );
    let returned = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    assert_ne!(returned, land);
    assert_eq!(engine.owner(returned), Some(PlayerId(2)));
    assert_eq!(engine.controller(returned), Some(PlayerId(2)));
}
