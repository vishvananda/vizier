//! Printed Zirda's activation discount at independent recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ZIRDA: &str = "7b515c56-7b1e-42a8-82b0-1b30201fb162";
const BALLISTA: &str = "4b515bb0-f275-4400-8032-3173b799ab40";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCES: &str = include_str!("zirda-sources.jsonl");

fn fixture(zirda_owner: PlayerId) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (ZIRDA, zirda_owner, ZoneKind::Battlefield),
        (BALLISTA, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: u32::from(oracle == BALLISTA),
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([163; 16]),
        [163; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

#[test]
fn zirda_printed_discount_activator_scope_survives_recipient_roots() {
    for owner in [A, B] {
        let (mut game, mut id) = fixture(owner);
        tap_mana(&mut game, &mut id, A, PLAINS, 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "zirda", "two-mana");
            let mut branch = root(&game, viewer).expect("recipient root");
            let ballista = object_in(&branch, None, ZoneKind::Battlefield, BALLISTA);
            let mut branch_id = 7000 + u64::from(owner.0) * 100 + u64::from(viewer.0) * 10;
            let outcome = submit(
                &mut branch,
                &mut branch_id,
                A,
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source: ballista,
                        ability_ordinal: 1,
                    },
                },
            );
            if owner == A {
                finish_payment(&mut branch, &mut branch_id, outcome);
                resolve(&mut branch, &mut branch_id);
                let flow = branch.state().active_flow_context().unwrap();
                let object = flow.objects().find(|(id, _)| *id == ballista).unwrap().1;
                assert_eq!(
                    object
                        .counters
                        .values()
                        .map(|value| value.get())
                        .sum::<i64>(),
                    2
                );
            } else {
                assert!(
                    matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                    "opponent's Zirda cannot fund A's four-mana ability: {outcome:?}"
                );
            }
        }
    }
}
