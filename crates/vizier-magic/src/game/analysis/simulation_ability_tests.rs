#[path = "simulation_ability_validation_tests.rs"]
mod validation;

#[path = "simulation_past_tests.rs"]
mod past;

#[path = "simulation_ability_combat_tests.rs"]
mod ability_combat;

use super::*;
use crate::AnalysisIdentity;
use crate::bot_search::sample_hypothesis;
use crate::state::{ObjectRole, PhaseKind};

const PINGER: &str = "5e961d15-5972-4e4b-9385-1cd7cd7c6bbe";
const TREEFOLK: &str = "b7c0bb85-fb87-4c73-bc1b-7b4dc763c7e8";
const PROFILE: SimulationProfileId = SimulationProfileId::DeclaredTapDamageV1;
static COMMAND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(99_000);

fn fixture(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/fixed-tap-damage.vzc"
    )))
    .unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let pinger = pack.id_for_oracle(PINGER).unwrap();
    let treefolk = pack.id_for_oracle(TREEFOLK).unwrap();
    let mut deck = vec![forest; 12];
    deck.extend([bears; 4]);
    deck.extend([pinger; 4]);
    deck.extend([treefolk; 2]);
    let decks = [PlayerId(1), PlayerId(2)]
        .into_iter()
        .map(|player| SimulationDecklist {
            player,
            definitions: {
                let mut cards = deck.clone();
                cards.extend([bears, pinger, forest]);
                cards
            },
        })
        .collect::<Vec<_>>();
    if twin {
        deck.reverse();
    }
    deck.extend([bears, pinger, forest]);
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([if twin { 84 } else { 83 }; 16]),
        [if twin { 87 } else { 86 }; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        3,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        for (definition, count) in [(forest, 2), (pinger, 2), (treefolk, 1)] {
            let cards = [ZoneKind::Hand, ZoneKind::Library]
                .into_iter()
                .flat_map(|kind| {
                    live.objects_in(live.location(kind, Some(player)))
                        .iter()
                        .copied()
                })
                .filter(|object| live.card_definition(*object) == Some(definition))
                .take(count)
                .collect::<Vec<_>>();
            assert_eq!(cards.len(), count);
            for card in cards {
                move_card(&mut live, card, ZoneKind::Battlefield);
            }
        }
    }
    // Test setup changes only public readiness; runtime import has its separate
    // validated semantic constructor and receives no trusted engine state.
    let address = live.state.active_flow_address();
    let timestamp = live.state.next_timestamp;
    {
        let turn = &mut live
            .state
            .instances
            .get_mut(address.game)
            .unwrap()
            .flows
            .get_mut(address.flow)
            .unwrap()
            .turn;
        turn.started_at = timestamp;
        turn.player_turn_starts = [PlayerId(1), PlayerId(2)]
            .into_iter()
            .map(|player| (player, timestamp))
            .collect::<std::collections::BTreeMap<_, _>>()
            .into();
    }
    (live, decks)
}

fn observation(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
    viewer: PlayerId,
) -> SimulationObservation {
    live.observe_for_simulation_with_profile(viewer, decks, PROFILE)
        .unwrap()
}

fn imported(
    live: &MagicEngine,
    decks: &[SimulationDecklist],
    viewer: PlayerId,
) -> HypotheticalPosition {
    let observation = observation(live, decks, viewer);
    let mut assumed = sample_hypothesis(&live.pack, &observation, decks, [88; 32], 89).unwrap();
    // Privileged truth is used only by this production-parity test comparator.
    let export = live
        .simulation_export_with_profile(viewer, decks, PROFILE)
        .unwrap();
    let inverse = export
        .bindings
        .iter()
        .map(|(handle, object)| (*object, *handle))
        .collect::<BTreeMap<_, _>>();
    for zone in &mut assumed.zones {
        zone.cards = live
            .objects_in(live.location(zone.kind, zone.owner))
            .iter()
            .filter_map(|object| {
                Some(HypothesisCard {
                    definition: live.card_definition(*object)?,
                    owner: live.owner(*object)?,
                    known_handle: inverse.get(object).copied(),
                })
            })
            .collect();
    }
    ObservedSimulationPosition::import(live.pack.clone(), observation)
        .unwrap()
        .materialize(&assumed)
        .unwrap()
}

