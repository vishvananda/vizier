#[path = "simulation_action_sources_tests.rs"]
mod action_sources;

#[path = "simulation_spell_combat_tests.rs"]
mod combat;

#[path = "simulation_payment_groups_tests.rs"]
mod payment_groups;

#[path = "simulation_policy_tests.rs"]
mod policy;

#[path = "simulation_payment_policy_tests.rs"]
mod payment_policy;

#[path = "simulation_replanning_tests.rs"]
mod replanning;

#[path = "simulation_spell_roles_tests.rs"]
mod roles;

use super::*;
use crate::bot_search::sample_hypothesis;
const PROFILE: SimulationProfileId = SimulationProfileId::DeclaredTargetedSpellsV1;
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SORCERY: &str = "00000000-0000-0000-0000-00000000a801";
static COMMAND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(88_000);

fn fixture(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/targeted-spells.vzc"
    )))
    .unwrap();
    let ids = [FOREST, ISLAND, MOUNTAIN, BOLT, COUNTER, BEARS, SORCERY]
        .map(|oracle| pack.id_for_oracle(oracle).unwrap());
    let mut cards = ids.repeat(4);
    if twin {
        cards.reverse();
    }
    cards.extend(ids);
    let decks = [PlayerId(1), PlayerId(2)]
        .map(|player| SimulationDecklist {
            player,
            definitions: cards.clone(),
        })
        .to_vec();
    let mut live = MagicEngine::new_with_opening_hands(
        MatchId([if twin { 91 } else { 92 }; 16]),
        [if twin { 93 } else { 94 }; 32],
        pack,
        [(PlayerId(1), cards.clone()), (PlayerId(2), cards)],
        7,
    )
    .unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        for (definition, count) in [(ids[0], 2), (ids[1], 4), (ids[2], 2)] {
            let objects = [ZoneKind::Hand, ZoneKind::Library]
                .into_iter()
                .flat_map(|kind| {
                    live.objects_in(live.location(kind, Some(player)))
                        .iter()
                        .copied()
                })
                .filter(|object| live.card_definition(*object) == Some(definition))
                .take(count)
                .collect::<Vec<_>>();
            for object in objects {
                move_card(&mut live, object, ZoneKind::Battlefield);
            }
        }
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
    let export = live
        .simulation_export_with_profile(viewer, decks, PROFILE)
        .unwrap();
    let mut hypothesis =
        sample_hypothesis(&live.pack, &export.observation, decks, [82; 32], 83).unwrap();
    let inverse = export
        .bindings
        .iter()
        .map(|(handle, object)| (*object, *handle))
        .collect::<BTreeMap<_, _>>();
    // Truth is used only by the test comparator to prove next-transition parity.
    for zone in &mut hypothesis.zones {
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
    let world = ObservedSimulationPosition::import(live.pack.clone(), export.observation)
        .unwrap()
        .materialize(&hypothesis)
        .unwrap();
    assert_eq!(
        world.engine.state.components.len(),
        decks
            .iter()
            .map(|deck| deck.definitions.len())
            .sum::<usize>()
    );
    world
}
fn execute(
    live: &mut MagicEngine,
    decks: &[SimulationDecklist],
    kind: SimulationActionKind,
) -> HypotheticalPosition {
    let player = super::super::hypothetical::decision_actor(live);
    let world = imported(live, decks, player);
    let action = SimulationAction { player, kind };
    assert!(
        world.legal_actions(1024).unwrap().actions.contains(&action),
        "{action:?}"
    );
    let root = live
        .simulation_root_with_profile(player, decks, PROFILE)
        .unwrap();
    let dispatched = crate::game::test_support::dispatch(
        &root,
        live,
        &action,
        (
            ActorId(1),
            ClientCommandId(COMMAND.fetch_add(1, std::sync::atomic::Ordering::Relaxed)),
        ),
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
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(live, decks, viewer),
            next.simulation_export(viewer).unwrap().observation
        );
    }
    next
}
fn cast(
    live: &mut MagicEngine,
    decks: &[SimulationDecklist],
    oracle: &str,
) -> HypotheticalPosition {
    let player = super::super::hypothetical::decision_actor(live);
    let definition = live.pack.id_for_oracle(oracle).unwrap();
    let current = observation(live, decks, player);
    let card = current
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(player))
        .flat_map(|zone| &zone.known)
        .find(|card| card.definition == definition)
        .unwrap()
        .handle;
    execute(live, decks, SimulationActionKind::Cast(card))
}

