//! Printed temporary exile, the second exile and the entry trigger, from
//! both independently reconstructed recipient roots.
use crate::common::{advance_quietly, issued, issued_payment, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationError, Target, TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LAGRELLA: &str = "6a98b586-5187-48a1-bde3-f6141f3e9cb1";
const VEHICLE: &str = "864a9276-2fec-49b3-bc53-008608de5ab6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn setup(source: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("linked_return.jsonl"));
    let mut rows = vec![
        (source, A, ZoneKind::Hand),
        (BOLT, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for land in [FOREST, ISLAND, PLAINS, PLAINS, PLAINS] {
        rows.push((land, A, ZoneKind::Battlefield));
    }
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, owner, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([81; 16]),
        [81; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    let mut id = 1;
    for land in [FOREST, ISLAND, PLAINS] {
        tap_mana(&mut game, &mut id, A, land, 1);
    }
    if source == VEHICLE {
        tap_mana(&mut game, &mut id, A, PLAINS, 2);
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, source);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    paid(&mut game, &mut id, outcome);
    resolve(&mut game, &mut id);
    assert!(game.pending_target_decision().is_some());
    (game, id)
}

fn paid(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        let result = issued_payment(game, &payment, ClientCommandId(*id));
        assert!(matches!(result, MagicOutcome::Committed(_)));
        *id += 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    game.current_characteristics(permanent(game, oracle))
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn counters(game: &MagicEngine, oracle: &str) -> i64 {
    let card = permanent(game, oracle);
    let flow = game.state().active_flow_context().unwrap();
    let (_, object) = flow.objects().find(|(id, _)| *id == card).unwrap();
    object.counters.values().map(|count| count.get()).sum()
}

fn answer(game: &MagicEngine, cards: &[&str]) -> MagicCommand {
    let pending = game.pending_target_decision().unwrap();
    let [group] = pending.groups.as_slice() else {
        panic!("one announced group");
    };
    assert_eq!(pending.authority, A);
    assert_eq!(group.minimum, 0);
    MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: cards
                .iter()
                .map(|card| Target::Object(permanent(game, card)))
                .collect(),
            divisions: Vec::new(),
        }],
    }
}

fn choose(game: &mut MagicEngine, id: &mut u64, cards: &[&str]) {
    let command = answer(game, cards);
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn reject(game: &MagicEngine, cards: &[&str]) {
    let mut copy = game.clone();
    let command = answer(&copy, cards);
    let before = copy.state().clone();
    let mut id = copy.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut copy, &mut id, A, command),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(copy.state(), &before);
}

fn check_wait(game: &MagicEngine, source: &str) {
    let mut actor = root(game, A).unwrap();
    reject(&actor, &[source]);
    reject(&actor, &[BEAR, MEMNITE]);
    let mut id = actor.pending_command_id().unwrap().0;
    choose(&mut actor, &mut id, &[]);
    resolve(&mut actor, &mut id);
    assert_eq!(power(&actor, BEAR), 2);
    assert_eq!(power(&actor, CRAB), 1);
    match root(game, B) {
        Ok(observer) => {
            if observer.pending_target_decision().is_some() {
                let decline = answer(&observer, &[]);
                let mut projection = ViewerProjection::for_player_view(B, 7);
                assert!(
                    observer
                        .player_view_action_for_command(&mut projection, B, &decline)
                        .is_err()
                );
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer target wait {error:?}"),
    }
}

fn bolt(game: &mut MagicEngine, id: &mut u64, target: &str) {
    tap_mana(game, id, A, MOUNTAIN, 1);
    let object = object_in(game, Some(A), ZoneKind::Hand, BOLT);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(pending) = outcome else {
        panic!("bolt target");
    };
    let command = pending
        .choose_single(Target::Object(permanent(game, target)))
        .unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    paid(game, id, outcome);
}

#[test]
fn lagrella_returns_together_then_triggers_only_for_its_controller() {
    let (mut game, mut id) = setup(LAGRELLA);
    check_wait(&game, LAGRELLA);
    choose(&mut game, &mut id, &[BEAR, CRAB]);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Exile, BEAR);
        object_in(&copy, None, ZoneKind::Exile, CRAB);
        let missing_child = root_with_graph(&game, viewer, |graph| {
            let marker = graph
                .effects
                .iter_mut()
                .find(|effect| effect.captured.len() == 2)
                .expect("source-bound set with a return trigger");
            marker.captured.truncate(1);
        });
        assert!(missing_child.is_err());
    }
    bolt(&mut game, &mut id, LAGRELLA);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        resolve(&mut copy, &mut next);
        object_in(&copy, Some(A), ZoneKind::Graveyard, LAGRELLA);
        assert_eq!(power(&copy, BEAR), 2);
        assert_eq!(power(&copy, CRAB), 1);
        assert_eq!(counters(&copy, BEAR), 0);
        let mut trigger = root(&copy, viewer).unwrap();
        resolve(&mut trigger, &mut next);
        assert_eq!(power(&trigger, BEAR), 4);
        assert_eq!(power(&trigger, CRAB), 1);
        assert_eq!(counters(&trigger, BEAR), 2);
        assert_eq!(counters(&trigger, CRAB), 0);
    }
}

