//! Shared clash continuations must survive both recipient boundaries.
#[test]
fn clash_reveals_placements_opponents_and_repetition_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/05-effects/clash-apnap-placement", 0),
        ("foundation/05-effects/clash-both-empty", 0),
        ("foundation/05-effects/clash-empty-opponent", 0),
        ("foundation/05-effects/clash-empty-self", 0),
        ("foundation/05-effects/clash-entry-counters", 0),
        ("foundation/05-effects/clash-loss", 0),
        ("foundation/05-effects/clash-opponent-choice", 0),
        ("foundation/05-effects/clash-repeat-process", 0),
        ("foundation/05-effects/clash-tie", 0),
        ("foundation/05-effects/clash-win-bottom", 0),
    ]);
}

use crate::player_view_sequence_tests::{checkpoint, pass, submit, truth};
use vizier_magic::{MagicCommand, MagicEngine, ManaPaymentChoice, PaymentSelection};

fn rebuild(
    engine: &MagicEngine,
    graph: &vizier_magic::SemanticReferenceGraph,
) -> Result<MagicEngine, vizier_magic::SimulationError> {
    let decoded = vizier_magic_wire::decode_reference_graph(
        &vizier_magic_wire::encode_reference_graph(graph).unwrap(),
        engine.card_pack(),
    )
    .unwrap();
    assert_eq!(&decoded, graph);
    let mut hypothesis = truth(engine, graph);
    for fact in &graph.rules_history {
        if let vizier_magic::state::HistoryFactKind::Drew {
            player,
            card: None,
            ordinal,
        } = fact.kind
        {
            let own = engine.semantic_reference_graph(player).unwrap();
            let Some(handle) = own.rules_history.iter().find_map(|fact| match fact.kind {
                vizier_magic::state::HistoryFactKind::Drew {
                    player: owner,
                    card: Some(vizier_magic::SemanticObjectReference::Present(handle)),
                    ordinal: index,
                } if owner == player && index == ordinal => Some(handle),
                _ => None,
            }) else {
                continue;
            };
            if let Some(definition) = own
                .recipient_hand
                .iter()
                .find(|card| card.handle == handle)
                .map(|card| card.definition)
                && let Some(slot) = hypothesis.hands[&player]
                    .iter()
                    .position(|card| *card == definition)
            {
                hypothesis
                    .drawn_hand_slots
                    .entry(player)
                    .or_default()
                    .insert(ordinal, u32::try_from(slot).unwrap());
            }
        }
    }
    MagicEngine::from_semantic_graph(
        vizier_core::MatchId([247; 16]),
        [247; 32],
        engine.card_pack().clone(),
        &decoded,
        &hypothesis,
    )
}

fn first_clash(basename: &str) -> MagicEngine {
    let source = match basename {
        "clash-apnap-placement" => {
            include_str!("testdata/root-clash-apnap-placement.mtg").to_owned()
        }
        "clash-repeat-process" => include_str!("testdata/root-clash-repeat-process.mtg").to_owned(),
        "clash-empty-self" => include_str!("testdata/root-clash-empty-self.mtg").to_owned(),
        "clash-empty-opponent" => include_str!("testdata/root-clash-empty-opponent.mtg").to_owned(),
        "clash-opponent-choice" => {
            include_str!("testdata/root-clash-opponent-choice.mtg").to_owned()
        }
        _ => std::fs::read_to_string(format!(
            "{}/../../compliance/cases/foundation/05-effects/{basename}.mtg",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap(),
    };
    let mut source =
        source.split_once("\nactions {").unwrap().0.to_owned() + "\nactions { A pass priority; }\n";
    if basename == "clash-repeat-process" {
        // Distinct draw witnesses let a foreign-hand hypothesis bind every
        // historic draw occurrence without identifying interchangeable twins.
        for (index, name) in ["draw_one", "draw_two", "draw_three", "draw_four"]
            .into_iter()
            .enumerate()
        {
            source = source.replace("definitions {", &format!("definitions {{ card @{name} {{ name = \"Root Draw {index}\"; types = [artifact]; mana_cost = [generic {}]; }}", index + 1));
            source = source.replace(
                &format!("card @zero as ${name}"),
                &format!("card @{name} as ${name}"),
            );
        }
    }
    let parsed = crate::parse_input(&source, "clash-root.mtg").unwrap();
    let pack = crate::CasePackCompiler::for_named_cards(&[
        "Plains", "Island", "Swamp", "Mountain", "Forest",
    ])
    .unwrap()
    .compile_fixture(&parsed)
    .unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let mut fixture = crate::build_fixture(&input, pack).unwrap();
    let player = fixture.players["A"];
    for _ in 0..fixture.engine.players().len() {
        if crate::fixture_projection::rules_view(&fixture.engine, player)
            .priority
            .holder
            == Some(player)
        {
            break;
        }
        pass(&mut fixture.engine);
    }
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::CastSpell {
            object: fixture.objects["subject"],
        },
    );
    let payment = fixture.engine.pending_payment().unwrap();
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0],
                ..Default::default()
            }),
        },
    );
    while fixture.engine.pending_object_group_decision().is_none()
        && fixture.engine.pending_target_decision().is_none()
    {
        pass(&mut fixture.engine);
    }
    checkpoint(&fixture.engine)
}

