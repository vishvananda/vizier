//! Exercise the external wire crate's engine instance, avoiding duplicate lib-test types.
use mtg::state::{PriorityState, StepKind, ZoneKind};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire as mtg;

pub(super) fn assert_roundtrip(source: &str, oracle: &str) {
    let artifact = crate::game::test_support::oracle_fixture_artifact(source);
    let pack = vizier_magic_wire::CardPack::from_artifact(&artifact).unwrap();
    let spell = pack.id_for_oracle(oracle).unwrap();
    let bearer = pack.id_for_name("Generic Encoding Bearer").unwrap();
    let cards =
        [(spell, ZoneKind::Hand), (bearer, ZoneKind::Battlefield)].map(|(definition, zone)| {
            mtg::PuzzleCard {
                definition,
                zone,
                owner: PlayerId(1),
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }
        });
    let mut engine = mtg::MagicEngine::new_puzzle(
        MatchId([191; 16]),
        [193; 32],
        pack,
        &mtg::PuzzleSetup {
            life: [20, 20],
            cards: cards.to_vec(),
        },
    )
    .unwrap();
    let spell = engine
        .state()
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(mtg::state::CardLikeRepresentation::card_definition)
                == Some(spell)
        })
        .unwrap()
        .0;
    let bearer = engine
        .state()
        .active_objects()
        .find(|(_, row)| {
            row.representation
                .card_like()
                .and_then(mtg::state::CardLikeRepresentation::card_definition)
                == Some(bearer)
        })
        .unwrap()
        .0;
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        mtg::MagicCommand::CastSpell { object: spell },
    );
    let mtg::MagicOutcome::Suspended(target) = outcome else {
        panic!("wire spell target: {outcome:?}")
    };
    committed(&submit(
        &mut engine,
        PlayerId(1),
        target
            .choose_single(mtg::Target::Player(PlayerId(1)))
            .unwrap(),
    ));
    pass(&mut engine);
    pass(&mut engine);
    roundtrip(&engine);
    let encode = engine.pending_object_choice_decision().unwrap();
    committed(&submit(
        &mut engine,
        PlayerId(1),
        encode.choose(bearer).unwrap(),
    ));
    roundtrip(&engine);
    for _ in 0..10 {
        if engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            == Some(StepKind::DeclareAttackers)
        {
            break;
        }
        pass(&mut engine);
    }
    committed(&submit(
        &mut engine,
        PlayerId(1),
        mtg::MagicCommand::DeclareAttackers {
            attackers: vec![bearer],
            defender: PlayerId(2),
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    ));
    pass(&mut engine);
    pass(&mut engine);
    committed(&submit(
        &mut engine,
        PlayerId(2),
        mtg::MagicCommand::DeclareBlockers { blocks: Vec::new() },
    ));
    pass(&mut engine);
    pass(&mut engine);
    roundtrip(&engine);
    pass(&mut engine);
    pass(&mut engine);
    roundtrip(&engine);
    let cast = engine.pending_object_choice_decision().unwrap();
    let outcome = submit(
        &mut engine,
        PlayerId(1),
        cast.choose(cast.candidates[0]).unwrap(),
    );
    let mtg::MagicOutcome::Suspended(target) = outcome else {
        panic!("wire copy target: {outcome:?}")
    };
    roundtrip(&engine);
    committed(&submit(
        &mut engine,
        PlayerId(1),
        target
            .choose_single(mtg::Target::Player(PlayerId(2)))
            .unwrap(),
    ));
    roundtrip(&engine);
}

fn submit(
    engine: &mut mtg::MagicEngine,
    player: PlayerId,
    command: mtg::MagicCommand,
) -> mtg::MagicOutcome {
    engine.submit(
        mtg::MagicCommandMeta {
            match_id: engine.match_id(),
            actor: ActorId(u64::from(player.0)),
            command_id: engine
                .pending_command_id()
                .unwrap_or(ClientCommandId(engine.state().revision().0 + 100)),
            player,
            base_revision: engine.state().revision(),
            origin: mtg::CommandOrigin::Player,
        },
        command,
    )
}
fn committed(outcome: &mtg::MagicOutcome) {
    assert!(
        matches!(outcome, mtg::MagicOutcome::Committed(_)),
        "{outcome:?}"
    );
}
fn pass(engine: &mut mtg::MagicEngine) {
    let PriorityState::Window { holder, .. } = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
    else {
        panic!("wire priority")
    };
    let outcome = submit(engine, holder, mtg::MagicCommand::PassPriority);
    assert!(
        matches!(
            outcome,
            mtg::MagicOutcome::Committed(_) | mtg::MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
}
fn roundtrip(engine: &mtg::MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let cursor = mtg::recipient::ObservationCursor::new(
            mtg::recipient::StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: mtg::recipient::CURSOR_SCHEMA,
            },
            mtg::recipient::Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let mut projection = mtg::ViewerProjection::for_player_view(viewer, 42);
        let view = engine
            .player_view(&mut projection, cursor, |player, kind| {
                Some(mtg::SemanticLocation {
                    region: mtg::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            })
            .expect("cipher PlayerView");
        let bytes = mtg::encode_player_view(&view).expect("cipher wire encode");
        let restored =
            mtg::decode_player_view(&bytes, engine.card_pack()).expect("cipher wire decode");
        assert_eq!(restored, view);
        assert_eq!(mtg::encode_player_view(&restored).unwrap(), bytes);
    }
}
