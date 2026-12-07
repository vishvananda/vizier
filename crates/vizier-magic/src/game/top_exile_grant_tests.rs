//! An uncredited move cannot end a previous exact exile grant.
use super::{ExileAttempt, ObjectReference, ZoneChangeRequest, ZoneKind};
use crate::game::command::InitialMutation;
use crate::game::test_support::{BEARS, CARDS, Driver, FOREST};
use crate::state::{CauseRef, ObjectRole, RegionPlacement, RuleTag, RulesSource};
use crate::{CardPack, MagicEngine, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

#[test]
fn redirected_top_exile_preserves_the_previous_grant() {
    const RISE: &str = "52b3a979-3b93-4441-9237-0c8a754e5523";
    let rise = include_str!("../../../../fixtures/cards/sets/THB/candidates.jsonl")
        .lines()
        .find(|line| line.contains(RISE))
        .unwrap();
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{rise}")).unwrap();
    let player = PlayerId(1);
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (RISE, ZoneKind::Battlefield, 0),
            (BEARS, ZoneKind::Battlefield, 2),
            (FOREST, ZoneKind::Library, 0),
            (FOREST, ZoneKind::Library, 0),
        ]
        .into_iter()
        .map(|(oracle, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: player,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([207; 16]), [208; 32], pack, &setup).unwrap();
    Driver::new().finish_turn(&mut engine);
    let prior = engine
        .rules_query()
        .effects()
        .map(|(_, effect)| effect)
        .find(|effect| super::validate(engine.rules_query(), effect))
        .expect("previous exile grant");
    let library = engine.location(ZoneKind::Library, Some(player));
    let card = *engine.objects_in(library).last().unwrap();
    let destination = |location| {
        ZoneChangeRequest::move_to(
            card,
            engine.state.active_game_id(),
            location,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    };
    let RulesSource::Object(ObjectReference::Live(source)) = prior.source else {
        panic!("live producer");
    };
    let attempt = ExileAttempt {
        source: ObjectReference::Live(source),
        player,
        program: prior.program,
        request: destination(engine.location(ZoneKind::Exile, None)),
    };
    // Feed the real checked movement pipeline the redirected destination. No
    // printed replacement currently redirects a library-to-exile move.
    let redirected = destination(engine.location(ZoneKind::Graveyard, Some(player)));
    let rule = RuleTag(997);
    let (state, events) = engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(rule),
            CauseRef::Rule(rule),
            vec![InitialMutation::ZoneChanges(vec![redirected])],
        )
        .unwrap();
    let query = engine.query_environment().query(&state);
    assert_eq!(attempt.after_arrival(query, &events).unwrap(), None);
    assert_eq!(query.effect(prior.id), Some(prior));
}
