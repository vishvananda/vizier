//! Printed Backup granted attack trigger survives independent reconstruction.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SLINGER: &str = "6ff995f9-080d-4316-8fbe-39bf195db91b";
const ATTACKER: &str = "a322ad80-e64b-4e9a-b542-3a036dc14d28";
const ARTIFACT: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const CREATURE: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FRIENDLY: &str = "e4a6c421-bef1-4360-a2dc-ae9c61d86b2f";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn permanent(engine: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(engine, None, ZoneKind::Battlefield, oracle)
}

fn tapped(engine: &MagicEngine, oracle: &str) -> bool {
    let object = permanent(engine, oracle);
    let ctx = engine.state().active_flow_context().unwrap();
    let (_, state) = ctx.objects().find(|(id, _)| *id == object).unwrap();
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("expected permanent: {oracle}");
    };
    permanent.tapped
}

fn choose_target(engine: &mut MagicEngine, id: &mut u64, choice: ObjectId) {
    let decision = engine
        .pending_target_decision()
        .expect("printed target decision");
    assert_eq!(decision.player, A);
    *id = engine.pending_command_id().expect("target command").0;
    let command = decision
        .choose_single(Target::Object(choice))
        .expect("legal target");
    let outcome = submit(engine, id, A, command);
    finish_payment(engine, id, outcome);
}

fn open_target(engine: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if engine.pending_target_decision().is_some() {
            return;
        }
        let outcome = pass(engine, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "advance to printed target: {outcome:?}"
        );
    }
    panic!("missing printed target decision");
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("bola-sources.jsonl"));
    let mut rows = vec![
        (SLINGER, A, ZoneKind::Hand),
        (ATTACKER, A, ZoneKind::Battlefield),
        (FRIENDLY, A, ZoneKind::Battlefield),
        (ARTIFACT, B, ZoneKind::Battlefield),
        (CREATURE, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Library),
        (PLAINS, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((PLAINS, A, ZoneKind::Battlefield), 4));
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("published printing"),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([115; 16]),
        [115; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..8 {
        if game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .phase
            == PhaseKind::PrecombatMain
        {
            return (game, id);
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance to main: {outcome:?}"
        );
    }
    panic!("missing precombat main phase");
}

#[test]
fn printed_bola_backup_attack_tap_survives_recipient_roots() {
    let (mut game, mut id) = fixture();
    tap_mana(&mut game, &mut id, A, PLAINS, 4);
    let slinger = object_in(&game, Some(A), ZoneKind::Hand, SLINGER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: slinger },
    );
    finish_payment(&mut game, &mut id, outcome);
    open_target(&mut game, &mut id);
    let recipient = permanent(&game, ATTACKER);
    choose_target(&mut game, &mut id, recipient);
    resolve(&mut game, &mut id);
    let state = game.state().active_flow_context().unwrap();
    let (_, recipient_state) = state.objects().find(|(id, _)| *id == recipient).unwrap();
    assert_eq!(
        recipient_state
            .counters
            .values()
            .map(|n| n.get())
            .sum::<i64>(),
        1
    );
    for _ in 0..8 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
        {
            break;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance to attack: {outcome:?}"
        );
    }
    assert_eq!(
        game.state().active_flow_context().unwrap().flow().turn.step,
        Some(StepKind::DeclareAttackers)
    );
    for (viewer, target_name, untouched) in [(A, ARTIFACT, CREATURE), (B, CREATURE, ARTIFACT)] {
        view_roundtrip_and_root(&game, viewer, "bola", "backup-grant-before-attack");
        let mut branch = root(&game, viewer).expect("independent root with Backup grant");
        let mut branch_id = 7000 + u64::from(viewer.0) * 100;
        let attacker = permanent(&branch, ATTACKER);
        let outcome = submit(
            &mut branch,
            &mut branch_id,
            A,
            MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: Vec::new(),
                attacker_defenders: Vec::new(),
            },
        );
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "declare with granted trigger: {outcome:?}"
        );
        open_target(&mut branch, &mut branch_id);
        let friendly = permanent(&branch, FRIENDLY);
        let decision = branch
            .pending_target_decision()
            .expect("inherited tap trigger");
        assert!(decision.choose_single(Target::Object(friendly)).is_none());
        let chosen = permanent(&branch, target_name);
        choose_target(&mut branch, &mut branch_id, chosen);
        resolve(&mut branch, &mut branch_id);
        assert!(tapped(&branch, target_name));
        assert!(!tapped(&branch, untouched));
        assert!(!tapped(&branch, FRIENDLY));
    }
    assert!(!tapped(&game, ARTIFACT) && !tapped(&game, CREATURE) && !tapped(&game, FRIENDLY));
}
