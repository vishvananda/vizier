//! Small production packs and explicit payments for multiplayer history audits.
use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::super::{SUPPORTED, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::multiplayer_group_history as history;
use crate::state::ZoneKind;
use crate::{
    AnalysisHandle, CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, SemanticConcealedGroupAnswer, SemanticReferenceGraph, SemanticRootHypothesis,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

pub(super) fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    command: MagicCommand,
) -> MagicOutcome {
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: engine
                .in_flight
                .as_ref()
                .map_or(ClientCommandId(50), |cursor| cursor.meta.command_id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

pub(super) fn pending(name: &str, twin: bool, leng: bool) -> MagicEngine {
    pending_options(name, twin, if leng { &[PlayerId(2)] } else { &[] }, false)
}

pub(super) fn revealed(name: &str) -> MagicEngine {
    pending_options(name, false, &[], true)
}

pub(super) fn placements(name: &str, leng: &[PlayerId], revealed: bool) -> MagicEngine {
    pending_options(name, false, leng, revealed)
}

fn pending_options(name: &str, twin: bool, leng: &[PlayerId], revealed: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let names = [
                "Balance",
                "Pox",
                "Mind Bomb",
                "Eureka",
                "Forest",
                "Mountain",
                "Swamp",
                "Island",
                "Plains",
                "Grizzly Bears",
                "Library of Leng",
                "Revelation",
            ];
            let source = names
                .iter()
                .map(|name| {
                    let marker = format!("\"name\":\"{name}\"");
                    SUPPORTED
                        .lines()
                        .find(|line| line.contains(&marker))
                        .expect("canonical source")
                })
                .collect::<Vec<_>>()
                .join("\n");
            CardPack::from_json_lines(&source).expect("small multiplayer pack")
        })
        .clone();
    let card = |name: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).expect("definition"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let lands: &[&str] = match name {
        "Balance" => &["Plains", "Forest"],
        "Pox" => &["Swamp", "Swamp", "Swamp"],
        "Mind Bomb" => &["Island"],
        "Eureka" => &["Forest", "Forest", "Forest", "Forest"],
        _ => panic!("fixture family"),
    };
    let mut cards = vec![card(name, PlayerId(1), ZoneKind::Hand)];
    for player in [PlayerId(1), PlayerId(2)] {
        for (slot, name) in ["Forest", "Mountain", "Grizzly Bears"].iter().enumerate() {
            if name == &"Grizzly Bears" && player == PlayerId(2) && lands.len() == 2 {
                continue;
            }
            let name = if twin && player == PlayerId(1) && slot == 0 {
                "Swamp"
            } else {
                name
            };
            cards.push(card(name, player, ZoneKind::Hand));
        }
        cards.extend((0..6).map(|_| card("Forest", player, ZoneKind::Library)));
        if matches!(name, "Balance" | "Pox") {
            cards.extend(
                (0..if player == PlayerId(1) { 2 } else { 3 })
                    .map(|_| card("Grizzly Bears", player, ZoneKind::Battlefield)),
            );
        }
    }
    cards.extend(
        lands
            .iter()
            .map(|name| card(name, PlayerId(1), ZoneKind::Battlefield)),
    );
    cards.push(card("Forest", PlayerId(2), ZoneKind::Battlefield));
    for player in leng {
        cards.push(card("Library of Leng", *player, ZoneKind::Battlefield));
    }
    if revealed {
        cards.push(card("Revelation", PlayerId(2), ZoneKind::Battlefield));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([31; 16]),
        [32; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("multiplayer puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::SuspendedPayment(_)
    ));
    let payment = engine.pending_payment().unwrap();
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| engine.controller(*object) == Some(PlayerId(1)))
        .filter(|object| {
            lands
                .iter()
                .any(|name| engine.card_definition(*object) == engine.pack.id_for_name(name))
        })
        .map(|source| ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        })
        .collect();
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sources,
                    ..Default::default()
                }),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    // Unique ids for committed passes; suspended answers retain their parent's id.
    for (player, id) in [(PlayerId(1), 51), (PlayerId(2), 52)] {
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(player.0)),
                player,
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::PassPriority,
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    engine
}

pub(super) fn choose(engine: &mut MagicEngine, slots: &[usize]) {
    let choice = engine
        .pending_object_group_decision()
        .expect("group choice");
    let objects = slots.iter().map(|slot| choice.candidates[*slot]).collect();
    let outcome = submit(engine, choice.player, choice.choose(objects).unwrap());
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
}

pub(super) fn hypothesis(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> SemanticRootHypothesis {
    let mut result = truth(engine, graph);
    let cursor = engine.in_flight.as_ref().unwrap();
    let spell = cursor.subject.object();
    let players = history::prior_players(engine, spell).unwrap();
    for (ordinal, (selection, player)) in cursor
        .object_group_selections
        .iter()
        .zip(players)
        .enumerate()
    {
        if !history::concealed_hand_choice(engine, graph.viewer, player, &selection.choice) {
            continue;
        }
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
        result.concealed_group_answers.insert(
            u32::try_from(ordinal).unwrap(),
            SemanticConcealedGroupAnswer {
                player,
                hand_slots: selection
                    .objects
                    .iter()
                    .map(|object| {
                        u32::try_from(hand.iter().position(|value| value == object).unwrap())
                            .unwrap()
                    })
                    .collect(),
            },
        );
    }
    let players = history::prior_placement_players(engine, spell).unwrap();
    for (ordinal, (selection, player)) in cursor
        .discard_placement_selections
        .iter()
        .zip(players)
        .enumerate()
    {
        if engine.decision_authority(player) == Some(graph.viewer) {
            continue;
        }
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
        result.concealed_discard_placements.insert(
            u32::try_from(ordinal).unwrap(),
            crate::SemanticConcealedDiscardPlacement {
                player,
                library_top_slots: selection
                    .library_top
                    .iter()
                    .map(|card| {
                        u32::try_from(hand.iter().position(|object| object == card).unwrap())
                            .unwrap()
                    })
                    .collect(),
            },
        );
    }
    result
}

pub(super) fn root(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
) -> Result<(MagicEngine, BTreeMap<AnalysisHandle, ObjectId>), crate::SimulationError> {
    let result = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([33; 16]),
        [34; 32],
        engine.pack.clone(),
        graph,
        hypothesis,
    )?;
    let (context, _) = Context::semantic_seed(&result.0, &result.1, graph.viewer).unwrap();
    assert_eq!(
        crate::game::analysis::semantic_references::export(&result.0, &context).unwrap(),
        *graph
    );
    Ok(result)
}
