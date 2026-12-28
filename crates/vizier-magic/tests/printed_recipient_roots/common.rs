use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PriorityState, ZoneKind};
use vizier_magic_wire::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis, ViewerProjection,
};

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

/// Dispatch the acting player's encoded choice and check the other seat.
pub(crate) fn issued(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: &MagicCommand,
) -> MagicOutcome {
    let other = if player == A { B } else { A };
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = game
        .player_view_action_for_command(&mut projection, player, command)
        .expect("issued action");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("action wire");
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch(
            &mut ViewerProjection::for_player_view(other, 7),
            &decoded,
            ActorId(100 + u64::from(other.0)),
            ClientCommandId(*id)
        )
        .is_err(),
        "wrong recipient"
    );
    let actor = ActorId(100 + u64::from(player.0));
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &decoded, actor, ClientCommandId(*id))
        .expect("issued dispatch");
    assert_eq!(&bound, command);
    let outcome = game.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        let repeated =
            game.player_view_dispatch(&mut projection, &decoded, actor, ClientCommandId(*id));
        if let Ok((fresh, repeated)) = repeated {
            // Visible references and empty combat declarations may
            // still translate. The command must fail on replay.
            assert!(matches!(
                command,
                MagicCommand::ActivateAbility { .. }
                    | MagicCommand::DeclareAttackers { .. }
                    | MagicCommand::DeclareBlockers { .. }
            ));
            assert_eq!(&repeated, command);
            let mut replay = game.clone();
            let before = replay.state().canonical_hash();
            let mut stale = meta;
            stale.command_id = ClientCommandId(*id + 1);
            assert!(matches!(
                replay.submit(stale, command.clone()),
                MagicOutcome::Rejected(vizier_magic_wire::CommandRejection::StaleRevision)
            ));
            assert_eq!(replay.state().canonical_hash(), before);
            assert!(matches!(
                replay.submit(fresh, repeated),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(replay.state().canonical_hash(), before);
        }
    }
    outcome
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

pub(crate) fn wire_pack(source: &str) -> CardPack {
    use vizier_content_magic_compiler::OracleGrammarCompiler;
    let compiler = OracleGrammarCompiler::shared().expect("fixture Oracle Grammar");
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("fixture ruleset");
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            compiler
                .compile_json_line(line, &ruleset)
                .expect("fixture Oracle source")
        })
        .collect::<Vec<_>>();
    let evidence = vizier_content_magic_compiler::draft_evidence(&cards).expect("fixture evidence");
    let artifact = compiler
        .compile_cardpack_artifact(source, &evidence)
        .expect("fixture cardpack");
    CardPack::from_artifact(&artifact).expect("admitted fixture cardpack")
}

pub(crate) fn finish_payment(engine: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = engine
                .pending_command_id()
                .expect("pending payment command")
                .0;
            let outcome = submit(
                engine,
                id,
                payment.player,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: vizier_magic_wire::ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "payment: {outcome:?}"
            );
        }
        other => panic!("expected committed action or payment: {other:?}"),
    }
}
