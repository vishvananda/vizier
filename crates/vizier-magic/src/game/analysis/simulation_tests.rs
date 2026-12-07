#[path = "semantic_materialize_tests.rs"]
mod starting_resources;

#[path = "simulation_spell_tests.rs"]
mod spells;

#[path = "simulation_ability_tests.rs"]
mod abilities;

#[path = "simulation_payment_order_tests.rs"]
mod payment_order;

#[path = "simulation_combat_horizon_tests.rs"]
mod combat_horizon;

#[path = "simulation_planning_tests.rs"]
mod planning;

#[path = "simulation_knowledge_tests.rs"]
mod knowledge;

#[path = "simulation_combat_tests.rs"]
mod combat;

#[path = "simulation_stack_tests.rs"]
mod stack;

#[path = "simulation_payment_tests.rs"]
mod payment;

#[path = "simulation_timing_tests.rs"]
mod timing;

#[path = "simulation_cleanup_tests.rs"]
mod cleanup;

#[path = "simulation_inventory_tests.rs"]
mod inventory;

#[path = "simulation_mana_tests.rs"]
mod mana;

#[path = "simulation_evaluation_tests.rs"]
mod evaluation;

#[path = "simulation_wide_board_tests.rs"]
mod wide_board;

#[path = "simulation_scheduled_tests.rs"]
mod scheduled;

#[path = "simulation_required_attacker_tests.rs"]
mod required_attacker;

#[path = "simulation_multi_ability_tests.rs"]
mod multi_ability;

#[path = "simulation_token_tests.rs"]
mod token;

#[path = "simulation_upkeep_payment_tests.rs"]
mod upkeep_payment;

#[path = "simulation_damage_tests.rs"]
mod damage;

#[path = "simulation_trample_tests.rs"]
mod trample;

#[path = "simulation_objective_tests.rs"]
mod objective;

#[path = "simulation_prompt_tests.rs"]
mod prompts;

#[path = "simulation_search_projection_tests.rs"]
mod search_projection;

#[path = "simulation_decision_tests.rs"]
mod decisions;

#[path = "simulation_key_tests.rs"]
mod keys;

#[path = "node_cost_tests.rs"]
mod node_cost;

#[path = "simulation_opening_tests.rs"]
mod opening;

#[path = "simulation_root_tests.rs"]
mod root;

#[path = "simulation_search_tests.rs"]
mod search;

use std::collections::BTreeMap;

use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

