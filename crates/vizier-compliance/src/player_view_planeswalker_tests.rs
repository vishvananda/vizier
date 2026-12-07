//! Paired production execution and independent recipient roots for CR 306/606.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic::state::{CombatStage, ZoneKind};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    SemanticReferenceGraph, SemanticRootHypothesis, VisibleActionKind,
};

#[test]
fn bounded_control_tracks_concurrent_effects_and_exact_incarnations() {
    crate::tribal_legend_packet_review_tests::chandra_loyalty_limit_damage_domain_snapshot_and_expiry();
    crate::casualty_variable_recipient_tests::variable_loyalty_clauses_agree_through_both_recipients();
    crate::player_view_retained_cost_tests::compare_cases(&[(
        "foundation/planeswalkers/bounded-control-incarnations",
        0,
    )]);
}

#[test]
fn ordinary_activations_on_the_same_permanent_do_not_use_its_loyalty_limit() {
    let source = include_bytes!("testdata/planeswalker-ordinary-near-miss-generic.mtg");
    let check = include_str!("testdata/planeswalker-ordinary-near-miss-generic.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source]).unwrap();
    let native = run(source, "ordinary activation", crate::ExecutionPath::Native);
    let recipient = run(
        source,
        "ordinary activation",
        crate::ExecutionPath::PlayerView,
    );
    let observation = String::from_utf8_lossy(&native.output);
    assert_eq!(native.code, 0, "{observation}");
    assert_eq!(recipient.code, native.code);
    assert_eq!(recipient.output, native.output);
    for expected in check.lines() {
        assert!(
            observation.lines().any(|line| line == expected),
            "{observation}"
        );
    }
}

#[test]
fn loyalty_and_per_attacker_defenders_agree_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[
        ("foundation/planeswalkers/entry", 0),
        ("foundation/planeswalkers/plus", 0),
        ("foundation/planeswalkers/minus", 0),
        ("foundation/planeswalkers/zero", 0),
        ("foundation/planeswalkers/chosen-x", 0),
        ("sets/OGW/chandra-flamecaller-zero-damage", 0),
        ("foundation/planeswalkers/last-counter", 0),
        ("foundation/planeswalkers/fixed-last-counter", 0),
        ("foundation/planeswalkers/insufficient", 1),
        ("foundation/planeswalkers/variable-insufficient", 1),
        ("foundation/planeswalkers/shared-limit", 1),
        ("foundation/planeswalkers/zero-shares-limit", 1),
        ("foundation/planeswalkers/controller", 1),
        ("foundation/planeswalkers/stack-timing", 1),
        ("foundation/planeswalkers/sorcery-timing", 1),
        ("foundation/planeswalkers/mixed-combat", 0),
        ("foundation/planeswalkers/combat-zero", 0),
        ("foundation/planeswalkers/departed-defender", 0),
        ("foundation/planeswalkers/nonwalker-defender", 1),
        ("foundation/planeswalkers/own-walker-defender", 1),
        ("foundation/planeswalkers/noncombat-damage", 0),
        ("sets/LRW/jace-beleren", 0),
        ("sets/XLN/jace-ingenious-mind-mage", 0),
        ("sets/WAR/angrath-captain-of-chaos", 0),
        ("sets/WAR/samut-tyrant-smasher", 0),
    ]);
}

fn prefix(source: &str, actions: usize) -> MagicEngine {
    let compiler =
        CasePackCompiler::for_named_cards(&["Plains", "Island", "Swamp", "Mountain", "Forest"])
            .unwrap();
    let parsed = parse_input(source, "planeswalker root").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = elaborate_input(parsed, &pack).unwrap();
    input.actions.truncate(actions);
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
    for snapshot in &graph.snapshots {
        if !matches!(
            snapshot.incarnation,
            vizier_magic::SemanticIncarnation::Departed(_)
        ) || snapshot.representation.is_token()
        {
            continue;
        }
        let definition = snapshot.representation.card_definition().unwrap();
        if let Some(card) = graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .find(|card| {
                card.owner == snapshot.owner
                    && card.representation.card_definition() == Some(definition)
            })
        {
            result.successors.insert(snapshot.handle, card.handle);
        } else if snapshot.owner == graph.viewer {
            let card = graph
                .recipient_hand
                .iter()
                .find(|card| card.definition == definition)
                .unwrap();
            result.successors.insert(snapshot.handle, card.handle);
        } else {
            let index = result.hands[&snapshot.owner]
                .iter()
                .position(|card| *card == definition)
                .unwrap();
            result.hidden_successors.insert(
                snapshot.handle,
                vizier_magic::SemanticHiddenCardSlot {
                    owner: snapshot.owner,
                    zone: ZoneKind::Hand,
                    index: u32::try_from(index).unwrap(),
                },
            );
        }
    }
    result
}

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: MagicCommand,
    next: u64,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(next),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        },
        command,
    )
}

