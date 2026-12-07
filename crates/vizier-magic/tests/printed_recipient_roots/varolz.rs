//! Varolz grants a graveyard card Scavenge at that card's own mana cost.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const VAROLZ: &str = "b6b83b88-0660-4227-895e-78ac43d01b66";
const MORTIVORE: &str = "2f554218-2072-4d9b-b4d4-34f161f1f2a9";
const TARGET: &str = "4b6966f6-052f-4d1d-a3bf-1d3cc91c71d4";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn setup(swamp_count: usize) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("varolz-sources.jsonl"));
    let mut rows = vec![
        (VAROLZ, A, ZoneKind::Battlefield),
        (TARGET, B, ZoneKind::Battlefield),
        (MORTIVORE, A, ZoneKind::Graveyard),
        (MORTIVORE, A, ZoneKind::Graveyard),
    ];
    rows.extend(std::iter::repeat_n(
        (SWAMP, A, ZoneKind::Battlefield),
        swamp_count,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("pinned printing"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([112; 16]),
        [112; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn exile_len(engine: &MagicEngine) -> usize {
    let flow = engine.state().active_flow_context().expect("active flow");
    let exile = flow.location(ZoneKind::Exile, None).expect("shared exile");
    flow.objects_in(exile).expect("objects in exile").len()
}

#[test]
fn printed_varolz_granted_scavenge_retains_graveyard_power_in_both_roots() {
    let (mut underfunded, mut underfunded_id) = setup(3);
    tap_mana(&mut underfunded, &mut underfunded_id, A, SWAMP, 3);
    for viewer in [A, B] {
        let mut short = root(&underfunded, viewer).expect("independent underfunded root");
        let mut short_id = 4000 + u64::from(viewer.0) * 100;
        let source = region(&short, A, ZoneKind::Graveyard)[0];
        let target = object_in(&short, None, ZoneKind::Battlefield, TARGET);
        let grantor = object_in(&short, None, ZoneKind::Battlefield, VAROLZ);
        let ordinal = short
            .effective_granted_activation_ordinal(source, grantor, 1)
            .expect("applicable granted Scavenge even when underfunded");
        assert!(
            short
                .effective_granted_activation_ordinal(source, grantor, 0)
                .is_none()
        );
        assert!(
            short
                .effective_granted_activation_ordinal(source, grantor, 2)
                .is_none()
        );
        assert!(
            short
                .effective_granted_activation_ordinal(source, target, 1)
                .is_none()
        );
        let attempted = submit(
            &mut short,
            &mut short_id,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                },
            },
        );
        let outcome = match attempted {
            MagicOutcome::Suspended(choice) => {
                let group = &choice.groups[0];
                assert!(group.legal_targets.contains(&Target::Object(target)));
                submit(
                    &mut short,
                    &mut short_id,
                    A,
                    MagicCommand::ChooseTargets {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        groups: vec![TargetSelection {
                            group_id: group.id,
                            targets: vec![Target::Object(target)],
                            divisions: Vec::new(),
                        }],
                    },
                )
            }
            outcome => outcome,
        };
        assert!(
            matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
            "three black cannot cover Mortivore's four-mana printed cost: {outcome:?}"
        );
        assert_eq!(region(&short, A, ZoneKind::Graveyard).len(), 2);
        assert_eq!(exile_len(&short), 0);
    }
    let (mut game, mut id) = setup(4);
    tap_mana(&mut game, &mut id, A, SWAMP, 4);
    let live_source = region(&game, A, ZoneKind::Graveyard)[0];
    let live_grantor = object_in(&game, None, ZoneKind::Battlefield, VAROLZ);
    let live_ordinal = game
        .effective_granted_activation_ordinal(live_source, live_grantor, 1)
        .expect("live printed Scavenge grant");
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "varolz", "before activation");
        let independent = root(&game, viewer).expect("independent ready root");
        let source = region(&independent, A, ZoneKind::Graveyard)[0];
        let grantor = object_in(&independent, None, ZoneKind::Battlefield, VAROLZ);
        assert_eq!(
            independent.effective_granted_activation_ordinal(source, grantor, 1),
            Some(live_ordinal),
            "each recipient must rederive the exact grant"
        );
    }
    let mut root_a = root(&game, A).expect("independent owner root");
    let mut command_id = 1000;
    let source = region(&root_a, A, ZoneKind::Graveyard)[0];
    assert_eq!(
        root_a
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    let target = object_in(&root_a, None, ZoneKind::Battlefield, TARGET);
    let grantor = object_in(&root_a, None, ZoneKind::Battlefield, VAROLZ);
    let ordinal = root_a
        .effective_granted_activation_ordinal(source, grantor, 1)
        .expect("printed granted Scavenge");
    let MagicOutcome::Suspended(choice) = submit(
        &mut root_a,
        &mut command_id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    ) else {
        panic!("printed granted scavenge target decision")
    };
    let group = &choice.groups[0];
    assert!(group.legal_targets.contains(&Target::Object(target)));
    let outcome = submit(
        &mut root_a,
        &mut command_id,
        A,
        MagicCommand::ChooseTargets {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            groups: vec![TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(target)],
                divisions: Vec::new(),
            }],
        },
    );
    finish_payment(&mut root_a, &mut command_id, outcome);
    assert_eq!(region(&root_a, A, ZoneKind::Graveyard).len(), 1);
    let exiled = object_in(&root_a, None, ZoneKind::Exile, MORTIVORE);
    assert!(
        root_a
            .effective_granted_activation_ordinal(exiled, grantor, 1)
            .is_none()
    );
    assert!(
        root_a
            .effective_granted_activation_ordinal(target, grantor, 1)
            .is_none()
    );
    assert_eq!(
        root_a
            .current_characteristics(exiled)
            .unwrap()
            .power
            .unwrap()
            .get(),
        1
    );
    assert_eq!(
        root_a
            .current_characteristics(target)
            .unwrap()
            .power
            .unwrap()
            .get(),
        1
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&root_a, viewer, "varolz", "paid ability on stack");
        let mut branch = root(&root_a, viewer).expect("independent pending-resolution root");
        let mut branch_id = 2000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        let target = object_in(&branch, None, ZoneKind::Battlefield, TARGET);
        assert_eq!(
            branch
                .current_characteristics(target)
                .unwrap()
                .power
                .unwrap()
                .get(),
            3,
            "two counters use the source's pre-exile power, not its current power of one"
        );
        assert_eq!(region(&branch, A, ZoneKind::Graveyard).len(), 1);
        assert_eq!(exile_len(&branch), 1);
    }
}
