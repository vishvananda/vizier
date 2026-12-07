//! Exact paid and ordinary branches and recipient-rebuilt exile deadlines.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    Duration, GameInt, ModeId, PhaseKind, PriorityState, StepKind, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RAID: &str = "62f4a2db-6d7c-487b-be37-22f06c1e779e";
const ATTACKER: &str = "29ef90ac-2396-4488-970d-d440297ba5ee";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn advance(game: &mut MagicEngine, id: &mut u64, ready: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..100 {
        if ready(game) {
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let player = flow.flow().turn.player.active().expect("regular turn");
        let defender = if player == A { B } else { A };
        let outcome = if !matches!(flow.flow().priority, PriorityState::Window { .. })
            && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
        {
            submit(
                game,
                id,
                player,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender,
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else {
            pass(game, id)
        };
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("requested turn or step not reached")
}

fn after_combat() -> MagicEngine {
    let face: serde_json::Value = serde_json::from_str(include_str!(
        "../../../vizier-content-magic-compiler/src/testdata/monastery-raid-v240.json"
    ))
    .unwrap();
    let raw = serde_json::to_string(&face["source"]).unwrap();
    let printed = vizier_content_magic_compiler::decode_scryfall_json_line(&raw).unwrap();
    assert_eq!(printed.oracle_id, RAID);
    let source = format!(
        "{}\n{}",
        serde_json::to_string(&printed).unwrap(),
        include_str!("monastery-sources.jsonl")
    );
    let pack = wire_pack(&source);
    let rows = [
        (RAID, A, ZoneKind::Hand),
        (ATTACKER, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ]
    .into_iter()
    .chain(
        [A, B]
            .into_iter()
            .flat_map(|p| std::iter::repeat_n((ISLAND, p, ZoneKind::Library), 10)),
    );
    let cards = rows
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
        MatchId([216; 16]),
        [216; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    advance(&mut game, &mut id, |game| {
        game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
    });
    let attacker = object_in(&game, None, ZoneKind::Battlefield, ATTACKER);
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(&mut game, &mut id, |game| {
        game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareBlockers)
    });
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            B,
            MagicCommand::DeclareBlockers { blocks: vec![] }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(&mut game, &mut id, |game| {
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PostcombatMain
    });
    assert_eq!(game.state().root_instance().players[&B].life.get(), 19);
    game
}

fn permissions(game: &MagicEngine) -> usize {
    game.state()
        .active_effects()
        .filter(|(_, e)| {
            matches!(&e.duration,
        Duration::UntilNextStep { player, step: StepKind::Cleanup, .. } if *player==A)
        })
        .count()
}

#[test]
fn printed_monastery_raid_preserves_paid_count_and_expiry_from_both_roots() {
    let live = after_combat();
    for viewer in [A, B] {
        for (x, expected) in [(None, 2), (Some(0), 0), (Some(1), 1)] {
            let mut game = root(&live, viewer).expect("postcombat recipient root");
            let mut id = 1000;
            tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
            tap_mana(&mut game, &mut id, A, ISLAND, 2);
            let object = object_in(&game, Some(A), ZoneKind::Hand, RAID);
            let MagicOutcome::SuspendedModes(mode) =
                submit(&mut game, &mut id, A, MagicCommand::CastSpell { object })
            else {
                panic!("both printed costs must be offered after Assassin damage")
            };
            let branch = mode
                .choose_one(ModeId(if x.is_some() { 2 } else { 1 }))
                .expect("paid and printed cost offers");
            let mut outcome = submit(&mut game, &mut id, A, branch);
            if let Some(x) = x {
                let MagicOutcome::SuspendedVariables(variable) = outcome else {
                    panic!("paid branch requires X")
                };
                assert!(
                    variable.choose_x(GameInt::new(3)).is_none(),
                    "unfunded X is not offered"
                );
                let choice = variable
                    .choose_x(GameInt::new(x))
                    .expect("valid announced X");
                outcome = submit(&mut game, &mut id, A, choice);
            }
            finish_payment(&mut game, &mut id, outcome);
            resolve(&mut game, &mut id);
            assert_eq!(permissions(&game), expected);
            object_in(&game, Some(A), ZoneKind::Graveyard, RAID);
            let turn = game.state().active_flow_context().unwrap().flow().turn.turn;
            let mut resumed = root(&game, viewer).expect("post-resolution recipient root");
            assert_eq!(permissions(&resumed), expected);
            advance(&mut resumed, &mut id, |e| {
                let state = &e.state().active_flow_context().unwrap().flow().turn;
                state.turn > turn
                    && state.player.active() == Some(A)
                    && state.phase == PhaseKind::PrecombatMain
            });
            assert_eq!(
                permissions(&resumed),
                expected,
                "retain through the controller's next main phase"
            );
            let turn = resumed
                .state()
                .active_flow_context()
                .unwrap()
                .flow()
                .turn
                .turn;
            advance(&mut resumed, &mut id, |e| {
                let state = &e.state().active_flow_context().unwrap().flow().turn;
                state.turn > turn
                    && state.player.active() == Some(B)
                    && state.phase == PhaseKind::PrecombatMain
            });
            assert_eq!(
                permissions(&resumed),
                0,
                "retire at the controller's next cleanup"
            );
        }
    }
}
