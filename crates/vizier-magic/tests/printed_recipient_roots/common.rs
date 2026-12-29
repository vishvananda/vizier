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

#[path = "issued_action.rs"]
mod issued_action;
pub(crate) use issued_action::issued;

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

/// Plan one payment from the recipient's serialized view. The host only
/// binds the action after the planner has returned a complete payment.
pub(crate) fn issued_payment(
    engine: &mut MagicEngine,
    pending: &vizier_magic_wire::PendingManaPaymentDecision,
    id: ClientCommandId,
) -> MagicOutcome {
    use vizier_magic_wire::{
        ManaPaymentChoice, PaymentOutcomeScope, PaymentPlanningLimits, RecipientPaymentFactsSource,
    };
    let viewer = pending.player;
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
    let authority = restored
        .view()
        .payment
        .as_ref()
        .expect("payment offer")
        .authority;
    assert_eq!(authority, viewer);
    let facts = RecipientPaymentFactsSource;
    let recipient = restored.recipient();
    let request = recipient.search_request(&facts, &[], 1, [0; 32]);
    let report = vizier_magic_wire::plan_recipient_payment_with_picks(
        engine.card_pack(),
        &request,
        restored.view(),
        &[],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("recipient payment plan");
    let plan = report.plan.expect("payable cast");
    let [step] = plan.decision.steps.as_slice() else {
        panic!("expected a single complete payment")
    };
    let wire = vizier_magic_wire::encode_recipient_action(step);
    let action = vizier_magic_wire::decode_recipient_action(&wire).unwrap();
    assert_eq!(&action, step);
    let fence = engine.player_view_fence();
    let other = if viewer == A { B } else { A };
    let actor = ActorId(100 + u64::from(viewer.0));
    let before = engine.state().clone();
    assert!(
        engine
            .player_view_dispatch_at(
                &fence,
                &mut ViewerProjection::for_player_view(other, 7),
                &action,
                ActorId(100 + u64::from(other.0)),
                id
            )
            .is_err()
    );
    assert_eq!(engine.state(), &before);
    let (meta, bound) = engine
        .player_view_dispatch_at(&fence, &mut projection, &action, actor, id)
        .unwrap();
    assert!(
        matches!(&bound, MagicCommand::ChoosePayment { decision_id, decision_revision, choice: ManaPaymentChoice::Pay(_) }
        if *decision_id == pending.id && *decision_revision == pending.expected_revision)
    );
    let outcome = engine.submit(meta, bound);
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "payment: {outcome:?}"
    );
    let after = engine.state().clone();
    assert!(
        engine
            .player_view_dispatch_at(&fence, &mut projection, &action, actor, id)
            .is_err()
    );
    assert_eq!(engine.state(), &after);
    outcome
}
