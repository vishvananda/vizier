//! Printed Descend thresholds and blocker-limit legality across recipient roots.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AKAWALLI: &str = "0679dcef-e1c3-4739-a769-18a4ffdcfde7";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn advance(game: &mut MagicEngine, id: &mut u64, desired: StepKind) {
    for _ in 0..40 {
        if game.state().active_flow_context().unwrap().flow().turn.step == Some(desired) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat step not reached");
}

fn fixture(graveyard_count: usize) -> MagicEngine {
    let pack = wire_pack(include_str!("akawalli-sources.jsonl"));
    let mut rows = vec![
        (AKAWALLI, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (PLAINS, A, ZoneKind::Graveyard),
        graveyard_count,
    ));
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
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([166; 16]),
        [166; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn printed_akawalli_seven_eight_and_blocker_limit_survive_recipient_roots() {
    for count in [7, 8] {
        let mut game = fixture(count);
        let mut id = 1;
        advance(&mut game, &mut id, StepKind::DeclareAttackers);
        let attacker = object_in(&game, None, ZoneKind::Battlefield, AKAWALLI);
        assert_eq!(
            game.current_characteristics(attacker)
                .unwrap()
                .power
                .unwrap()
                .get(),
            if count == 7 { 5 } else { 7 }
        );
        assert!(matches!(
            submit(
                &mut game,
                &mut id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers: vec![attacker],
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![]
                }
            ),
            MagicOutcome::Committed(_)
        ));
        advance(&mut game, &mut id, StepKind::DeclareBlockers);
        for viewer in [None, Some(A), Some(B)] {
            let base = if let Some(player) = viewer {
                view_roundtrip_and_root(&game, player, "Akawalli", "before blockers");
                root(&game, player).expect("independent blocker root")
            } else {
                game.clone()
            };
            for number in 0..=2 {
                let mut branch = base.clone();
                let mut action_id =
                    1000 + viewer.map_or(0, |player| u64::from(player.0)) * 10 + number;
                let attacker = object_in(&branch, None, ZoneKind::Battlefield, AKAWALLI);
                let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
                let giant = object_in(&branch, None, ZoneKind::Battlefield, GIANT);
                let blocks = [bear, giant]
                    .into_iter()
                    .take(usize::try_from(number).expect("bounded candidate count"))
                    .map(|blocker| BlockAssignment { blocker, attacker })
                    .collect();
                let result = submit(
                    &mut branch,
                    &mut action_id,
                    B,
                    MagicCommand::DeclareBlockers { blocks },
                );
                if count == 8 && number == 2 {
                    assert!(
                        matches!(
                            result,
                            MagicOutcome::Rejected(CommandRejection::IllegalBlocker)
                        ),
                        "{result:?}"
                    );
                } else {
                    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
                }
            }
        }
    }
}
