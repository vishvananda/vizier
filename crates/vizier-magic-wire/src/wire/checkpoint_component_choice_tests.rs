use super::*;

#[path = "checkpoint_outside_ancestry_tests.rs"]
mod ancestry;

const RING: &str = "c79b9187-cbfe-43a0-bdc8-4f7e0d215607";
const DRAW_DEVICE: &str = "00000000-0000-4000-8000-000000000191";
const OUTSIDE_ALPHA: &str = "00000000-0000-4000-8000-000000000192";
const OUTSIDE_BETA: &str = "00000000-0000-4000-8000-000000000193";

const CARDS: &str = r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","keywords":[],"produced_mana":["R"]}
{"oracle_id":"c79b9187-cbfe-43a0-bdc8-4f7e0d215607","name":"Ring of Ma'rûf","layout":"normal","mana_cost":"{5}","type_line":"Artifact","oracle_text":"{5}, {T}, Exile this artifact: The next time you would draw a card this turn, instead put a card you own from outside the game into your hand.","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-4000-8000-000000000191","name":"Checkpoint Draw Device","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Draw a card.","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-4000-8000-000000000192","name":"Checkpoint Outside Alpha","layout":"normal","mana_cost":"{1}","type_line":"Creature — Bear","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-4000-8000-000000000193","name":"Checkpoint Outside Beta","layout":"normal","mana_cost":"{2}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[],"produced_mana":null}"#;

fn commit(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, command: MagicCommand) {
    let label = format!("{command:?}");
    let outcome = engine.submit(player_meta(engine, player, *next), command);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "{label}: {outcome:?}"
    );
    *next += 1;
}

fn pass_window(engine: &mut MagicEngine, next: &mut u64) -> MagicOutcome {
    let mut outcome = None;
    for _ in 0..2 {
        let holder = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("priority holder");
        outcome = Some(engine.submit(
            player_meta(engine, holder, *next),
            MagicCommand::PassPriority,
        ));
        *next += 1;
    }
    outcome.expect("two priority passes")
}

fn give_priority(engine: &mut MagicEngine, next: &mut u64, player: PlayerId) {
    for _ in 0..4 {
        let holder = engine
            .project(player)
            .priority
            .holder
            .expect("priority holder");
        if holder == player {
            return;
        }
        commit(engine, next, holder, MagicCommand::PassPriority);
    }
    panic!("priority did not reach player");
}

#[test]
fn component_pending_command_outcome_and_cursor_round_trip() {
    let pack = fixture_pack();
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([6; 16]),
        [1; 32],
        pack,
        [(PlayerId(1), vec![bolt]), (PlayerId(2), vec![bolt])],
        1,
    )
    .expect("engine");
    let source = ObjectId::from_parts(47, 1);
    let component = crate::state::CardComponentId::from_index(71);
    let decision = crate::PendingComponentDecision {
        id: DecisionId(68),
        player: PlayerId(1),
        authority: PlayerId(1),
        source: Some(source),
        expected_revision: StateRevision(48),
        candidates: vec![component],
    };
    assert_eq!(
        decode_pending_component(encode_pending_component(&decision)).expect("pending component"),
        decision
    );
    assert_eq!(
        decode_outcome(
            encode_outcome(&MagicOutcome::SuspendedComponent(decision.clone())),
            MatchId([6; 16]),
        )
        .expect("stored component outcome"),
        MagicOutcome::SuspendedComponent(decision.clone())
    );
    let answer = decision.choose(component).expect("valid component choice");
    assert_eq!(
        decode_stored_command(encode_stored_command(&answer)).expect("stored component answer"),
        answer
    );

    let mut cursor = InFlightAction::for_component_choice(
        engine.state(),
        meta(&engine, 1),
        PlayerId(1),
        InFlightSubject::TurnBoundary,
        Some(source),
        vec![component],
    )
    .expect("component in-flight");
    cursor
        .select_component(component)
        .expect("stored component selection");
    assert_eq!(
        decode_in_flight(encode_in_flight(&cursor), MatchId([6; 16])).expect("component in-flight"),
        cursor
    );
}

