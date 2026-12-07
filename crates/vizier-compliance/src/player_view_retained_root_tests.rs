use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticReferenceGraph, SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

pub(crate) fn held_case(source: &str) -> MagicEngine {
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .expect("small compiler");
    let parsed = parse_input(source, "Raid root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    let Some(vizier_protocol::vizier::test::compliance::v1::action::Kind::Cast(cast)) =
        input.actions.last_mut().unwrap().kind.as_mut()
    else {
        panic!("canonical final cast");
    };
    cast.hold = true;
    let fixture = build_fixture(&input, pack).unwrap();
    let executed = execute_fixture(fixture, &input).unwrap();
    assert_eq!(
        executed.report.category,
        CaseCategory::Legal,
        "{:?}",
        executed.report
    );
    assert!(executed.report.replay_checked);
    executed.fixture.engine
}

pub(crate) fn truth(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> SemanticRootHypothesis {
    let flow = engine.state().active_flow_context().unwrap();
    let mut result = SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(graph.viewer).unwrap(),
        ..Default::default()
    };
    for player in engine.players() {
        let cards = |zone| {
            flow.objects_in(flow.location(zone, Some(player)).unwrap())
                .unwrap()
                .iter()
                .map(|object| {
                    engine
                        .state()
                        .active_object(*object)
                        .unwrap()
                        .representation
                        .card_like()
                        .unwrap()
                        .card_definition()
                        .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        result.libraries.insert(player, library);
        result.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                cards(ZoneKind::Hand)
            },
        );
    }
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards));
    let rows = rows.collect::<Vec<_>>();
    for snapshot in graph
        .snapshots
        .iter()
        .filter(|row| !row.representation.is_token())
    {
        if let Some(row) = rows.iter().find(|row| {
            row.owner == snapshot.owner
                && row.representation.card_definition() == snapshot.representation.card_definition()
                && !result.successors.values().any(|used| *used == row.handle)
        }) {
            result.successors.insert(snapshot.handle, row.handle);
        }
    }
    result
}

fn resolve(engine: &mut MagicEngine) {
    let mut restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    for next in 1_000..1_002 {
        let player = engine
            .project(PlayerId(1))
            .priority
            .holder
            .expect("held spell priority");
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(next),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, MagicCommand::PassPriority);
        assert_eq!(restored.submit(meta, MagicCommand::PassPriority), outcome);
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

#[test]
fn raid_locked_cost_rebuilds_from_both_recipient_graphs_without_repayment() {
    crate::spectacle_foundation_tests::cost_election_payment_and_resolution_rebuild_for_both_recipients();
    crate::dredge_root_tests::dredge_choices_round_trip_and_resume_from_both_recipient_roots();
    crate::freerunning_foundation_tests::cost_election_payment_and_resolution_rebuild_for_both_recipients();
    crate::player_view_strive_tests::announced_cost_and_effects_roundtrip_and_rebuild_for_both_recipients();
    crate::fading_foundation_tests::roots::fading_spell_and_both_upkeep_branches_rebuild_independently_for_both_recipients();

    let engine = held_case(include_str!(
        "../../../compliance/cases/foundation/05-effects/raid-cost-reduction.mtg"
    ));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let paid = graph.stack[0]
            .references
            .paid_cost
            .as_ref()
            .expect("paid Raid spell");
        let locked = paid.locked.as_ref().expect("frozen cost");
        assert_eq!(locked.reductions.len(), 1);
        assert_eq!(locked.reductions[0].amount, 1.into());
        let mut rebuilt = MagicEngine::from_semantic_graph(
            MatchId([232; 16]),
            [232; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth(&engine, &graph),
        )
        .expect("independent Raid root");
        assert_eq!(
            rebuilt.semantic_reference_graph(viewer).unwrap().stack[0]
                .references
                .paid_cost
                .as_ref(),
            Some(paid)
        );
        let mut native = engine.clone();
        resolve(&mut native);
        resolve(&mut rebuilt);
        for player in [PlayerId(1), PlayerId(2)] {
            let native = native.semantic_reference_graph(player).unwrap();
            let rebuilt = rebuilt.semantic_reference_graph(player).unwrap();
            assert_eq!(native.battlefield.len(), rebuilt.battlefield.len());
            assert!(native.stack.is_empty());
            assert!(rebuilt.stack.is_empty());
            assert_eq!(native.players, rebuilt.players);
        }
    }
}

#[test]
fn entwine_sacrifices_round_trip_and_rebuild_for_both_recipients() {
    crate::player_view_escalate_tests::paid_nonmana_costs_rebuild_for_both_recipients();
    crate::player_view_emerge_tests::paid_sacrifice_and_entry_rebuild_for_both_recipients();
    crate::player_view_squad_tests::mana_foundation_and_exemplar_agree_through_both_views();
    crate::player_view_squad_tests::exile_foundation_and_exemplar_agree_through_both_views();
    let engine = held_case(include_str!(
        "../../../compliance/cases/foundation/02-casting/entwine-sacrifice-paid.mtg"
    ));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        assert_eq!(graph.stack[0].references.ordered.len(), 3);
        let choices = graph.stack[0].references.choices.as_ref().unwrap();
        assert_eq!(choices.modes.len(), 2);
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let mut rebuilt = MagicEngine::from_semantic_graph(
            MatchId([233; 16]),
            [233; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth(&engine, &graph),
        )
        .expect("independent entwine root");
        assert_eq!(
            rebuilt.semantic_reference_graph(viewer).unwrap().stack[0].references,
            graph.stack[0].references
        );
        let mut native = engine.clone();
        resolve(&mut native);
        resolve(&mut rebuilt);
        for player in [PlayerId(1), PlayerId(2)] {
            let native = native.semantic_reference_graph(player).unwrap();
            let rebuilt = rebuilt.semantic_reference_graph(player).unwrap();
            assert_eq!(native.players, rebuilt.players);
            assert!(native.stack.is_empty());
            assert!(rebuilt.stack.is_empty());
        }
    }
    // A selected public cost cannot be attached to a single-mode or duplicate-mode election.
    for modes in [
        vec![vizier_magic::state::ModeId(1)],
        vec![vizier_magic::state::ModeId(1); 2],
    ] {
        let mut record = engine.serialization_record();
        let object = record
            .state
            .active_flow_context()
            .unwrap()
            .objects_in(
                record
                    .state
                    .active_flow_context()
                    .unwrap()
                    .location(ZoneKind::Stack, None)
                    .unwrap(),
            )
            .unwrap()[0];
        let vizier_magic::state::ObjectRole::Spell(spell) =
            &mut record.state.objects_mut().get_mut(object).unwrap().role
        else {
            panic!("held spell");
        };
        spell.choices.modes = modes;
        if let Ok(forged) =
            MagicEngine::from_serialization_record(engine.card_pack().clone(), record)
        {
            assert!(forged.semantic_reference_graph(PlayerId(2)).is_err());
        }
    }
}