fn answer(engine: &mut MagicEngine, bottom: bool) {
    let pending = engine.pending_object_group_decision().unwrap();
    submit(
        engine,
        pending.player,
        MagicCommand::ChooseObjectGroup {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            objects: if bottom {
                pending.candidates
            } else {
                Vec::new()
            },
        },
    );
}

fn same_public(native: &MagicEngine, root: &MagicEngine) {
    for viewer in native.players() {
        assert_eq!(
            native.semantic_reference_graph(viewer).unwrap(),
            root.semantic_reference_graph(viewer).unwrap()
        );
    }
}

fn every_placement(engine: &MagicEngine, depth: usize) {
    if engine.pending_object_group_decision().is_none() {
        return;
    }
    assert!(
        depth < 6,
        "bounded test's repeated draws exhaust the fixture"
    );
    let viewer = engine.pending_object_group_decision().unwrap().player;
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let root = rebuild(engine, &graph).unwrap_or_else(|error| {
        panic!(
            "independent clash continuation depth {depth}: {error:?}; choice {:?}",
            graph.pending_clash
        )
    });
    same_public(engine, &root);
    for bottom in [false, true] {
        let mut native = checkpoint(engine);
        let mut rebuilt = checkpoint(&root);
        answer(&mut native, bottom);
        answer(&mut rebuilt, bottom);
        same_public(&native, &rebuilt);
        every_placement(&native, depth + 1);
    }
}

#[test]
fn clash_independent_roots_preserve_every_apnap_and_repeat_placement_future() {
    for basename in [
        "clash-apnap-placement",
        "clash-repeat-process",
        "clash-empty-self",
        "clash-empty-opponent",
    ] {
        every_placement(&first_clash(basename), 0);
    }
}

#[test]
fn clash_independent_roots_reject_forged_tops_opponents_and_answer_prefixes() {
    let engine = first_clash("clash-apnap-placement");
    let viewer = engine.pending_object_group_decision().unwrap().player;
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let reject = |forged| assert!(rebuild(&engine, &forged).is_err());
    let mut forged = graph.clone();
    forged.pending_clash.as_mut().unwrap().opponent =
        Some(graph.pending_clash.as_ref().unwrap().controller);
    reject(forged);
    let mut forged = graph.clone();
    forged.pending_clash.as_mut().unwrap().cards[0].handle =
        forged.pending_clash.as_ref().unwrap().cards[1].handle;
    assert!(vizier_magic_wire::encode_reference_graph(&forged).is_err());
    let mut forged = graph.clone();
    forged.pending_clash.as_mut().unwrap().cards[0].bottom = Some(true);
    reject(forged);
    let mut forged = graph.clone();
    forged.visible_library[0].depth = 1;
    reject(forged);
}

#[test]
fn clash_opponent_roots_keep_unrevealed_libraries_private_and_preserve_every_opponent() {
    let engine = first_clash("clash-opponent-choice");
    let viewer = engine.pending_target_decision().unwrap().player;
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    assert!(graph.visible_library.is_empty());
    assert!(graph.pending_clash.as_ref().unwrap().cards.is_empty());
    for opponent in &graph.pending_clash.as_ref().unwrap().opponents {
        let mut hypothesis = truth(&engine, &graph);
        hypothesis.libraries.get_mut(opponent).unwrap().reverse();
        let alternative = MagicEngine::from_semantic_graph(
            vizier_core::MatchId([246; 16]),
            [246; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        same_public(&engine, &alternative);
    }
    let root = rebuild(&engine, &graph).unwrap();
    same_public(&engine, &root);
    let mut forged = graph.clone();
    forged.pending_clash.as_mut().unwrap().opponents.reverse();
    assert!(rebuild(&engine, &forged).is_err());
    for opponent in &graph.pending_clash.as_ref().unwrap().opponents {
        let mut native = checkpoint(&engine);
        let mut rebuilt = checkpoint(&root);
        for current in [&mut native, &mut rebuilt] {
            let pending = current.pending_target_decision().unwrap();
            submit(
                current,
                pending.player,
                MagicCommand::ChooseTargets {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    groups: vec![vizier_magic::TargetSelection {
                        group_id: pending.groups[0].id,
                        targets: vec![vizier_magic::Target::Player(*opponent)],
                        divisions: Vec::new(),
                    }],
                },
            );
        }
        same_public(&native, &rebuilt);
        every_placement(&native, 0);
    }
}