fn pay(live: &mut MagicEngine, decks: &[SimulationDecklist], oracles: &[&str]) {
    for oracle in oracles {
        let player = super::super::hypothetical::decision_actor(live);
        let definition = live.pack.id_for_oracle(oracle).unwrap();
        let current = observation(live, decks, player);
        let source = current
            .battlefield
            .iter()
            .find(|card| {
                card.facts.controller == player
                    && !card.facts.tapped
                    && card.facts.identity == crate::AnalysisIdentity::Card(definition)
            })
            .unwrap()
            .handle;
        execute(
            live,
            decks,
            SimulationActionKind::PaySource {
                source,
                ordinal: 0,
                mana: None,
                accepted: None,
                sacrifice: None,
                counters_removed: None,
            },
        );
    }
    execute(live, decks, SimulationActionKind::CommitPayment);
}

#[test]
fn simulation_spell_target_payment_stack_and_damage_reimport() {
    let (mut live, decks) = fixture(false);
    let next = cast(&mut live, &decks, BOLT);
    assert!(next.requires_planning_completion());
    execute(&mut live, &decks, SimulationActionKind::CancelTarget);
    cast(&mut live, &decks, BOLT);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    assert!(observation(&live, &decks, PlayerId(1)).payment.is_some());
    pay(&mut live, &decks, &[MOUNTAIN]);
    let next = imported(&live, &decks, PlayerId(1));
    assert_eq!(
        next.simulation_export(PlayerId(1))
            .unwrap()
            .observation
            .stack
            .len(),
        1
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 17);
}

#[test]
fn simulation_spell_counter_response_and_generic_joint_payment() {
    let (mut live, decks) = fixture(false);
    cast(&mut live, &decks, SORCERY);
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
    );
    pay(&mut live, &decks, &[FOREST, FOREST, MOUNTAIN]);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    cast(&mut live, &decks, COUNTER);
    let spell = observation(&live, &decks, PlayerId(2)).stack[0].handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(spell)),
    );
    pay(&mut live, &decks, &[ISLAND, ISLAND]);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    cast(&mut live, &decks, COUNTER);
    let counter = observation(&live, &decks, PlayerId(1)).stack[1].handle;
    execute(
        &mut live,
        &decks,
        SimulationActionKind::ChooseTarget(SimulationTarget::Card(counter)),
    );
    pay(&mut live, &decks, &[ISLAND, ISLAND]);
    assert_eq!(observation(&live, &decks, PlayerId(1)).stack.len(), 3);
    for _ in 0..4 {
        execute(&mut live, &decks, SimulationActionKind::Pass);
    }
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 17);
}

fn target_and_pay(
    live: &mut MagicEngine,
    decks: &[SimulationDecklist],
    target: SimulationTarget,
    mana: &[&str],
) {
    execute(live, decks, SimulationActionKind::ChooseTarget(target));
    pay(live, decks, mana);
}
fn extra_counters(live: &mut MagicEngine) {
    let definition = live.pack.id_for_oracle(COUNTER).unwrap();
    for player in [PlayerId(1), PlayerId(2)] {
        let card = live
            .objects_in(live.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .find(|object| live.card_definition(*object) == Some(definition))
            .unwrap();
        move_card(live, card, ZoneKind::Hand);
    }
}
fn target_stack(live: &mut MagicEngine, decks: &[SimulationDecklist], index: usize) {
    cast(live, decks, COUNTER);
    let player = super::super::hypothetical::decision_actor(live);
    let target = observation(live, decks, player).stack[index].handle;
    target_and_pay(
        live,
        decks,
        SimulationTarget::Card(target),
        &[ISLAND, ISLAND],
    );
}
fn departed_fixture(twin: bool) -> (MagicEngine, Vec<SimulationDecklist>) {
    let (mut live, decks) = fixture(twin);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    (live, decks)
}
#[test]
fn simulation_spell_departed_target_replays_public_announcement_and_physical_witness() {
    let (mut live, decks) = departed_fixture(false);
    let observation = observation(&live, &decks, PlayerId(1));
    assert_eq!(observation.stack.len(), 1);
    assert_eq!(observation.past_spells.len(), 1);
    let world = imported(&live, &decks, PlayerId(1));
    assert_eq!(
        world.simulation_export(PlayerId(1)).unwrap().observation,
        observation
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
}
#[test]
fn simulation_spell_recursive_departed_counterspell_closure() {
    let (mut live, decks) = fixture(false);
    extra_counters(&mut live);
    cast(&mut live, &decks, BOLT);
    target_and_pay(
        &mut live,
        &decks,
        SimulationTarget::Player(PlayerId(2)),
        &[MOUNTAIN],
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 1);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 1);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    target_stack(&mut live, &decks, 0);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    let observation = observation(&live, &decks, PlayerId(1));
    assert_eq!(observation.stack.len(), 1);
    assert_eq!(observation.past_spells.len(), 2);
    let world = imported(&live, &decks, PlayerId(1));
    assert_eq!(
        world.simulation_export(PlayerId(1)).unwrap().observation,
        observation
    );
    execute(&mut live, &decks, SimulationActionKind::Pass);
    execute(&mut live, &decks, SimulationActionKind::Pass);
    assert_eq!(live.player(PlayerId(2)).unwrap().life.get(), 20);
}

#[test]
fn simulation_spell_hidden_twins_preserve_pending_and_departed_public_facts() {
    let (left, decks) = departed_fixture(false);
    let (right, _) = departed_fixture(true);
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(&left, &decks, viewer),
            observation(&right, &decks, viewer)
        );
    }
    let (mut left, decks) = fixture(false);
    let (mut right, _) = fixture(true);
    for live in [&mut left, &mut right] {
        cast(live, &decks, BOLT);
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        assert_eq!(
            observation(&left, &decks, viewer),
            observation(&right, &decks, viewer)
        );
    }
}

