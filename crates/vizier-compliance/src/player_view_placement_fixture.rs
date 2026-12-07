//! Small independent games, explicit pool payment and root-only buffered guesses.
use crate::player_view_sequence_tests::{checkpoint, pass, ready, submit, truth};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use vizier_content_magic::CardDefId;
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic::{
    MagicCommand, MagicEngine, ManaPaymentChoice, ObjectGroupChoiceKind, PaymentSelection,
    SemanticConcealedDiscardPlacement, SemanticConcealedGroupAnswer, SemanticReferenceGraph,
    SemanticRootHypothesis,
};
use vizier_magic_wire::{decode_reference_graph, encode_reference_graph};

struct Game {
    engine: MagicEngine,
    fractional: bool,
    definitions: BTreeMap<ObjectId, CardDefId>,
    groups: BTreeMap<u32, SemanticConcealedGroupAnswer>,
    placements: BTreeMap<u32, SemanticConcealedDiscardPlacement>,
    group_count: u32,
    placement_count: u32,
}

fn source(name: &str, count: usize, controller: &str) -> String {
    let mut source = String::from(
        "compliance = 3; id = \"placement-root-proof\"; case = \"interleaved root\"; rules = \"mcr-2026-08-07\"; oracle = \"oracle-2026-08-22\"; defaults = isolated_action_v3; state {\n",
    );
    for (index, player) in ["A", "B", "C"].iter().take(count).enumerate() {
        writeln!(source, "player {player} {{ life = 20; }}").unwrap();
        let hand = if name == "Balance" { 4 - index } else { 3 };
        for (slot, card) in ["Forest", "Mountain", "Swamp", "Grizzly Bears"]
            .iter()
            .take(hand)
            .enumerate()
        {
            writeln!(
                source,
                "card \"{card}\" as ${player}_hand_{slot} {{ owner = {player}; zone = hand; }}"
            )
            .unwrap();
        }
        let lands = if name == "Balance" && index != 0 {
            1
        } else {
            2
        };
        for slot in 0..lands {
            writeln!(source, "card \"Forest\" as ${player}_land_{slot} {{ owner = {player}; zone = battlefield; }}").unwrap();
        }
        let creatures = if name == "Balance" { 2 + index } else { 3 };
        for slot in 0..creatures {
            writeln!(source, "card \"Grizzly Bears\" as ${player}_creature_{slot} {{ owner = {player}; zone = battlefield; }}").unwrap();
        }
        for slot in 0..4 {
            writeln!(source, "card \"Forest\" as ${player}_library_{slot} {{ owner = {player}; zone = library; }}").unwrap();
        }
        writeln!(
            source,
            "card \"Library of Leng\" as ${player}_leng {{ owner = {player}; zone = battlefield; }}"
        )
        .unwrap();
    }
    let (color, amount) = match name {
        "Balance" => ("white", 2),
        "Pox" => ("black", 3),
        "Mind Bomb" => ("blue", 1),
        _ => panic!("fixture family"),
    };
    writeln!(source, "card \"{name}\" as $spell {{ owner = {controller}; zone = hand; }}\nmana {controller} = {{ {color}: {amount} }};\n}}\nactions {{ {controller} pass priority; }}").unwrap();
    source
}

fn game(name: &str, count: usize, controller: &str) -> Game {
    let mut fixture = ready(&source(name, count, controller));
    let mut definitions = BTreeMap::new();
    for player in ["A", "B", "C"].iter().take(count) {
        for (slot, name) in ["Forest", "Mountain", "Swamp", "Grizzly Bears"]
            .iter()
            .enumerate()
        {
            if let Some(object) = fixture.objects.get(&format!("{player}_hand_{slot}")) {
                definitions.insert(
                    *object,
                    fixture.engine.card_pack().id_for_name(name).unwrap(),
                );
            }
        }
    }
    let player = fixture.players[controller];
    for _ in 0..count {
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
            object: fixture.objects["spell"],
        },
    );
    let payment = fixture.engine.pending_payment().unwrap();
    let amount = match name {
        "Balance" => 2,
        "Pox" => 3,
        "Mind Bomb" => 1,
        _ => panic!("fixture family"),
    };
    submit(
        &mut fixture.engine,
        player,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0; amount],
                ..Default::default()
            }),
        },
    );
    for _ in 0..count {
        if fixture.engine.pending_object_group_decision().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    assert!(fixture.engine.pending_object_group_decision().is_some());
    Game {
        engine: fixture.engine,
        fractional: name == "Pox",
        definitions,
        groups: BTreeMap::new(),
        placements: BTreeMap::new(),
        group_count: 0,
        placement_count: 0,
    }
}