fn equal(live: &MagicEngine, decks: &[SimulationDecklist], world: &HypotheticalPosition) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(live, decks, viewer),
            world.simulation_export(viewer).unwrap().observation
        );
    }
}

fn execute(
    live: &mut MagicEngine,
    decks: &[SimulationDecklist],
    kind: SimulationActionKind,
) -> HypotheticalPosition {
    let player = super::super::hypothetical::decision_actor(live);
    let world = imported(live, decks, player);
    let action = SimulationAction { player, kind };
    assert!(world.legal_actions(1024).unwrap().actions.contains(&action));
    let root = live
        .simulation_root_with_profile(player, decks, PROFILE)
        .unwrap();
    let identity = COMMAND.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dispatched = crate::game::test_support::dispatch(
        &root,
        live,
        &action,
        (ActorId(1), ClientCommandId(identity)),
    );
    let outcome = live.submit_dispatch(dispatched);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedPayment(_)
                | MagicOutcome::DecisionAborted
        ),
        "{outcome:?}"
    );
    let next = apply(&world, &action);
    equal(live, decks, &next);
    next
}

fn activation(world: &HypotheticalPosition) -> SimulationActionKind {
    world
        .legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::ActivateAbility { .. }))
        .unwrap()
        .kind
}

#[test]
fn simulation_ability_own_target_cancel_and_face_resolution_match_production() {
    let (mut live, decks) = fixture(false);
    assert!(
        live.simulation_root_with_decks(PlayerId(1), &decks)
            .is_err()
    );
    let world = imported(&live, &decks, PlayerId(1));
    equal(&live, &decks, &world);
    let next = execute(&mut live, &decks, activation(&world));
    assert!(next.requires_planning_completion());
    assert!(
        next.simulation_export(PlayerId(1))
            .unwrap()
            .observation
            .target_choice
            .is_some()
    );
    let next = execute(&mut live, &decks, SimulationActionKind::CancelTarget);
    let next = execute(&mut live, &decks, activation(&next));
    assert!(next.observe(PlayerId(1)).decision.is_some());
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    assert_eq!(observation(&live, &decks, PlayerId(1)).stack.len(), 1);
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 19);
}

#[test]
fn simulation_ability_hidden_twins_preserve_source_roles_and_full_observation() {
    let (mut left, decks) = fixture(false);
    let (mut right, _) = fixture(true);
    for live in [&mut left, &mut right] {
        let world = imported(live, &decks, PlayerId(1));
        let action = activation(&world);
        execute(live, &decks, action);
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(&left, &decks, viewer),
            observation(&right, &decks, viewer)
        );
    }
}

#[test]
fn simulation_ability_mixed_creature_stack_and_precombat_marked_damage() {
    let (mut live, decks) = fixture(false);
    let world = imported(&live, &decks, PlayerId(1));
    let cast = world
        .legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
        .unwrap();
    execute(&mut live, &decks, cast.kind);
    for _ in 0..2 {
        let next = imported(&live, &decks, PlayerId(1));
        let action = next
            .legal_actions(1024)
            .unwrap()
            .actions
            .into_iter()
            .find(|action| matches!(action.kind, SimulationActionKind::PaySource { .. }))
            .unwrap();
        execute(&mut live, &decks, action.kind);
    }
    let next = execute(&mut live, &decks, SimulationActionKind::CommitPayment);
    execute(&mut live, &decks, activation(&next));
    let current = observation(&live, &decks, PlayerId(1));
    let target=current.battlefield.iter().find(|card| matches!(card.facts.identity,AnalysisIdentity::Card(id) if live.pack.id_for_oracle(TREEFOLK)==Some(id))).unwrap().handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(target)),
    );
    assert_eq!(observation(&live, &decks, PlayerId(1)).stack.len(), 2);
    for _ in 0..2 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert_eq!(live.active_flow().turn.phase, PhaseKind::PrecombatMain);
    assert!(
        live.project(PlayerId(1))
            .battlefield
            .iter()
            .any(|card| card.damage == 1)
    );
    let next = imported(&live, &decks, PlayerId(1));
    equal(&live, &decks, &next);
    assert_eq!(live.stack_objects().len(), 1);
    assert!(live.stack_objects().iter().all(|object| matches!(
        live.rules_query().object(*object).unwrap().role,
        ObjectRole::Spell(_)
    )));
}