use crate::game::tests::instance_isolation::move_card;
use crate::state::ZoneKind;
use crate::{CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

use super::*;

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.jsonl"
));
const CARDPACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/analysis/printed-combat.vzc"
));
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn engine(twin: bool) -> MagicEngine {
    let pack = CardPack::from_artifact(CARDPACK).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let mut deck = vec![forest, bears, forest, bears, forest, bears];
    if twin {
        deck.reverse();
    }
    deck.extend([forest, forest, bears]);
    MagicEngine::new_with_opening_hands(
        MatchId([if twin { 9 } else { 7 }; 16]),
        [if twin { 4 } else { 2 }; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap()
}

fn true_hypothesis(engine: &MagicEngine, viewer: PlayerId, id: u64) -> SimulationHypothesis {
    // Privileged truth is used ONLY by this parity-test comparator, never the
    // exporter/importer or sampling API.
    let exported = engine.simulation_export(viewer).unwrap();
    let inverse = exported
        .bindings
        .iter()
        .map(|(handle, object)| (*object, *handle))
        .collect::<BTreeMap<_, _>>();
    let zones = exported
        .observation
        .zones
        .iter()
        .map(|zone| HypothesisZone {
            kind: zone.kind,
            owner: zone.owner,
            cards: engine
                .objects_in(engine.location(zone.kind, zone.owner))
                .iter()
                .map(|object| HypothesisCard {
                    definition: engine.card_definition(*object).unwrap(),
                    owner: engine.owner(*object).unwrap(),
                    known_handle: inverse.get(object).copied(),
                })
                .collect(),
        })
        .collect::<Vec<_>>();
    let declared_decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| {
            let mut definitions = zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .filter(|card| card.owner == player)
                .map(|card| card.definition)
                .collect::<Vec<_>>();
            definitions.extend(
                exported
                    .observation
                    .battlefield
                    .iter()
                    .filter(|card| card.facts.owner == player)
                    .map(|card| match card.facts.identity {
                        crate::AnalysisIdentity::Card(id) => id,
                        _ => panic!("card"),
                    }),
            );
            SimulationDecklist {
                player,
                definitions,
            }
        })
        .collect();
    SimulationHypothesis {
        past_cards: Vec::new(),
        id,
        independent_seed: [35; 32],
        declared_decks,
        zones,
        mana_pools: [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| SimulationManaPool {
                player,
                order: engine
                    .observe_for_simulation(player)
                    .unwrap()
                    .players
                    .into_iter()
                    .find(|state| state.id == player)
                    .unwrap()
                    .known_mana_order
                    .unwrap(),
            })
            .collect(),
    }
}

fn position(engine: &MagicEngine) -> HypotheticalPosition {
    let observation = engine.observe_for_simulation(PlayerId(1)).unwrap();
    let root = ObservedSimulationPosition::import(engine.pack.clone(), observation).unwrap();
    root.materialize(&true_hypothesis(engine, PlayerId(1), 17))
        .unwrap_or_else(|error| panic!("{error:?} materializing {:?}", root.observation()))
}

fn apply(position: &HypotheticalPosition, action: &SimulationAction) -> HypotheticalPosition {
    match position.fork_after(action, 10_000).unwrap_or_else(|error| {
        panic!(
            "{error:?}: {action:?}; view={:?}",
            position.observe(action.player)
        )
    }) {
        SimulationTransition::Complete {
            position,
            work_used,
            ..
        } => {
            assert!((1..=10_000).contains(&work_used));
            position
        }
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("ordinary action exceeded work slice")
        }
    }
}

#[test]
fn simulation_materializes_real_root_and_does_not_mutate_live() {
    let mut live = engine(false);
    let object = live.objects_in(live.location(ZoneKind::Hand, Some(PlayerId(2))))[0];
    move_card(&mut live, object, ZoneKind::Battlefield);
    let before = live.state.canonical_hash();
    let hypothetical = position(&live);
    assert_eq!(
        hypothetical
            .engine
            .observe_for_simulation(PlayerId(1))
            .unwrap(),
        live.observe_for_simulation(PlayerId(1)).unwrap()
    );
    assert_ne!(hypothetical.engine.match_id(), live.match_id());
    assert_ne!(hypothetical.engine.state.canonical_hash(), before);
    let sibling = hypothetical.fork();
    let play = hypothetical
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let child = apply(&hypothetical, &play);
    assert_ne!(child.transposition_key(), hypothetical.transposition_key());
    assert_eq!(
        sibling.transposition_key(),
        hypothetical.transposition_key()
    );
    assert_eq!(live.state.canonical_hash(), before);
}

#[test]
fn simulation_hypothetical_land_matches_production_command() {
    let mut live = engine(false);
    let hypothesis = position(&live);
    let play = hypothesis
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let SimulationActionKind::PlayLand(handle) = play.kind else {
        unreachable!()
    };
    let object = live.simulation_export(PlayerId(1)).unwrap().bindings[&handle];
    let meta = MagicCommandMeta {
        match_id: live.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: live.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        live.submit(meta, MagicCommand::PlayLand { object }),
        MagicOutcome::Committed(_)
    ));
    let child = apply(&hypothesis, &play);
    assert_eq!(
        child.engine.observe_for_simulation(PlayerId(1)).unwrap(),
        live.observe_for_simulation(PlayerId(1)).unwrap()
    );
}

#[test]
fn simulation_hidden_twins_share_public_root_and_actions() {
    let left = engine(false);
    let right = engine(true);
    assert_eq!(
        left.observe_for_simulation(PlayerId(1)).unwrap(),
        right.observe_for_simulation(PlayerId(1)).unwrap()
    );
    let left = position(&left);
    let right = position(&right);
    assert_eq!(
        left.information_key(PlayerId(1)),
        right.information_key(PlayerId(1))
    );
    assert_eq!(
        left.legal_actions(64).unwrap().actions,
        right.legal_actions(64).unwrap().actions
    );
    assert_ne!(left.transposition_key(), right.transposition_key());
}

