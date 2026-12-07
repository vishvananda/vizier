//! Paired public views, independent roots and issued payment/target continuations.
use crate::game::hand_discard_player_view_tests::{pass, view_roundtrip_and_root, wire_pack};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    AnalysisHandle, MagicEngine, MagicOutcome, PlayerView, PuzzleCard, PuzzleSetup,
    SemanticLocation, SemanticRegionHandle, SimulationAction, SimulationActionKind,
    SimulationTarget, ViewerProjection, VisibleActionKind, VisiblePermanentDefinition,
};

const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009911","name":"Generic Hero Entry","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"When this creature enters, you may pay {1}. When you do, create a Young Hero Role token attached to target creature you control."}
{"oracle_id":"00000000-0000-4000-8000-000000009912","name":"Generic Hero Host","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"1","toughness":"3","oracle_text":"Haste","keywords":["Haste"]}
{"oracle_id":"00000000-0000-4000-8000-000000009913","name":"Generic Hero Land","layout":"normal","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#;
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

fn views(engine: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "young-hero-role", stage);
    }
}

fn issue(engine: &MagicEngine, projection: &mut ViewerProjection) -> PlayerView {
    use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: A,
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

pub(super) fn young_hero_views_bind_reflexive_payment_and_target_then_rebuild_role() {
    let pack = wire_pack(SOURCE);
    let entrant = pack.id_for_name("Generic Hero Entry").unwrap();
    let host = pack.id_for_name("Generic Hero Host").unwrap();
    let land = pack.id_for_name("Generic Hero Land").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([199; 16]),
        [199; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: [
                (entrant, ZoneKind::Hand),
                (host, ZoneKind::Battlefield),
                (land, ZoneKind::Battlefield),
            ]
            .into_iter()
            .map(|(definition, zone)| PuzzleCard {
                definition,
                owner: A,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect(),
        },
    )
    .unwrap();
    views(&engine, "initial");
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let view = issue(&engine, &mut projection);
    let source = view
        .view()
        .actions
        .iter()
        .find(|action| action.kind == VisibleActionKind::CastSpell)
        .unwrap()
        .source
        .unwrap();
    let action = SimulationAction {
        player: A,
        kind: SimulationActionKind::Cast(AnalysisHandle(source)),
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let mut id = 2;
    for step in 0..6 {
        let outcome = pass(&mut engine, &mut id);
        if engine.pending_payment().is_some() {
            break;
        }
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "step {step}: {outcome:?}"
        );
        views(&engine, "entry and trigger boundaries");
    }
    assert!(
        engine.pending_payment().is_some(),
        "explicit optional payment boundary"
    );
    views(&engine, "optional mana payment");
    let pending = issue(&engine, &mut projection);
    let pending = vizier_magic_wire::decode_player_view(
        &vizier_magic_wire::encode_player_view(&pending).unwrap(),
        &pack,
    )
    .unwrap();
    let decks = std::collections::BTreeMap::from([(A, vec![entrant, host, land]), (B, Vec::new())]);
    let report = vizier_magic_wire::plan_recipient_payment(
        &pack,
        &pending
            .recipient()
            .search_request(&decks, &[], 1, [200; 32]),
        vizier_magic_wire::PaymentPlanningLimits {
            outcome_scope: vizier_magic_wire::PaymentOutcomeScope::CostBoundary,
            ..vizier_magic_wire::PaymentPlanningLimits::default()
        },
    )
    .unwrap();
    let plan = report
        .plan
        .expect("issued optional mana payment is payable");
    let [pay] = plan.decision.steps.as_slice() else {
        panic!("one payment step");
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, pay, ActorId(1), ClientCommandId(90))
        .unwrap();
    let outcome = engine.submit(meta, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.pending_target_decision().is_some());
    views(&engine, "reflexive target decision after payment");
    let view = issue(&engine, &mut projection);
    let host_handle = view
        .view()
        .battlefield
        .iter()
        .find(|permanent| permanent.definition == VisiblePermanentDefinition::Card(host))
        .unwrap()
        .handle;
    let target = SimulationAction {
        player: A,
        kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(AnalysisHandle(
            host_handle,
        ))),
    };
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &target, ActorId(1), ClientCommandId(91))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine
            .player_view_dispatch(&mut projection, &target, ActorId(1), ClientCommandId(91))
            .is_err()
    );
    views(&engine, "separate reflexive trigger on stack");
    pass(&mut engine, &mut id);
    pass(&mut engine, &mut id);
    views(&engine, "attached Young Hero Role");
    assert_attack_views(&mut engine, &mut id, host);
}

fn assert_attack_views(
    engine: &mut MagicEngine,
    id: &mut u64,
    host: vizier_content_magic::CardDefId,
) {
    for _ in 0..4 {
        pass(engine, id);
    }
    let object = engine
        .state()
        .active_objects()
        .find(|(_, state)| {
            state
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(host)
        })
        .unwrap()
        .0;
    let command = vizier_magic_wire::MagicCommand::DeclareAttackers {
        attackers: vec![object],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let mut projection = ViewerProjection::for_player_view(A, 8);
    issue(engine, &mut projection);
    let action = engine
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(100))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    views(engine, "granted attack trigger and toughness condition");
    pass(engine, id);
    pass(engine, id);
    views(engine, "resolved Young Hero counter");
}
