//! Exact printed Ninja combat-damage observation through independently rebuilt roots.
use crate::common::{pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const INFILTRATOR: &str = "354defd2-f63f-4a48-9fd4-2526b3878a84";
const CHANGELING: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn advance_until(engine: &mut MagicEngine, id: &mut u64, desired: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..40 {
        if desired(engine) {
            return;
        }
        let outcome = pass(engine, id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "unexpected pending combat action: {outcome:?}"
        );
    }
    panic!("combat step not reached");
}

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("ninja-sources.jsonl"));
    let mut rows = vec![
        (INFILTRATOR, A, ZoneKind::Battlefield),
        (CHANGELING, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (PLAINS, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Library), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed source"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([119; 16]),
        [119; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[test]
fn printed_ninja_combat_draw_and_nonninja_control_survive_both_roots() {
    let mut game = fixture();
    let mut id = 1;
    advance_until(&mut game, &mut id, |e| {
        e.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
    });
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "ingenious-infiltrator", "before-combat");
        for include_changeling in [false, true] {
            let mut branch = root(&game, viewer).expect("independent precombat root");
            let mut branch_id =
                9000 + u64::from(viewer.0) * 100 + u64::from(include_changeling) * 40;
            let before = region(&branch, A, ZoneKind::Hand).len();
            let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            let mut attackers = vec![bear];
            if include_changeling {
                attackers.push(object_in(&branch, None, ZoneKind::Battlefield, CHANGELING));
            }
            let outcome = submit(
                &mut branch,
                &mut branch_id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers,
                    defender: B,
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "attack: {outcome:?}"
            );
            advance_until(&mut branch, &mut branch_id, |e| {
                e.state().active_flow_context().unwrap().flow().turn.step
                    == Some(StepKind::DeclareBlockers)
            });
            let outcome = submit(
                &mut branch,
                &mut branch_id,
                B,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "blocks: {outcome:?}"
            );
            advance_until(&mut branch, &mut branch_id, |e| {
                e.state().active_flow_context().unwrap().flow().turn.phase
                    == PhaseKind::PostcombatMain
            });
            assert_eq!(
                region(&branch, A, ZoneKind::Hand).len(),
                before + usize::from(include_changeling)
            );
            assert_eq!(
                branch.state().root_instance().players[&B].life.get(),
                if include_changeling { 17 } else { 18 }
            );
            view_roundtrip_and_root(&branch, viewer, "ingenious-infiltrator", "after-combat");
        }
    }
}
