use super::*;
use crate::MagicEngine;
use crate::game::evaluator::RuntimeQueries;
use crate::game::test_support::{
    BEARS, CARDS, Driver, FOREST, recipient_truth, setup_battlefield_with_pack,
};
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

fn leave(engine: &mut MagicEngine, driver: &mut Driver, object: ObjectId, zone: ZoneKind) {
    let owner = engine.rules_query().owner(object).unwrap();
    let owner = if matches!(zone, ZoneKind::Exile) {
        None
    } else {
        Some(owner)
    };
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(zone, owner),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(
        matches!(outcome, super::super::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
    driver.next_command += 1;
}

fn roots(engine: &MagicEngine, expected: bool) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let root = MagicEngine::from_semantic_graph(
            MatchId([93; 16]),
            [93; 32],
            engine.card_pack().clone(),
            &graph,
            &recipient_truth(engine, &graph),
        )
        .unwrap();
        assert_eq!(root.rules_query().void_condition(), Some(expected));
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

pub(in crate::game) fn nonland_departures_use_event_types_persist_without_journal_and_expire() {
    const OBSERVER: &str = "00000000-0000-4000-8000-000000007187";
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007187","name":"Generic Void Root Observer","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Void — At the beginning of your end step, if a nonland permanent left the battlefield this turn or a spell was warped this turn, put a +1/+1 counter on this creature.","power":"2","toughness":"3","keywords":["Void"]}"#;
    for zone in [
        ZoneKind::Hand,
        ZoneKind::Graveyard,
        ZoneKind::Exile,
        ZoneKind::Library,
    ] {
        let pack = crate::CardPack::from_json_lines(&format!("{CARDS}\n{SOURCE}")).unwrap();
        let (mut engine, _, mut driver, first, _) = setup_battlefield_with_pack(
            MatchId(*b"void-history-001"),
            pack,
            &[BEARS, OBSERVER],
            &[],
        );
        assert_eq!(engine.rules_query().void_condition(), Some(false));
        let forest =
            super::super::test_support::object_in(&engine, None, ZoneKind::Battlefield, FOREST);
        leave(&mut engine, &mut driver, forest, zone);
        assert_eq!(
            engine.rules_query().void_condition(),
            Some(false),
            "a land departing is excluded"
        );
        leave(&mut engine, &mut driver, first[0], zone);
        assert_eq!(engine.rules_query().void_condition(), Some(true));
        driver.checkpoint(&engine);
        let journal = std::mem::take(&mut engine.batches);
        roots(&engine, true);
        engine.batches = journal;
        driver.finish_turn(&mut engine);
        assert_eq!(engine.rules_query().void_condition(), Some(false));
    }
}

pub(in crate::game) fn warp_is_recorded_at_cast_before_resolution_and_survives_checkpoint() {
    use crate::state::ModeId;
    use crate::{MagicCommand, MagicOutcome};
    const ID: &str = "00000000-0000-4000-8000-000000007186";
    const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007186","name":"Generic History Warper","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Warp {0}","power":"1","toughness":"2","keywords":["Warp"]}"#;
    for warped in [false, true] {
        let pack = crate::CardPack::from_json_lines(&format!("{CARDS}\n{SOURCE}")).unwrap();
        let card = pack.id_for_oracle(ID).unwrap();
        let forest = pack.id_for_oracle(FOREST).unwrap();
        let mut engine = MagicEngine::new_with_opening_hands(
            MatchId(*b"void-history-002"),
            [31; 32],
            pack,
            [
                (PlayerId(1), vec![card; 20]),
                (PlayerId(2), vec![forest; 20]),
            ],
            2,
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let object =
            super::super::test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, ID);
        let MagicOutcome::SuspendedModes(decision) = engine.submit(
            driver.meta(&engine, PlayerId(1)),
            MagicCommand::CastSpell { object },
        ) else {
            panic!("warp election");
        };
        assert_eq!(
            engine.rules_query().void_condition(),
            Some(false),
            "announcing is not casting"
        );
        driver.commit(
            &mut engine,
            PlayerId(1),
            decision
                .choose_modes(vec![ModeId(if warped { 2 } else { 1 })])
                .unwrap(),
        );
        assert_eq!(engine.rules_query().void_condition(), Some(warped));
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        roots(&engine, warped);
    }
}