fn slots(game: &Game, player: PlayerId, objects: &[ObjectId]) -> Vec<u32> {
    let hand = game.engine.hidden_zone_cards(player).1;
    objects
        .iter()
        .map(|object| {
            u32::try_from(
                hand.iter()
                    .position(|definition| definition == &game.definitions[object])
                    .unwrap(),
            )
            .unwrap()
        })
        .collect()
}

fn hypothesis(game: &Game, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut result = truth(&game.engine, graph);
    if game.fractional
        && graph.pending_discard_placement.is_none()
        && graph
            .pending_object_group
            .as_ref()
            .is_none_or(|choice| choice.kind != ObjectGroupChoiceKind::CleanupDiscard)
    {
        return result;
    }
    result.concealed_group_answers = game
        .groups
        .iter()
        .filter(|(_, answer)| answer.player != graph.viewer)
        .map(|(key, answer)| (*key, answer.clone()))
        .collect();
    result.concealed_discard_placements = game
        .placements
        .iter()
        .filter(|(_, answer)| answer.player != graph.viewer)
        .map(|(key, answer)| (*key, answer.clone()))
        .collect();
    result
}

fn root(game: &Game, graph: &SemanticReferenceGraph) -> MagicEngine {
    let decoded = decode_reference_graph(
        &encode_reference_graph(graph).unwrap(),
        game.engine.card_pack(),
    )
    .unwrap();
    assert_eq!(&decoded, graph);
    let root = MagicEngine::from_semantic_graph(
        MatchId([243; 16]),
        [243; 32],
        game.engine.card_pack().clone(),
        &decoded,
        &hypothesis(game, graph),
    )
    .expect("independent interleaved prefix");
    assert_graphs(&game.engine, &root);
    checkpoint(&root);
    root
}

// Unordered candidate sequence is presentation, as required by graph 86.
// Retain all identities, multiplicities, cardinalities and ordered answers.
fn canonical_candidates(mut graph: SemanticReferenceGraph) -> SemanticReferenceGraph {
    if let Some(choice) = &mut graph.pending_object_group {
        if !choice.ordered {
            choice.candidates.sort_unstable();
        }
        for prior in &mut choice.prior {
            if !prior.ordered {
                prior.candidates.sort_unstable();
            }
        }
    }
    if let Some(choice) = &mut graph.pending_discard_placement {
        for prior in &mut choice.prior {
            if !prior.ordered {
                prior.candidates.sort_unstable();
            }
        }
    }
    graph
}