#[test]
fn checkpoint_restores_private_outside_game_component_choice() {
    let pack = CardPack::from_json_lines(CARDS).expect("outside-game pack");
    let forest = pack.id_for_oracle(MOUNTAIN).expect("basic land");
    let ring = pack.id_for_oracle(RING).expect("Ring");
    let draw_device = pack.id_for_oracle(DRAW_DEVICE).expect("draw device");
    let alpha = pack.id_for_oracle(OUTSIDE_ALPHA).expect("outside alpha");
    let beta = pack.id_for_oracle(OUTSIDE_BETA).expect("outside beta");
    let mut engine = MagicEngine::new_shuffled_playtest_match_with_outside_game(
        MatchId([6; 16]),
        [18; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![forest, ring, draw_device]),
            (PlayerId(2), vec![forest, forest, forest]),
        ],
        [(PlayerId(1), vec![alpha, beta]), (PlayerId(2), Vec::new())],
        3,
    )
    .expect("outside-game match");
    let mut next = 1;
    commit(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::KeepOpeningHand,
    );
    commit(
        &mut engine,
        &mut next,
        PlayerId(2),
        MagicCommand::KeepOpeningHand,
    );
    while engine.project(PlayerId(1)).turn.phase != PhaseKind::PrecombatMain
        || engine.project(PlayerId(1)).turn.step.is_some()
    {
        assert!(matches!(
            pass_window(&mut engine, &mut next),
            MagicOutcome::Committed(_)
        ));
    }
    let ring_card = object(&engine, ring, ZoneKind::Hand);
    commit(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::CastSpell { object: ring_card },
    );
    assert!(matches!(
        pass_window(&mut engine, &mut next),
        MagicOutcome::Committed(_)
    ));
    let draw_card = object(&engine, draw_device, ZoneKind::Hand);
    give_priority(&mut engine, &mut next, PlayerId(1));
    commit(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::CastSpell { object: draw_card },
    );
    assert!(matches!(
        pass_window(&mut engine, &mut next),
        MagicOutcome::Committed(_)
    ));
    let ring_permanent = object(&engine, ring, ZoneKind::Battlefield);
    give_priority(&mut engine, &mut next, PlayerId(1));
    commit(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: ring_permanent,
                ability_ordinal: 0,
            },
        },
    );
    assert!(matches!(
        pass_window(&mut engine, &mut next),
        MagicOutcome::Committed(_)
    ));
    let draw_permanent = object(&engine, draw_device, ZoneKind::Battlefield);
    give_priority(&mut engine, &mut next, PlayerId(1));
    commit(
        &mut engine,
        &mut next,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: draw_permanent,
                ability_ordinal: 0,
            },
        },
    );
    let outcome = pass_window(&mut engine, &mut next);
    let MagicOutcome::SuspendedComponent(decision) = outcome else {
        panic!("outside-game choice: {outcome:?}")
    };
    assert_eq!(decision.candidates.len(), 2);
    assert!(engine.project(PlayerId(1)).component.is_some());
    assert!(engine.project(PlayerId(2)).component.is_none());

    let checkpoint = encode_checkpoint_bytes(&engine);
    let mut restored = decode_checkpoint_bytes(&checkpoint, pack).expect("component checkpoint");
    assert_eq!(
        restored.serialization_record(),
        engine.serialization_record()
    );
    let choice = decision
        .choose(decision.candidates[0])
        .expect("outside-game choice");
    let expected = engine.submit(player_meta(&engine, PlayerId(1), next - 1), choice.clone());
    let actual = restored.submit(player_meta(&restored, PlayerId(1), next - 1), choice);
    assert_eq!(actual, expected);
    assert!(matches!(actual, MagicOutcome::Committed(_)));
    assert_eq!(restored.state(), engine.state());
}