#[test]
fn lagrella_departure_before_resolution_prevents_the_exile() {
    let (mut game, mut id) = setup(LAGRELLA);
    let bear = permanent(&game, BEAR);
    choose(&mut game, &mut id, &[BEAR]);
    bolt(&mut game, &mut id, LAGRELLA);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let same = permanent(&copy, BEAR);
        let mut next = id;
        resolve(&mut copy, &mut next);
        assert_eq!(permanent(&copy, BEAR), same);
    }
    resolve(&mut game, &mut id);
    assert_eq!(permanent(&game, BEAR), bear);
}

fn advance_to(game: &mut MagicEngine, id: &mut u64, player: PlayerId, step: Option<StepKind>) {
    for _ in 0..64 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.step == step
            && (step.is_some() || turn.phase == PhaseKind::PrecombatMain)
        {
            return;
        }
        assert!(matches!(
            advance_quietly(game, id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("turn boundary missing");
}

#[test]
fn limousine_attack_releases_only_the_previous_exile_on_success() {
    let (mut game, mut id) = setup(VEHICLE);
    check_wait(&game, VEHICLE);
    choose(&mut game, &mut id, &[CRAB]);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Exile, CRAB);
    }
    advance_to(&mut game, &mut id, B, None);
    advance_to(&mut game, &mut id, A, None);
    let source = permanent(&game, VEHICLE);
    let ability_ordinal = (0..4)
        .find(|ordinal| {
            game.effective_activated_ability_definition(source, *ordinal)
                .is_some()
        })
        .unwrap();
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("crew requires a creature payment");
    };
    let creature = permanent(&game, BEAR);
    let pending = game.pending_command_id().unwrap();
    let outcome =
        crate::common::issued_payment_with_picks(&mut game, &payment, pending, &[creature]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    id = pending.0 + 1;
    resolve(&mut game, &mut id);
    assert_eq!(power(&game, VEHICLE), 4);
    advance_to(&mut game, &mut id, A, Some(StepKind::DeclareAttackers));
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::DeclareAttackers {
            attackers: vec![source],
            defender: B,
            bands: Vec::new(),
            attacker_defenders: Vec::new(),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    reject(&game, &[VEHICLE]);
    let mut interrupted = root(&game, A).unwrap();
    let mut interrupted_id = interrupted.pending_command_id().unwrap().0;
    choose(&mut interrupted, &mut interrupted_id, &[MEMNITE]);
    bolt(&mut interrupted, &mut interrupted_id, MEMNITE);
    resolve(&mut interrupted, &mut interrupted_id);
    for viewer in [A, B] {
        let mut copy = root(&interrupted, viewer).unwrap();
        let mut next = interrupted_id;
        resolve(&mut copy, &mut next);
        object_in(&copy, None, ZoneKind::Exile, CRAB);
        object_in(&copy, Some(A), ZoneKind::Graveyard, MEMNITE);
    }
    for declined in [true, false] {
        let mut actor = root(&game, A).unwrap();
        let mut next = actor.pending_command_id().unwrap().0;
        if declined {
            choose(&mut actor, &mut next, &[]);
        } else {
            choose(&mut actor, &mut next, &[MEMNITE]);
        }
        for viewer in [A, B] {
            let mut copy = root(&actor, viewer).unwrap();
            let mut command = next;
            resolve(&mut copy, &mut command);
            let (kept, live) = if declined {
                (CRAB, MEMNITE)
            } else {
                (MEMNITE, CRAB)
            };
            object_in(&copy, None, ZoneKind::Exile, kept);
            permanent(&copy, live);
        }
    }
}