fn assert_graphs(native: &MagicEngine, root: &MagicEngine) {
    for viewer in native.players() {
        let actual = canonical_candidates(native.semantic_reference_graph(viewer).unwrap());
        let expected = canonical_candidates(root.semantic_reference_graph(viewer).unwrap());
        if actual != expected {
            let actual = format!("{actual:?}");
            let expected = format!("{expected:?}");
            let index = actual
                .bytes()
                .zip(expected.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(actual.len().min(expected.len()));
            let fragment = |s: &str| {
                s.chars()
                    .skip(index.saturating_sub(100))
                    .take(500)
                    .collect::<String>()
            };
            panic!(
                "recipient {viewer:?} differs at {index}: native {}; rebuilt {}",
                fragment(&actual),
                fragment(&expected)
            );
        }
    }
}

fn group_objects(engine: &MagicEngine) -> Vec<ObjectId> {
    let choice = engine.pending_object_group_decision().unwrap();
    // Optional discard chooses two distinct cards; required sacrifices/discards
    // choose their minimum. This fixture has at most two selected cards.
    let count = if choice.kind == ObjectGroupChoiceKind::CleanupDiscard && choice.minimum == 0 {
        2.min(choice.maximum)
    } else {
        choice.minimum
    };
    let mut candidates = choice.candidates;
    // Independent hand allocation can change presentation order. Select the
    // same distinct definitions in both engines, retaining answer order.
    candidates.sort_by_key(|object| {
        (
            engine
                .state()
                .active_object(*object)
                .unwrap()
                .representation
                .card_like()
                .unwrap()
                .card_definition()
                .unwrap(),
            *object,
        )
    });
    candidates[..usize::try_from(count).unwrap()].to_vec()
}

fn group_answer(engine: &mut MagicEngine) {
    let choice = engine.pending_object_group_decision().unwrap();
    submit(
        engine,
        choice.player,
        choice.choose(group_objects(engine)).unwrap(),
    );
}

fn placement_answer(engine: &mut MagicEngine, top: bool) -> Vec<ObjectId> {
    let choice = engine.pending_discard_placement_decision().unwrap();
    let library_top = if top {
        choice.cards.iter().copied().rev().collect()
    } else {
        vec![]
    };
    submit(
        engine,
        choice.player,
        MagicCommand::ChooseDiscardPlacement {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            library_top: library_top.clone(),
        },
    );
    library_top
}

pub(super) fn audit(name: &str, count: usize, controller: &str, top: bool) {
    let mut game = game(name, count, controller);
    let mut stages = 0;
    let mut total_placements = 0;
    let mut fractional_discard_finished = false;
    for _ in 0..32 {
        let viewer = game
            .engine
            .pending_object_group_decision()
            .map(|choice| choice.player)
            .or_else(|| {
                game.engine
                    .pending_discard_placement_decision()
                    .map(|choice| choice.player)
            });
        let Some(viewer) = viewer else {
            break;
        };
        // Pox commits each resource stage before starting the next one; the
        // new in-flight cursor no longer contains the discard-stage answers.
        if name == "Pox"
            && !fractional_discard_finished
            && game
                .engine
                .pending_object_group_decision()
                .is_some_and(|choice| choice.kind == ObjectGroupChoiceKind::SacrificePermanents)
        {
            assert_eq!(game.placement_count as usize, count);
            game.groups.clear();
            game.placements.clear();
            game.group_count = 0;
            game.placement_count = 0;
            fractional_discard_finished = true;
        }
        let graph = game.engine.semantic_reference_graph(viewer).unwrap();
        let mut rebuilt = root(&game, &graph);
        checkpoint(&game.engine);
        if let Some(choice) = game.engine.pending_object_group_decision() {
            let hand_slots = (choice.kind == ObjectGroupChoiceKind::CleanupDiscard)
                .then(|| slots(&game, choice.player, &group_objects(&game.engine)));
            group_answer(&mut game.engine);
            group_answer(&mut rebuilt);
            if let Some(hand_slots) = hand_slots {
                game.groups.insert(
                    game.group_count,
                    SemanticConcealedGroupAnswer {
                        player: choice.player,
                        hand_slots,
                    },
                );
            }
            game.group_count += 1;
        } else {
            let choice = game.engine.pending_discard_placement_decision().unwrap();
            let selected = if top {
                choice.cards.iter().copied().rev().collect::<Vec<_>>()
            } else {
                vec![]
            };
            let library_top_slots = slots(&game, choice.player, &selected);
            placement_answer(&mut game.engine, top);
            placement_answer(&mut rebuilt, top);
            game.placements.insert(
                game.placement_count,
                SemanticConcealedDiscardPlacement {
                    player: choice.player,
                    library_top_slots,
                },
            );
            game.placement_count += 1;
            total_placements += 1;
        }
        assert_graphs(&game.engine, &rebuilt);
        stages += 1;
    }
    assert!(
        game.engine.pending_object_group_decision().is_none()
            && game.engine.pending_discard_placement_decision().is_none()
    );
    let expected = if name == "Balance" { count - 1 } else { count };
    assert_eq!(total_placements, expected);
    assert!(name != "Pox" || fractional_discard_finished);
    assert!(stages > count);
}
