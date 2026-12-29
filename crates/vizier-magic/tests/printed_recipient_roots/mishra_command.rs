//! A printed X modal spell through independently decoded recipient roots.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "25434ea3-bcfa-4dae-a16e-10ab87ce32af";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("mishra-command-sources.jsonl"));
    let mut rows = vec![(SPELL, A, ZoneKind::Hand), (BEAR, A, ZoneKind::Battlefield)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([178; 16]),
        [178; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    (game, id)
}

fn cast_and_resolve(game: &mut MagicEngine, id: &mut u64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let mut outcome = submit(game, id, A, MagicCommand::CastSpell { object: spell });
    let mut targets = 0;
    loop {
        outcome = match outcome {
            MagicOutcome::SuspendedModes(choice) => {
                let command = choice
                    .choose_modes(vec![choice.modes[1], choice.modes[3]])
                    .unwrap();
                *id = game.pending_command_id().unwrap().0;
                submit(game, id, A, command)
            }
            MagicOutcome::SuspendedVariables(choice) => {
                *id = game.pending_command_id().unwrap().0;
                submit(game, id, A, choice.choose_x(1.into()).unwrap())
            }
            MagicOutcome::Suspended(choice) => {
                let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
                let target = Target::Object(bear);
                let groups = choice
                    .groups
                    .iter()
                    .map(|group| {
                        assert!(group.legal_targets.contains(&target));
                        targets += 1;
                        TargetSelection {
                            group_id: group.id,
                            targets: vec![target],
                            divisions: vec![],
                        }
                    })
                    .collect();
                *id = game.pending_command_id().unwrap().0;
                submit(
                    game,
                    id,
                    A,
                    MagicCommand::ChooseTargets {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        groups,
                    },
                )
            }
            MagicOutcome::SuspendedPayment(payment) => {
                finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
                break;
            }
            MagicOutcome::Committed(_) => break,
            MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_) => panic!("unexpected command announcement"),
        };
    }
    assert_eq!(targets, 2);
    resolve(game, id);
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        game.current_characteristics(bear)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    let flow = game.state().active_flow_context().unwrap();
    let (_, state) = flow.objects().find(|(object, _)| *object == bear).unwrap();
    let vizier_magic_wire::state::ObjectRole::Permanent(permanent) = &state.role else {
        panic!("permanent");
    };
    assert_eq!(permanent.damage.marked.get(), 1);
}

#[test]
fn printed_mishra_command_x_modal_continuation_from_each_serialized_root() {
    let (mut native, mut id) = setup();
    for viewer in [A, B] {
        let mut branch = root(&native, viewer).expect("serialized recipient root");
        let mut bid = 11000 + u64::from(viewer.0) * 100;
        cast_and_resolve(&mut branch, &mut bid);
        root(&branch, viewer).expect("resolved recipient root");
    }
    cast_and_resolve(&mut native, &mut id);
}
