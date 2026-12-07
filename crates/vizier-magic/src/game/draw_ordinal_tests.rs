//! Exercise the Oracle trigger across draw instructions, replacement, and checkpoints.
use super::super::test_support::Driver;
use super::super::{CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{DrawInstruction, ObjectReference, RulesSource, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

fn setup(replacement: bool) -> (MagicEngine, Driver, ObjectId) {
    let pack = CardPack::from_json_lines(include_str!(
        "../../../../fixtures/cards/second-draw-foundation.jsonl"
    ))
    .unwrap();
    let observer = pack
        .id_for_oracle("00000000-0000-4000-8000-000000001291")
        .unwrap();
    let filler = pack
        .id_for_oracle("00000000-0000-4000-8000-000000001292")
        .unwrap();
    let renewal = pack
        .id_for_oracle("00000000-0000-4000-8000-000000001293")
        .unwrap();
    let mut cards = vec![(observer, PlayerId(1), ZoneKind::Battlefield)];
    if replacement {
        cards.push((renewal, PlayerId(1), ZoneKind::Battlefield));
        cards.push((observer, PlayerId(1), ZoneKind::Library));
    }
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend(std::iter::repeat_n(
            (filler, player, ZoneKind::Library),
            if replacement { 2 } else { 8 },
        ));
    }
    let engine = MagicEngine::new_puzzle(
        MatchId([29; 16]),
        [12; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: cards
                .into_iter()
                .map(|(definition, owner, zone)| PuzzleCard {
                    definition,
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    (engine, Driver::new(), source)
}

fn draw(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    source: ObjectId,
    player: PlayerId,
    count: i64,
) {
    let next_command = driver.next_command;
    let apply = |engine: &mut MagicEngine| {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(next_command),
            actor: ActorId(101),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        engine.commit_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(source)),
            super::super::command::BoundaryPlan {
                draws: vec![DrawInstruction {
                    player,
                    count,
                    observation: None,
                }],
                ..Default::default()
            },
        )
    };
    let result = apply(engine);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    for restored in &mut driver.restored {
        assert_eq!(apply(restored), result);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
    }
    driver.next_command += 1;
}

fn power(engine: &MagicEngine, source: ObjectId) -> i64 {
    engine
        .current_characteristics(source)
        .unwrap()
        .power
        .unwrap()
        .get()
}

pub(crate) fn batch_draws_capture_second_before_resolution_and_reset_on_opponent_turn() {
    let (mut engine, mut driver, source) = setup(false);
    driver.enter_main(&mut engine);
    draw(&mut engine, &mut driver, source, PlayerId(1), 3);
    assert_eq!(
        super::super::query::active_game(&engine.state).players[&PlayerId(1)]
            .turn_usage
            .cards_drawn
            .get(),
        3
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    assert_eq!(power(&engine, source), 2);
    driver.checkpoint(&engine);
    draw(&mut engine, &mut driver, source, PlayerId(1), 1);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    driver.resolve(&mut engine);
    assert_eq!(power(&engine, source), 3);
    draw(&mut engine, &mut driver, source, PlayerId(2), 2);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert_eq!(power(&engine, source), 3);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(
        super::super::query::active_game(&engine.state).players[&PlayerId(1)]
            .turn_usage
            .cards_drawn
            .get(),
        0
    );
    draw(&mut engine, &mut driver, source, PlayerId(1), 2);
    driver.resolve(&mut engine);
    assert_eq!(power(&engine, source), 4);
    driver.checkpoint(&engine);
}

pub(crate) fn replaced_occurrences_do_not_advance_the_actual_draw_ordinal() {
    let (mut engine, mut driver, source) = setup(true);
    driver.enter_main(&mut engine);
    draw(&mut engine, &mut driver, source, PlayerId(1), 3);
    assert_eq!(
        super::super::query::active_game(&engine.state).players[&PlayerId(1)]
            .turn_usage
            .cards_drawn
            .get(),
        2
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(power(&engine, source), 3);
    driver.checkpoint(&engine);
}
