//! Public wire admission and independent roots for the revealed discard decision.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis, Target,
    ViewerProjection,
};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009971","name":"Generic Public Hand Discard","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Target opponent reveals their hand. You choose a nonland card from it. That player discards that card."}
{"oracle_id":"00000000-0000-4000-8000-000000009972","name":"Generic Nonland","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"1","oracle_text":""}
{"oracle_id":"00000000-0000-4000-8000-000000009973","name":"Generic Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#;
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

pub(crate) fn submit(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: MagicCommand,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(*id),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let result = engine.submit(meta, command);
    if matches!(result, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    result
}
pub(crate) fn pass(engine: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let PriorityState::Window { holder, .. } = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
    else {
        panic!("priority")
    };
    submit(engine, id, holder, MagicCommand::PassPriority)
}

pub(crate) fn region(engine: &MagicEngine, player: PlayerId, kind: ZoneKind) -> Vec<ObjectId> {
    let context = engine.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(kind, Some(player)).unwrap())
        .unwrap()
        .to_vec()
}

pub(crate) fn view_roundtrip_and_root(
    engine: &MagicEngine,
    viewer: PlayerId,
    suffix: &str,
    stage: &str,
) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let restored = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(restored, view);
    let graph = restored.recipient().graph();
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(viewer).unwrap(),
        // The offline audit supplies exact hidden/indirect successors without
        // promoting those hypotheses to recipient-visible identity links.
        ..engine
            .recipient_audit_successors(&projection, &restored)
            .unwrap()
    };
    let context = engine.state().active_flow_context().unwrap();
    for player in [A, B] {
        let definitions = |kind| {
            region(engine, player, kind)
                .into_iter()
                .map(|object| {
                    context
                        .objects()
                        .find(|(id, _)| *id == object)
                        .unwrap()
                        .1
                        .representation
                        .card_like()
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut library = definitions(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, definitions(ZoneKind::Hand));
    }
    let root = MagicEngine::from_semantic_graph(
        MatchId([122; 16]),
        [122; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    );
    if graph.pending
        && graph
            .decision_control
            .is_some_and(|control| control.authority != viewer)
    {
        assert!(matches!(
            root,
            Err(vizier_magic_wire::SimulationError::IncompleteKnowledge)
        ));
    } else {
        assert!(
            root.is_ok(),
            "independent root from decoded view: {:?}, viewer {viewer:?}, suffix {suffix:?}, stage {stage}",
            root.err()
        );
    }
}

#[path = "attached_upkeep_player_view_tests.rs"]
mod attached_upkeep;

pub(crate) fn revealed_discard_views_roundtrip_and_bind_the_issued_choice() {
    attached_upkeep::exercise();
    entry_discard::entry_discard_views_roundtrip_root_and_bind_choice();
    for suffix in ["", "\\nSurveil 1.", "\\nAmass Orcs 2."] {
        exercise(suffix);
    }
}

/// Compiles card lines into the wire crate's pack, which a lone package
/// test builds without the compiler feature.
pub(crate) fn wire_pack(source: &str) -> CardPack {
    let source = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let artifact = crate::game::test_support::oracle_fixture_artifact(&source);
    CardPack::from_artifact(&artifact)
        .unwrap_or_else(|error| panic!("card pack: {error:?}\n{source}"))
}

fn exercise(suffix: &str) {
    let source = CARDS.replace(
        "Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.",
        &format!("Target opponent reveals their hand. You choose a nonland card from it. That player discards that card.{suffix}"),
    );
    let pack = wire_pack(&source);
    let spell = pack.id_for_name("Generic Public Hand Discard").unwrap();
    let nonland = pack.id_for_name("Generic Nonland").unwrap();
    let land = pack.id_for_name("Generic Land").unwrap();
    let mut cards = vec![
        (spell, A, ZoneKind::Hand),
        (nonland, A, ZoneKind::Hand),
        (nonland, B, ZoneKind::Hand),
        (land, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        cards.extend(std::iter::repeat_n((nonland, player, ZoneKind::Library), 4));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([121; 16]),
        [121; 32],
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
    let mut id = 1;
    while engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || engine
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut engine, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, suffix, "initial");
    }
    let object = engine
        .state()
        .active_objects()
        .find(|(_, state)| {
            state
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(spell)
        })
        .unwrap()
        .0;
    let MagicOutcome::Suspended(target) =
        submit(&mut engine, &mut id, A, MagicCommand::CastSpell { object })
    else {
        panic!("target")
    };
    assert!(matches!(
        submit(
            &mut engine,
            &mut id,
            A,
            target.choose_single(Target::Player(B)).unwrap()
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut engine, &mut id),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedObjectGroup(choice) = pass(&mut engine, &mut id) else {
        panic!("discard")
    };
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, suffix, "discard");
    }
    assert_eq!(choice.candidates.len(), 1);
    let command = choice.choose(choice.candidates.clone()).unwrap();
    engine
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .unwrap();
    let outcome = submit(&mut engine, &mut id, A, command);
    if let MagicOutcome::SuspendedObjectGroup(surveil) = outcome {
        for viewer in [A, B] {
            view_roundtrip_and_root(&engine, viewer, suffix, "suffix");
        }
        let command = surveil.choose(surveil.candidates.clone()).unwrap();
        engine
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .unwrap();
        assert!(matches!(
            submit(&mut engine, &mut id, A, command),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    assert_eq!(region(&engine, B, ZoneKind::Hand).len(), 1);
    assert_eq!(region(&engine, B, ZoneKind::Graveyard).len(), 1);
    for viewer in [A, B] {
        view_roundtrip_and_root(&engine, viewer, suffix, "resolved");
    }
}

#[path = "entry_discard_player_view_tests.rs"]
mod entry_discard;
