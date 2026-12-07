use crate::{CasePackCompiler, build_fixture, elaborate_input, parse_input};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    SemanticReferenceGraph, SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

fn truth(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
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

fn fixture() -> (MagicEngine, vizier_core::ObjectId) {
    let source = include_str!(
        "../../../compliance/cases/foundation/04-mana/improvise-artifacts-pay-generic.mtg"
    );
    let compiler = CasePackCompiler::for_named_cards(&[
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
        "Foundry Assembler",
        "Darksteel Relic",
    ])
    .unwrap();
    let parsed = parse_input(source, "improvise root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = elaborate_input(parsed, &pack).unwrap();
    let built = build_fixture(&input, pack).unwrap();
    (built.engine, built.objects["subject"])
}

fn meta(engine: &MagicEngine, player: PlayerId) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    }
}

fn roundtrip_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let decoded =
            decode_reference_graph(&encode_reference_graph(&graph).unwrap(), engine.card_pack())
                .unwrap();
        assert_eq!(decoded, graph);
        let rebuilt = MagicEngine::from_semantic_graph(
            MatchId([126; 16]),
            [126; 32],
            engine.card_pack().clone(),
            &decoded,
            &truth(engine, &graph),
        );
        if graph.pending && graph.pending_payment.is_none() {
            // The opponent receives an opaque suspension, with no payer choices
            // or hidden spell. It must not invent a resumable payment root.
            assert_eq!(
                rebuilt.err(),
                Some(vizier_magic::SimulationError::IncompleteKnowledge)
            );
            continue;
        }
        let mut rebuilt = rebuilt.expect("independent improvise root");
        let rebuilt_graph = rebuilt.semantic_reference_graph(viewer).unwrap();
        assert_eq!(rebuilt_graph.battlefield.len(), graph.battlefield.len());
        assert_eq!(rebuilt_graph.stack.len(), graph.stack.len());
        assert_eq!(rebuilt_graph.players, graph.players);
        assert_eq!(
            rebuilt_graph
                .stack
                .first()
                .map(|card| &card.references.paid_cost),
            graph.stack.first().map(|card| &card.references.paid_cost)
        );
        if graph.pending_payment.is_some() {
            let mut native = engine.clone();
            pay(&mut native);
            pay(&mut rebuilt);
            let native_graph = native.semantic_reference_graph(viewer).unwrap();
            let root_graph = rebuilt.semantic_reference_graph(viewer).unwrap();
            assert_eq!(root_graph.stack.len(), 1);
            assert_eq!(
                root_graph.stack[0].references.paid_cost,
                native_graph.stack[0].references.paid_cost
            );
            assert!(rebuilt.pending_payment().is_none());
        }
    }
}

fn pay(engine: &mut MagicEngine) {
    let prompt = engine.pending_payment().unwrap();
    let outcome = engine.submit(
        meta(engine, PlayerId(1)),
        MagicCommand::ChoosePayment {
            decision_id: prompt.id,
            decision_revision: prompt.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: Vec::new(),
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

pub(crate) fn initial_payment_stack_and_resolution_roundtrip_for_both_recipients() {
    let (mut engine, subject) = fixture();
    roundtrip_roots(&engine);
    let outcome = engine.submit(
        meta(&engine, PlayerId(1)),
        MagicCommand::CastSpell { object: subject },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}")
    };
    roundtrip_roots(&engine);
    let view = engine.project(PlayerId(1));
    let offers = &view.payment.as_ref().unwrap().sources;
    assert_eq!(offers.len(), 2);
    assert!(offers.iter().all(|offer| offer.ability == "Tap artifact for improvise" && offer.output == "Pay {1}"));
    assert!(engine.project(PlayerId(2)).payment.is_none());
    let outcome = engine.submit(
        meta(&engine, PlayerId(1)),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: Vec::new(),
            },
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    roundtrip_roots(&engine);
    for command in 2..4 {
        let player = engine.project(PlayerId(1)).priority.holder.unwrap();
        let mut command_meta = meta(&engine, player);
        command_meta.command_id = ClientCommandId(command);
        let outcome = engine.submit(command_meta, MagicCommand::PassPriority);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    roundtrip_roots(&engine);
}
