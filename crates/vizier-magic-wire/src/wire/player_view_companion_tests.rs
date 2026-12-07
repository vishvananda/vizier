//! Companion permissions and payment use recipient handles across wire boundaries.
use super::*;
use crate::legend_wire_support::commit;
use std::collections::BTreeMap;
use vizier_magic::{CompanionSelection, PinnedMatchDecks, PinnedMatchScenario, VisibleActionKind};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn fixture() -> (
    MagicEngine,
    BTreeMap<PlayerId, Vec<vizier_content_magic::CardDefId>>,
) {
    let pack = CardPack::from_json_lines(concat!(
        include_str!("../../../../fixtures/cards/registered-companion.jsonl"),
        include_str!("../../../../fixtures/cards/companion-jegantha.jsonl")
    ))
    .unwrap();
    let land = pack.id_for_name("Generic Companion Payment Land").unwrap();
    let subject = pack.id_for_name("Jegantha, the Wellspring").unwrap();
    let decks = BTreeMap::from([(A, vec![land; 8]), (B, vec![land; 8])]);
    let engine = MagicEngine::new_shuffled_pinned_companion_scenario(
        MatchId([233; 16]),
        [33; 32],
        pack,
        PinnedMatchDecks {
            main: [(A, decks[&A].clone()), (B, decks[&B].clone())],
            sideboards: [(A, vec![subject]), (B, vec![land])],
        },
        &PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 1,
            starting_life: [20; 2],
            ante: false,
            opening_permanents: vec![],
        },
        &CompanionSelection {
            choices: vec![(A, 0)],
            minimum_deck_size: 0,
        },
        Hash256::ZERO,
    )
    .unwrap();
    (engine, decks)
}

fn issue(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: projection.viewer(),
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
    engine
        .player_view(projection, cursor, |player, kind: ZoneKind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}

fn round_trip(engine: &MagicEngine) {
    let record = engine.serialization_record();
    for viewer in [A, B] {
        let value = view_for(engine, viewer);
        let bytes = encode_player_view(&value).unwrap();
        let decoded = decode_player_view(&bytes, engine.card_pack()).unwrap();
        assert_eq!(decoded, value);
        assert_eq!(encode_player_view(&decoded).unwrap(), bytes);
        let graph = decoded.recipient().graph();
        let mut hypothesis = vizier_magic::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        for player in [A, B] {
            let cards = |kind| {
                record
                    .state
                    .objects()
                    .iter()
                    .filter_map(|(id, object)| {
                        let region = record
                            .state
                            .root_instance()
                            .regions
                            .get(object.location.region)?;
                        (engine.object_owner(id) == Some(player) && region.kind == kind)
                            .then(|| object.representation.card_like()?.card_definition())
                            .flatten()
                    })
                    .collect::<Vec<_>>()
            };
            let mut library = cards(ZoneKind::Library);
            library.reverse();
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, cards(ZoneKind::Hand));
            hypothesis.outside_game.insert(
                player,
                record.state.root_instance().players[&player]
                    .outside_game
                    .iter()
                    .map(|id| engine.component_definition(*id).unwrap())
                    .collect(),
            );
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([234; 16]),
            [34; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        );
        if graph.pending && graph.pending_payment.is_none() {
            assert_eq!(viewer, B);
            assert!(
                matches!(
                    root,
                    Err(vizier_magic::SimulationError::IncompleteKnowledge)
                ),
                "opponent payment details stay private"
            );
            continue;
        }
        let root = root.unwrap();
        let rebuilt = root.semantic_reference_graph(viewer).unwrap();
        assert_eq!(rebuilt.effects, graph.effects);
        assert_eq!(rebuilt.recipient_outside_game, graph.recipient_outside_game);
        assert_eq!(
            root.pending_payment().is_some(),
            graph.pending_payment.is_some()
        );
    }
    let bytes = crate::encode_checkpoint_bytes(engine);
    assert_eq!(
        crate::decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
            .unwrap()
            .serialization_record(),
        record
    );
}

pub(super) fn companion_views_preserve_the_declaration_payment_and_once_only_action() {
    let (mut engine, _decks) = fixture();
    round_trip(&engine);
    let mut command = 2;
    commit(&mut engine, A, &mut command, MagicCommand::KeepOpeningHand);
    commit(&mut engine, B, &mut command, MagicCommand::KeepOpeningHand);
    for _ in 0..8 {
        if engine.project(A).turn.phase == vizier_magic::state::PhaseKind::PrecombatMain {
            break;
        }
        let holder = engine.project(A).priority.holder.unwrap();
        commit(
            &mut engine,
            holder,
            &mut command,
            MagicCommand::PassPriority,
        );
    }
    let hand = engine
        .state()
        .objects()
        .iter()
        .find_map(|(id, object)| {
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)?;
            (engine.object_owner(id) == Some(A) && region.kind == ZoneKind::Hand).then_some(id)
        })
        .unwrap();
    commit(
        &mut engine,
        A,
        &mut command,
        MagicCommand::PlayLand { object: hand },
    );
    round_trip(&engine);
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let view = issue(&engine, &mut projection);
    let offer = view
        .view()
        .actions
        .iter()
        .find(|offer| offer.kind == VisibleActionKind::TakeSpecialAction)
        .unwrap();
    let action = vizier_magic::SimulationAction {
        player: A,
        kind: SimulationActionKind::ActivateSpecialMana(offer.effect_handle.unwrap()),
    };
    let (issued_meta, issued_command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(90))
        .unwrap();
    assert!(matches!(
        engine.submit(issued_meta, issued_command),
        MagicOutcome::SuspendedPayment(_)
    ));
    round_trip(&engine);
    let pending = issue(&engine, &mut projection);
    let pending =
        decode_player_view(&encode_player_view(&pending).unwrap(), engine.card_pack()).unwrap();
    let report = vizier_magic::plan_recipient_payment(
        engine.card_pack(),
        &pending.recipient().search_request(
            &vizier_magic::RecipientPaymentFactsSource,
            &[],
            1,
            [35; 32],
        ),
        vizier_magic::PaymentPlanningLimits {
            outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        report.plan.is_some(),
        "recipient companion payment report: {report:?}"
    );
    let plan = report.plan.unwrap();
    let [pay] = plan.decision.steps.as_slice() else {
        panic!("one whole payment");
    };
    let (issued_meta, issued_command) = engine
        .player_view_dispatch(&mut projection, pay, ActorId(1), ClientCommandId(91))
        .unwrap();
    assert!(matches!(
        engine.submit(issued_meta, issued_command),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .player_view_dispatch(&mut projection, pay, ActorId(1), ClientCommandId(91))
            .is_err()
    );
    assert!(
        engine
            .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(92))
            .is_err()
    );
    round_trip(&engine);
    assert!(
        !engine
            .project(A)
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::TakeSpecialAction)
    );
}