fn finish_combat(engine: &mut MagicEngine) {
    for next in 1000..1040 {
        let view = engine.project(PlayerId(1));
        if view
            .combat
            .as_ref()
            .is_none_or(|combat| combat.stage == CombatStage::Complete)
        {
            return;
        }
        let blocker = engine.players().into_iter().find(|player| {
            engine
                .project(*player)
                .actions
                .iter()
                .any(|offer| offer.kind == VisibleActionKind::DeclareBlockers)
        });
        let (player, command) = match blocker {
            Some(player) => (player, MagicCommand::DeclareBlockers { blocks: Vec::new() }),
            None => (view.priority.holder.unwrap(), MagicCommand::PassPriority),
        };
        assert!(matches!(
            submit(engine, player, command, next),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("combat did not finish");
}

#[test]
fn mixed_and_departed_defenders_rebuild_from_both_recipient_roots() {
    let mixed = include_str!("../../../compliance/cases/foundation/planeswalkers/mixed-combat.mtg")
        .replace("at B;", "at B hold;");
    let departed =
        include_str!("../../../compliance/cases/foundation/planeswalkers/departed-defender.mtg");
    for (source, actions) in [(mixed.as_str(), 1), (departed, 5)] {
        let engine = prefix(source, actions);
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine
                .semantic_reference_graph(viewer)
                .expect("admitted planeswalker combat");
            let decoded = vizier_magic_wire::decode_reference_graph(
                &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
                engine.card_pack(),
            )
            .unwrap();
            assert_eq!(decoded, graph);
            let mut root = MagicEngine::from_semantic_graph(
                MatchId([238; 16]),
                [238; 32],
                engine.card_pack().clone(),
                &decoded,
                &truth(&engine, &graph),
            )
            .expect("independent planeswalker combat");
            assert_eq!(
                root.semantic_reference_graph(viewer).unwrap().combat,
                graph.combat
            );
            let mut native = engine.clone();
            finish_combat(&mut native);
            finish_combat(&mut root);
            let native = native.semantic_reference_graph(viewer).unwrap();
            let rebuilt = root.semantic_reference_graph(viewer).unwrap();
            assert_eq!(rebuilt.players, native.players);
            assert_eq!(rebuilt.battlefield, native.battlefield);
        }
    }
}

#[test]
fn an_angrath_granted_menace_attacker_refuses_a_single_blocker() {
    let source = include_str!("../../../compliance/cases/sets/WAR/angrath-captain-of-chaos.mtg")
        .replace(
            "$blocker -> $ally, $second_blocker -> $ally",
            "$blocker -> $ally",
        );
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_bytes()]).unwrap();
    for path in [
        crate::ExecutionPath::Native,
        crate::ExecutionPath::PlayerView,
    ] {
        let result = run(source.as_bytes(), "Angrath one blocker", path);
        assert_eq!(
            result.code,
            1,
            "{}",
            String::from_utf8_lossy(&result.output)
        );
    }
}

#[test]
fn paid_loyalty_and_shared_activation_limit_survive_independent_roots() {
    let source = include_str!("testdata/planeswalker-loyalty-plus-original.mtg")
        .replace("ability printed 1;", "ability printed 1 hold;");
    let engine = prefix(&source, 1);
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("paid loyalty graph");
        let mut rebuilt = MagicEngine::from_semantic_graph(
            MatchId([239; 16]),
            [239; 32],
            engine.card_pack().clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .expect("independent paid loyalty root");
        let mut native = engine.clone();
        for game in [&mut native, &mut rebuilt] {
            for next in 1000..1002 {
                let player = game.project(PlayerId(1)).priority.holder.unwrap();
                assert!(matches!(
                    submit(game, player, MagicCommand::PassPriority, next),
                    MagicOutcome::Committed(_)
                ));
            }
            let flow = game.state().active_flow_context().unwrap();
            let subject = flow
                .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
                .unwrap()[0];
            assert!(matches!(
                submit(
                    game,
                    PlayerId(1),
                    MagicCommand::ActivateAbility {
                        activation: vizier_magic::AbilityActivation {
                            source: subject,
                            ability_ordinal: 1
                        }
                    },
                    1002
                ),
                MagicOutcome::Rejected(_)
            ));
            assert!(matches!(
                submit(
                    game,
                    PlayerId(1),
                    MagicCommand::ActivateAbility {
                        activation: vizier_magic::AbilityActivation {
                            source: subject,
                            ability_ordinal: 5
                        }
                    },
                    1003
                ),
                MagicOutcome::Committed(_)
            ));
        }
        assert_eq!(
            native.semantic_reference_graph(viewer).unwrap().players,
            rebuilt.semantic_reference_graph(viewer).unwrap().players
        );
        assert_eq!(
            native.semantic_reference_graph(viewer).unwrap().battlefield,
            rebuilt
                .semantic_reference_graph(viewer)
                .unwrap()
                .battlefield
        );
    }
}

#[test]
fn hypothetical_empty_loyalty_target_group_is_legal_on_the_new_incarnation() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "loyalty-bounded-control-original",
        include_bytes!("testdata/loyalty-bounded-control-original.mtg").as_slice(),
        include_str!("testdata/loyalty-bounded-control-original.check"),
    )]);
}

#[test]
fn original_variable_last_loyalty_replays_on_both_boundaries() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "original variable loyalty last counter",
        include_bytes!("testdata/planeswalker-last-counter-original.mtg"),
        include_str!("testdata/planeswalker-last-counter-original.check"),
    )]);
}
