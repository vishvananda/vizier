//! A turn's damage predates the attachment. Both checks of the trigger
//! must still find it in each independently reconstructed game.
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AXE: &str = "e024870c-af13-4ef3-be27-cdd84dab7d7d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const THEFT: &str = "9b22cc97-003f-4227-acdc-7a0857674b67";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn permanent(game: &MagicEngine, card: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, card)
}

fn stack_size(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn power(game: &MagicEngine, card: &str) -> i64 {
    game.current_characteristics(permanent(game, card))
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn phase(game: &MagicEngine) -> PhaseKind {
    game.state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
}

fn after_combat(blocked: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("thirsting_axe.jsonl"));
    let mut rows = vec![
        (AXE, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (THEFT, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([73; 16]),
        [73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..2 {
        if phase(&game) == PhaseKind::PrecombatMain {
            break;
        }
        resolve(&mut game, &mut id);
    }
    assert_eq!(phase(&game), PhaseKind::PrecombatMain);
    resolve(&mut game, &mut id);
    resolve(&mut game, &mut id);
    let attacker = permanent(&game, BEAR);
    let attack = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        defender: B,
        attacker_defenders: Vec::new(),
        bands: Vec::new(),
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &attack),
        MagicOutcome::Committed(_)
    ));
    resolve(&mut game, &mut id);
    let blocks = if blocked {
        vec![BlockAssignment {
            attacker,
            blocker: permanent(&game, CRAB),
        }]
    } else {
        Vec::new()
    };
    let block = MagicCommand::DeclareBlockers { blocks };
    assert!(matches!(
        issued(&mut game, &mut id, B, &block),
        MagicOutcome::Committed(_)
    ));
    for _ in 0..3 {
        resolve(&mut game, &mut id);
    }
    assert_eq!(phase(&game), PhaseKind::PostcombatMain);
    game
}

fn pay(game: &mut MagicEngine, id: &mut u64, player: PlayerId, answer: &MagicCommand) {
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, player, answer);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected payment, got {outcome:?}");
    };
    let pending = game.pending_command_id().unwrap();
    assert_eq!(pending, ClientCommandId(*id));
    assert!(matches!(
        issued_payment(game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
}

fn equip(game: &mut MagicEngine, id: &mut u64, host: &str) {
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: permanent(game, AXE),
            ability_ordinal: 2,
        },
    };
    let MagicOutcome::Suspended(targets) = issued(game, id, A, &command) else {
        panic!("expected equip target");
    };
    assert!(
        targets
            .choose_single(Target::Object(permanent(game, CRAB)))
            .is_none()
    );
    let answer = targets
        .choose_single(Target::Object(permanent(game, host)))
        .unwrap();
    pay(game, id, A, &answer);
    resolve(game, id);
}

fn move_to_bear(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let command = MagicCommand::CastSpell {
        object: object_in(game, Some(B), ZoneKind::Hand, THEFT),
    };
    let MagicOutcome::Suspended(choice) = issued(game, id, B, &command) else {
        panic!("expected attachment targets");
    };
    assert_eq!(choice.groups.len(), 2);
    let groups = choice
        .groups
        .iter()
        .zip([AXE, BEAR])
        .map(|(group, card)| TargetSelection {
            group_id: group.id,
            targets: vec![Target::Object(permanent(game, card))],
            divisions: Vec::new(),
        })
        .collect();
    let answer = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups,
    };
    pay(game, id, B, &answer);
    assert_eq!(stack_size(game), 2);
    resolve(game, id);
    assert_eq!(power(game, BEAR), 6);
    assert_eq!(power(game, MEMNITE), 1);
    assert_eq!(stack_size(game), 1);
}

#[test]
fn earlier_combat_controls_observation_in_both_roots() {
    for blocked in [true, false] {
        let game = after_combat(blocked);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut id = 100;
            equip(&mut copy, &mut id, BEAR);
            assert_eq!(power(&copy, BEAR), 6);
            resolve(&mut copy, &mut id);
            assert_eq!(phase(&copy), PhaseKind::Ending);
            assert_eq!(stack_size(&copy), usize::from(!blocked));
            if blocked {
                assert_eq!(power(&copy, BEAR), 6);
            } else {
                resolve(&mut copy, &mut id);
                object_in(&copy, Some(A), ZoneKind::Graveyard, BEAR);
            }
            for seat in [A, B] {
                let final_root = root(&copy, seat).unwrap();
                assert_eq!(
                    region(&final_root, A, ZoneKind::Graveyard).len(),
                    usize::from(!blocked)
                );
                assert_eq!(stack_size(&final_root), 0);
            }
        }
    }
}

#[test]
fn intervening_condition_follows_new_host_in_both_roots() {
    for blocked in [true, false] {
        let mut game = after_combat(blocked);
        let mut id = 200;
        equip(&mut game, &mut id, MEMNITE);
        resolve(&mut game, &mut id);
        assert_eq!(stack_size(&game), 1);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut id = 300;
            move_to_bear(&mut copy, &mut id);
            for seat in [A, B] {
                let mut before_resolution = root(&copy, seat).unwrap();
                let mut id = 400;
                resolve(&mut before_resolution, &mut id);
                assert_eq!(stack_size(&before_resolution), 0);
                assert_eq!(power(&before_resolution, MEMNITE), 1);
                if blocked {
                    assert_eq!(power(&before_resolution, BEAR), 6);
                } else {
                    object_in(&before_resolution, Some(A), ZoneKind::Graveyard, BEAR);
                }
            }
        }
    }
}