#[test]
fn simulation_spell_rejects_cyclic_orphan_and_unwitnessed_public_history() {
    let (live, decks) = departed_fixture(false);
    let observed = observation(&live, &decks, PlayerId(1));
    for defect in 0..4 {
        let mut malformed = observed.clone();
        match defect {
            0 => {
                malformed.past_spells[0].definition = live.pack.id_for_oracle(COUNTER).unwrap();
                malformed.past_spells[0].targets = vec![SimulationStackTarget::DepartedCard(
                    malformed.past_spells[0].handle,
                )];
            }
            1 => {
                let mut extra = malformed.past_spells[0].clone();
                extra.handle = SimulationPastHandle(2);
                malformed.past_spells.push(extra);
            }
            2 => malformed.past_spells[0].owner = PlayerId(2),
            _ => malformed.past_spells[0].targets.clear(),
        }
        assert!(ObservedSimulationPosition::import(live.pack.clone(), malformed).is_err());
    }
    let root = ObservedSimulationPosition::import(live.pack.clone(), observed.clone()).unwrap();
    let valid = sample_hypothesis(&live.pack, &observed, &decks, [78; 32], 79).unwrap();
    for defect in 0..3 {
        let mut malformed = valid.clone();
        match defect {
            0 => malformed.past_cards.clear(),
            1 => malformed.past_cards[0].current_card = observed.battlefield[0].handle,
            _ => malformed.past_cards.push(malformed.past_cards[0].clone()),
        }
        assert!(root.validate_hypothesis(&malformed).is_err());
    }
    for profile in [
        SimulationProfileId::DeclaredPrintedCombatV1,
        SimulationProfileId::DeclaredTapDamageV1,
    ] {
        let old = live.observe_for_simulation_with_profile(PlayerId(1), &decks, profile);
        assert!(
            old.is_err()
                || ObservedSimulationPosition::import(live.pack.clone(), old.unwrap()).is_err()
        );
    }
}

#[test]
fn simulation_spell_pending_cycle_keys_retain_selected_target_and_stage() {
    let (live, decks) = fixture(false);
    let original = imported(&live, &decks, PlayerId(1));
    let bolt = live.pack.id_for_oracle(BOLT).unwrap();
    let handle = observation(&live, &decks, PlayerId(1))
        .zones
        .iter()
        .filter(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .flat_map(|zone| &zone.known)
        .find(|card| card.definition == bolt)
        .unwrap()
        .handle;
    let cast = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Cast(handle),
    };
    let target = apply(&original, &cast);
    assert!(target.planning_cycle_key().is_some());
    let cancelled = apply(
        &target,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::CancelTarget,
        },
    );
    let repeated = apply(&cancelled, &cast);
    assert_eq!(target.planning_cycle_key(), repeated.planning_cycle_key());
    let own = apply(
        &target,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(1))),
        },
    );
    let opposing = apply(
        &target,
        &SimulationAction {
            player: PlayerId(1),
            kind: SimulationActionKind::ChooseTarget(SimulationTarget::Player(PlayerId(2))),
        },
    );
    assert_eq!(own.engine.state, opposing.engine.state);
    assert_ne!(own.planning_cycle_key(), opposing.planning_cycle_key());
    assert_ne!(target.planning_cycle_key(), own.planning_cycle_key());
}
