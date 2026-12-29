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
    check_view_and_root(engine, viewer, suffix, stage, None);
}

#[derive(Clone, Copy)]
pub(crate) enum PublicWait {
    Devour,
    Cascade,
}

pub(crate) fn view_roundtrip_public_wait(
    engine: &MagicEngine,
    viewer: PlayerId,
    suffix: &str,
    stage: &str,
    wait: PublicWait,
) {
    check_view_and_root(engine, viewer, suffix, stage, Some(wait));
}

fn check_view_and_root(
    engine: &MagicEngine,
    viewer: PlayerId,
    suffix: &str,
    stage: &str,
    public_wait: Option<PublicWait>,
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
        .unwrap_or_else(|err| panic!("view for {viewer:?} on {suffix:?} at {stage}: {err:?}"));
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
    if let Some(wait) = public_wait {
        let control = graph.decision_control.expect("public wait control");
        assert!(graph.pending);
        assert_eq!(control.subject, A);
        assert_eq!(control.authority, A);
        match wait {
            PublicWait::Devour => {
                let choice = graph.pending_object_group.as_ref().expect("public devour");
                assert_eq!(choice.decision_player, A);
                assert!(matches!(
                    choice.subject,
                    vizier_magic_wire::SemanticPendingSubject::ResolutionSpell(_)
                        | vizier_magic_wire::SemanticPendingSubject::ResolutionAbility(_)
                ));
                assert_eq!(
                    choice.kind,
                    vizier_magic_wire::ObjectGroupChoiceKind::SacrificePermanents
                );
                assert_eq!(choice.minimum, 0);
                assert!(!choice.ordered);
                assert!(choice.inspected.is_empty());
                assert!(choice.prior_placements.is_empty());
                assert!(choice.resource_payment.is_none());
                assert!(
                    choice
                        .candidates
                        .iter()
                        .all(|handle| graph.battlefield.iter().any(|row| {
                            row.handle == *handle && row.characteristics.controller == Some(A)
                        }))
                );
            }
            PublicWait::Cascade => {
                let choice = graph
                    .pending_object_choice
                    .as_ref()
                    .expect("public cascade");
                assert_eq!(choice.decision_player, A);
                assert_eq!(
                    choice.origin,
                    vizier_magic_wire::SemanticObjectChoiceOrigin::Direct
                );
                let vizier_magic_wire::SemanticPendingSubject::ResolutionAbility(resolver) =
                    choice.subject
                else {
                    panic!("cascade resolving ability");
                };
                assert_eq!(
                    graph.resolving,
                    Some(vizier_magic_wire::SemanticResolvingReference::Object(
                        vizier_magic_wire::SemanticObjectReference::Present(resolver),
                    )),
                );
                assert_eq!(choice.candidates.len(), 1);
                assert!(choice.chosen.is_empty());
                assert!(choice.inspected.is_empty());
                assert!(choice.ordered_inspection.is_empty());
                let hit = choice.candidates[0];
                assert!(graph.zones.iter().any(|zone| {
                    graph.locations.regions.iter().any(|region| {
                        region.handle == zone.location.region
                            && region.configuration.kind == ZoneKind::Exile
                    }) && zone.cards.iter().any(|card| {
                        card.handle == hit
                            && !card.representation.is_face_down()
                            && card.representation.card_definition().is_some()
                    })
                }));
            }
        }
        let copy = root.expect("public continuation independent root");
        let command = match wait {
            PublicWait::Devour => {
                let choice = copy
                    .pending_object_group_decision()
                    .expect("restored devour");
                assert_eq!(choice.player, A);
                assert_eq!(choice.minimum, 0);
                let public = graph.pending_object_group.as_ref().unwrap();
                assert_eq!(choice.maximum, public.maximum);
                assert_eq!(choice.candidates.len(), public.candidates.len());
                MagicCommand::ChooseObjectGroup {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    objects: Vec::new(),
                }
            }
            PublicWait::Cascade => {
                let choice = copy
                    .pending_object_choice_decision()
                    .expect("restored cascade");
                assert_eq!(choice.player, A);
                assert_eq!(choice.candidates.len(), 1);
                choice
                    .choose(choice.candidates[0])
                    .expect("restored cascade choice")
            }
        };
        let action = copy.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(viewer, 7),
            viewer,
            &command,
        );
        if viewer == control.authority {
            assert!(action.is_ok(), "authority must bind its continuation");
        } else {
            assert!(
                action.is_err(),
                "observer must not bind another player's continuation"
            );
        }
    } else if graph.pending
        && graph
            .decision_control
            .is_some_and(|control| control.authority != viewer)
    {
        assert!(
            graph.is_private_wait_for(viewer),
            "expected a concealed continuation"
        );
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

#[path = "issued_payment.rs"]
mod issued_payment;
pub(crate) use issued_payment::issued_payment;
