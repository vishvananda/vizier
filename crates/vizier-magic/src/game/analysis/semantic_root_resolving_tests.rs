//! A departed resolving spell keeps its last-known identity through a root.

use super::*;
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RuleTag, RulesSource,
    ZoneChangeRequest,
};
use crate::{PuzzleCard, PuzzleSetup, SemanticObjectReference};

const LOTUS: &str = "5089ec1a-f881-4d55-af14-5d996171203b";

fn commit_events(engine: &mut MagicEngine, id: u64, events: Vec<MagicEventKind>) {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(998)), events),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn departed_resolving_spell_rebuilds_through_its_zone_transition() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let lotus = pack.id_for_oracle(LOTUS).expect("Black Lotus");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mut engine = MagicEngine::new_puzzle(
        MatchId([150; 16]),
        [150; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: lotus,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: forest,
                    owner: PlayerId(1),
                    zone: ZoneKind::Library,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: forest,
                    owner: PlayerId(2),
                    zone: ZoneKind::Library,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .expect("puzzle");
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(101),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let spell = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let game = engine.state.active_game_id();
    let flow = engine.active_flow_id();
    commit_events(
        &mut engine,
        2,
        vec![MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before: None,
            after: Some(spell),
            observed_start: None,
            observed_draw_floor: None,
            illegal_slots: Vec::new(),
        }],
    );
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            spell,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(PlayerId(1))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("departing spell");
    commit_events(&mut engine, 3, vec![MagicEventKind::ZoneChanged(batch)]);
    assert!(matches!(
        engine.active_flow().stack.resolving,
        Some(ObjectReference::LastKnown(_))
    ));
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    assert!(matches!(
        graph.resolving,
        Some(crate::SemanticResolvingReference::Object(
            SemanticObjectReference::Snapshot(_)
        ))
    ));
    let root = MagicEngine::from_semantic_graph(
        MatchId([151; 16]),
        [151; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );

    let view = projected_view(&engine, viewer);
    let recipient = view.recipient();
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
    )
    .expect("private payment facts");
    assert!(
        facts
            .library(PlayerId(2))
            .unwrap()
            .complete_order()
            .is_none()
    );
    let (cost_root, _) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([152; 16]),
        [152; 32],
        engine.card_pack().clone(),
        recipient.graph(),
        &facts,
    )
    .expect("resolving private cost root");
    assert_eq!(
        cost_root
            .semantic_reference_graph(viewer)
            .expect("cost graph"),
        *recipient.graph()
    );
    let reference = cost_root.active_flow().stack.resolving.as_ref().unwrap();
    let ObjectReference::LastKnown(known) = reference else {
        panic!("departed resolving spell");
    };
    let query = cost_root.rules_query();
    assert!(query.is_resolving_object(query.last_known(*known).unwrap().object.id));
    assert_eq!(
        crate::game::evaluator::RuntimeQueries::current_object(&query, reference),
        crate::game::evaluator::RuntimeLookup::Unavailable,
        "a cost query cannot follow the unknown physical successor"
    );
}
