use super::*;
use crate::game::test_support::{Driver, move_to_zone};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{ObjectRole, StepKind};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection,
    PuzzleCard, PuzzleSetup, SemanticLocation, SemanticRegionHandle, SemanticRootHypothesis,
    ViewerProjection,
};
use vizier_core::{Hash256, MatchId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FORECAST_CARDS: &str = include_str!("../../../../fixtures/cards/forecast-exemplars.jsonl");
const ISLAND: &str = r#"{"oracle_id":"b2c6aa39-2d2a-459c-a555-fb48ba993373","name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","produced_mana":["U"]}"#;

fn board() -> (MagicEngine, Driver, ObjectId) {
    let skyscribing = FORECAST_CARDS
        .lines()
        .find(|row| row.contains("c3416e6c-ec46-410c-ab80-6e8fdb89f42d"))
        .unwrap();
    let pack = CardPack::from_json_lines(&format!("{skyscribing}\n{ISLAND}")).unwrap();
    let subject = pack.id_for_name("Skyscribing").unwrap();
    let land = pack.id_for_name("Island").unwrap();
    let mut cards = vec![(subject, A, ZoneKind::Hand)];
    cards.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        cards.extend(std::iter::repeat_n((land, player, ZoneKind::Library), 4));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([57; 16]),
        [57; 32],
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
    let mut driver = Driver::new();
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(A));
    assert_eq!(engine.active_flow().turn.step, Some(StepKind::Upkeep));
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(A)))[0];
    (engine, driver, source)
}

fn view(engine: &MagicEngine, projection: &mut ViewerProjection) -> crate::PlayerView {
    let viewer = projection.viewer();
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
    engine
        .player_view(projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}

fn assert_views(engine: &MagicEngine) {
    for viewer in [A, B] {
        let _issued = view(engine, &mut ViewerProjection::for_player_view(viewer, 7));
        let exported = engine.semantic_reference_graph(viewer).unwrap();
        let graph = &exported;
        let mut hypothesis = SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..SemanticRootHypothesis::default()
        };
        for player in [A, B] {
            let cards = |zone| {
                engine
                    .objects_in(engine.location(zone, Some(player)))
                    .iter()
                    .map(|id| engine.card_definition(*id).unwrap())
                    .collect::<Vec<_>>()
            };
            let mut library = cards(ZoneKind::Library);
            library.reverse();
            hypothesis.libraries.insert(player, library);
            hypothesis.hands.insert(player, cards(ZoneKind::Hand));
        }
        for snapshot in &graph.snapshots {
            if matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            ) {
                hypothesis.retired_successors.insert(
                    snapshot.handle,
                    snapshot.representation.card_definition().unwrap(),
                );
            }
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([58; 16]),
            [58; 32],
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
                Err(crate::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let mut root =
                root.unwrap_or_else(|error| panic!("forecast root {viewer:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(viewer).unwrap(), *graph);
            if !root.stack_objects().is_empty() {
                let mut driver = Driver::new();
                resolve_group_draw(&mut root, &mut driver);
            }
        }
    }
}

fn resolve_group_draw(engine: &mut MagicEngine, driver: &mut Driver) {
    let hand_sizes = [A, B].map(|player| {
        engine
            .objects_in(engine.location(ZoneKind::Hand, Some(player)))
            .len()
    });
    driver.resolve(engine);
    for (player, before) in [A, B].into_iter().zip(hand_sizes) {
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(player)))
                .len(),
            before + 1
        );
    }
}