#[test]
fn simulation_budget_and_action_prefix_are_explicit() {
    let position = position(&engine(false));
    let actions = position.legal_actions(1).unwrap();
    assert_eq!(actions.actions.len(), 1);
    assert!(!actions.complete);
    let before = position.transposition_key();
    assert!(matches!(
        position.fork_after(&actions.actions[0], 0).unwrap(),
        SimulationTransition::WorkLimit { work_used: 0 }
    ));
    assert_eq!(position.transposition_key(), before);
    let mut action = actions.actions[0].clone();
    action.player = PlayerId(2);
    assert!(matches!(
        position.fork_after(&action, 100),
        Err(SimulationError::InvalidAction)
    ));
}

#[test]
fn simulation_rejects_inconsistent_card_hypotheses() {
    let live = engine(false);
    let root = ObservedSimulationPosition::import(
        live.pack.clone(),
        live.observe_for_simulation(PlayerId(1)).unwrap(),
    )
    .unwrap();
    let good = true_hypothesis(&live, PlayerId(1), 3);
    root.validate_hypothesis(&good).unwrap();
    let mut bad = good.clone();
    bad.zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap()
        .cards[0]
        .known_handle = None;
    assert_eq!(
        root.validate_hypothesis(&bad),
        Err(SimulationError::InvalidHypothesis)
    );
    let mut bad = good;
    bad.declared_decks[0].definitions.pop();
    assert_eq!(
        root.validate_hypothesis(&bad),
        Err(SimulationError::InvalidHypothesis)
    );
}

#[test]
fn simulation_complete_game_uses_production_rules() {
    let mut current = position(&engine(false));
    let mut cast = 0;
    let mut attack = 0;
    for _ in 0..1000 {
        if let Some(terminal) = current.observe(PlayerId(1)).terminal {
            assert!(!terminal.winners.is_empty());
            assert!(cast > 0 && attack > 0);
            return;
        }
        let actions = current
            .legal_actions(256)
            .unwrap_or_else(|error| panic!("{error:?}: {:?}", current.observe(current.actor())));
        let best = actions
            .actions
            .iter()
            .max_by_key(|action| match &action.kind {
                SimulationActionKind::PlayLand(_) => 1000,
                SimulationActionKind::Cast(_) => 900,
                SimulationActionKind::CommitPayment => 850,
                SimulationActionKind::PaySource { .. } => 800,
                SimulationActionKind::Attack { attackers, .. } => {
                    700 + i64::try_from(attackers.len()).unwrap()
                }
                SimulationActionKind::Block(blocks) => 600 + i64::try_from(blocks.len()).unwrap(),
                SimulationActionKind::Damage(_) | SimulationActionKind::SelectCards(_) => 500,
                SimulationActionKind::Pass => 400,
                _ => 0,
            })
            .expect("nonterminal has a legal action");
        cast += usize::from(matches!(best.kind, SimulationActionKind::Cast(_)));
        attack += usize::from(
            matches!(&best.kind, SimulationActionKind::Attack { attackers, .. } if !attackers.is_empty()),
        );
        current = apply(&current, best);
    }
    panic!("real simulation did not finish");
}

#[test]
fn simulation_transposition_key_includes_root_action_bindings() {
    let original = position(&engine(false));
    let mut other = original.fork();
    let keys = other
        .root_bindings
        .keys()
        .copied()
        .take(2)
        .collect::<Vec<_>>();
    let first = other.root_bindings[&keys[0]];
    let second = other.root_bindings[&keys[1]];
    std::sync::Arc::make_mut(&mut other.root_bindings).insert(keys[0], second);
    std::sync::Arc::make_mut(&mut other.root_bindings).insert(keys[1], first);
    assert_eq!(
        original.engine.state.canonical_hash(),
        other.engine.state.canonical_hash()
    );
    assert_ne!(original.transposition_key(), other.transposition_key());
}
