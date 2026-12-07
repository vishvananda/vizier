use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    MagicEngine, SemanticIncarnation, SemanticLocation, SemanticObjectReference,
    SemanticReferenceGraph, SemanticRegionHandle, SemanticRootHypothesis, SimulationError,
    ViewerProjection,
};

#[test]
fn simultaneous_sacrifice_checks_historical_eligibility_and_incarnation() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Perilous Predicament",
        "Memnite",
        "Iron Myr",
        "Sol Ring",
        "Grizzly Bears",
        "One with the Stars",
    ])
    .unwrap();
    let departed = include_str!(
        "../../../compliance/cases/foundation/simultaneous-sacrifice/perilous-predicament-owner-departs.mtg"
    )
    .replace("B choose for $subject", "C choose for $subject");
    let (engine, graph, hypothesis) = pending_root(&compiler, &departed, PlayerId(2));
    verify_departed_choice(&engine, graph, &hypothesis);

    let empty = include_str!(
        "../../../compliance/cases/foundation/simultaneous-sacrifice/perilous-predicament-empty-role.mtg"
    )
    .replace("C choose for $subject", "A choose for $subject");
    let (engine, graph, hypothesis) = pending_root(&compiler, &empty, PlayerId(3));
    verify_empty_role(&engine, graph, &hypothesis);
}

fn pending_root(
    compiler: &crate::CasePackCompiler,
    source: &str,
    viewer: PlayerId,
) -> (MagicEngine, SemanticReferenceGraph, SemanticRootHypothesis) {
    let parsed = crate::parse_input(source, "sacrifice recipient").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Illegal);
    let engine = executed.fixture.engine;
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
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
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let view = vizier_magic_wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    let hypothesis =
        crate::recipient_root_case_audit::known_hypothesis(&engine, &view, &projection).unwrap();
    let graph = view.recipient().graph().clone();
    rebuild(&engine, &graph, &hypothesis)
        .unwrap_or_else(|error| panic!("independent sacrifice root for {viewer:?}: {error:?}"));
    (engine, graph, hypothesis)
}

fn verify_departed_choice(
    engine: &MagicEngine,
    graph: SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) {
    let slot = &graph
        .pending_object_group
        .as_ref()
        .unwrap()
        .completed_sacrifice_slots[0];
    let Some(SemanticObjectReference::Snapshot(retained)) = slot.selected else {
        panic!("selected creature was preserved as last-known information");
    };

    let mut forged_chooser = graph.clone();
    forged_chooser
        .pending_object_group
        .as_mut()
        .unwrap()
        .completed_sacrifice_slots[0]
        .player = PlayerId(2);
    assert!(rebuild(engine, &forged_chooser, hypothesis).is_err());

    let mut forged_owner = graph;
    forged_owner
        .snapshots
        .iter_mut()
        .find(|snapshot| snapshot.handle == retained)
        .unwrap()
        .owner = PlayerId(3);
    assert!(rebuild(engine, &forged_owner, hypothesis).is_err());
}

fn verify_empty_role(
    engine: &MagicEngine,
    graph: SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) {
    let slot = &graph
        .pending_object_group
        .as_ref()
        .unwrap()
        .completed_sacrifice_slots[0];
    assert!(slot.selected.is_none());
    let [witness] = slot.newly_eligible.as_slice() else {
        panic!("exactly one previously ineligible artifact creature");
    };
    let mut forged = graph.clone();
    let historical = forged
        .snapshots
        .iter_mut()
        .find(|snapshot| snapshot.handle == *witness)
        .unwrap();
    let SemanticIncarnation::Present(current) = historical.incarnation else {
        panic!("eligibility witness must name a current exact incarnation");
    };
    historical.characteristics = forged
        .battlefield
        .iter()
        .find(|row| row.handle == current)
        .unwrap()
        .characteristics
        .clone();
    assert!(rebuild(engine, &forged, hypothesis).is_err());

    let mut forged = graph.clone();
    let retired = forged
        .snapshots
        .iter()
        .find(|snapshot| matches!(snapshot.incarnation, SemanticIncarnation::Departed(_)))
        .unwrap();
    forged
        .pending_object_group
        .as_mut()
        .unwrap()
        .completed_sacrifice_slots[0]
        .newly_eligible[0] = retired.handle;
    assert!(rebuild(engine, &forged, hypothesis).is_err());

    let mut forged = graph;
    forged
        .pending_object_group
        .as_mut()
        .unwrap()
        .completed_sacrifice_slots[0]
        .newly_eligible
        .clear();
    assert!(rebuild(engine, &forged, hypothesis).is_err());
}

fn rebuild(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<MagicEngine, SimulationError> {
    MagicEngine::from_semantic_graph(
        MatchId([51; 16]),
        [51; 32],
        engine.card_pack().clone(),
        graph,
        hypothesis,
    )
}