fn assert_adjacent_upkeep_ends_reveal(engine: &MagicEngine, source: ObjectId) {
    let mut next = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    let before = next.active_flow().turn.clone();
    let mut after = before.clone();
    after.step_ordinal += 1;
    let event = MagicEventKind::TurnChanged {
        game: next.state.active_game_id(),
        flow: next.active_flow_id(),
        before,
        after,
    };
    let mut driver = Driver::new();
    driver.next_command = 10_000;
    let meta = driver.meta(&next, A);
    assert!(matches!(
        next.commit(
            meta,
            RulesSource::Rule(crate::state::RuleTag(702_057)),
            vec![event]
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(
        !next
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert!(
        next.player(A)
            .unwrap()
            .designations
            .iter()
            .any(|record| record.kind == crate::game::activation::ACTIVATION_MARKER)
    );
    assert_views(&next);
}

pub(crate) fn reveal_survives_resolution_and_checkpoint_then_expires_with_upkeep() {
    let (mut engine, mut driver, source) = board();
    assert_views(&engine);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    let mut projection = ViewerProjection::for_player_view(A, 7);
    view(&engine, &mut projection);
    engine
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let outcome = driver.submit(&mut engine, A, command.clone(), "repeat forecast".into());
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("forecast payment: {outcome:?}");
    };
    assert_views(&engine);
    let payment_command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            sources: payment.sources.clone(),
            ..PaymentSelection::default()
        }),
    };
    view(&engine, &mut projection);
    engine
        .player_view_action_for_command(&mut projection, A, &payment_command)
        .unwrap();
    driver.commit(&mut engine, A, payment_command);
    assert!(
        engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert_views(&engine);
    driver.checkpoint(&engine);
    resolve_group_draw(&mut engine, &mut driver);
    assert_adjacent_upkeep_ends_reveal(&engine, source);
    assert_views(&engine);
    assert!(
        engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert!(matches!(
        driver.submit(&mut engine, A, command.clone(), "repeat forecast".into()),
        MagicOutcome::Rejected(_)
    ));
    driver.next_command += 1;
    driver.enter_main(&mut engine);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert_views(&engine);
    assert!(matches!(
        driver.submit(&mut engine, A, command, "forecast after upkeep".into()),
        MagicOutcome::Rejected(_)
    ));
    assert!(
        engine
            .player(A)
            .unwrap()
            .designations
            .iter()
            .any(|record| record.kind == crate::game::activation::ACTIVATION_MARKER)
    );
    let owner = engine.semantic_reference_graph(A).unwrap();
    let opponent = engine.semantic_reference_graph(B).unwrap();
    assert!(
        owner
            .players
            .iter()
            .find(|player| player.id == A)
            .unwrap()
            .designations
            .iter()
            .any(|record| record.kind == crate::game::activation::ACTIVATION_MARKER)
    );
    assert!(
        opponent
            .players
            .iter()
            .find(|player| player.id == A)
            .unwrap()
            .designations
            .is_empty()
    );
    assert!(
        engine
            .rules_query()
            .active_game()
            .knowledge
            .viewers
            .values()
            .all(|knowledge| knowledge
                .object_grants
                .iter()
                .all(|grant| !matches!(grant.duration, Duration::ForecastReveal { .. })))
    );
}

pub(crate) fn leaving_hand_forgets_the_revealed_incarnation() {
    let (mut engine, mut driver, source) = board();
    let definition = engine.card_definition(source).unwrap();
    let outcome = engine.submit(
        driver.meta(&engine, A),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("forecast payment: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: payment.sources,
                ..PaymentSelection::default()
            }),
        },
    );
    driver.resolve(&mut engine);
    assert!(
        engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let graveyard = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(A)))[0];
    move_to_zone(
        &mut engine,
        graveyard,
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    let successor = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(A)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    assert_ne!(source, successor);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(B, successor)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert_views(&engine);
}

/// Only the once-each-turn marker is withheld for a concealed source; any
/// other designation that names the hidden card still refuses the opponent.
pub(crate) fn other_designations_on_a_concealed_source_still_refuse() {
    let (mut engine, mut driver, source) = board();
    let outcome = engine.submit(
        driver.meta(&engine, A),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("forecast payment: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources: payment.sources,
                ..PaymentSelection::default()
            }),
        },
    );
    driver.resolve(&mut engine);
    driver.enter_main(&mut engine);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(B, source)
            .contains(KnowledgeMask::DEFINITION)
    );
    assert!(engine.semantic_reference_graph(B).is_ok());
    let game = engine.state.active_game_id();
    let chosen = crate::state::DesignationState {
        id: crate::state::DesignationOccurrenceId(u64::MAX),
        kind: crate::state::CHOSEN_INTEGER_DESIGNATION,
        slot: 0,
        value: crate::state::TypedValue::Integer(vizier_core::CheckedI64::new(3)),
        source: RulesSource::Object(ObjectReference::Live(source)),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
    };
    assert_ne!(chosen.kind, crate::game::activation::ACTIVATION_MARKER);
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .players
        .get_mut(&A)
        .unwrap()
        .designations
        .push(chosen);
    assert!(engine.semantic_reference_graph(A).is_ok());
    assert_eq!(
        engine.semantic_reference_graph(B),
        Err(crate::SimulationError::IncompleteKnowledge)
    );
}
