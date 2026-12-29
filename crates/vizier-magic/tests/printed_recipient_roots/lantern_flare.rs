//! Printed Lantern Flare's normal and cleave amounts across recipient roots.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{
    CastMethod, ModeId, ObjectRole, PhaseKind, RuleTag, VariableId, ZoneKind,
};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

pub(crate) const A: PlayerId = PlayerId(1);
pub(crate) const B: PlayerId = PlayerId(2);
pub(crate) const FLARE: &str = "06a1c404-d76f-4206-8740-7ad7488fac33";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
pub(crate) const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
pub(crate) const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
pub(crate) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

pub(crate) fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("lantern_flare_sources.jsonl"));
    let mut rows = vec![
        (FLARE, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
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
    let mut game = MagicEngine::new_puzzle(
        MatchId([159; 16]),
        [159; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

pub(crate) fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Lantern Flare", stage);
    }
}

pub(crate) fn life(game: &MagicEngine) -> i64 {
    game.state().root_instance().players[&A].life.get()
}

pub(crate) fn marked(game: &MagicEngine) -> i64 {
    let target = object_in(game, None, ZoneKind::Battlefield, GIANT);
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == target).unwrap().1;
    let ObjectRole::Permanent(permanent) = &object.role else {
        panic!("target permanent")
    };
    permanent.damage.marked.get()
}

fn assert_cast_provenance(game: &MagicEngine, cleave: bool) {
    let object = object_in(game, None, ZoneKind::Stack, FLARE);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("printed Lantern Flare on stack")
    };
    assert_eq!(
        spell.cast_via,
        if cleave {
            CastMethod::Alternative(RuleTag(702_148))
        } else {
            CastMethod::Normal
        }
    );
    assert_eq!(spell.choices.modes, [ModeId(if cleave { 2 } else { 1 })]);
    assert_eq!(
        spell.choices.variables.get(&VariableId(0)).map(|x| x.get()),
        cleave.then_some(1)
    );
    assert_eq!(
        spell
            .payment
            .payments
            .iter()
            .map(|p| p.amount.get())
            .sum::<i64>(),
        if cleave { 3 } else { 2 }
    );
}

fn announce(game: &mut MagicEngine, id: &mut u64, cleave: bool) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, FLARE);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    for _ in 0..5 {
        views(game, "announcement continuation");
        match outcome {
            MagicOutcome::SuspendedModes(_) => {
                *game = root(game, A).expect("mode authority root");
                let decision = game.pending_mode_decision().expect("restored mode");
                *id = game.pending_command_id().unwrap().0;
                outcome = issued(
                    game,
                    id,
                    A,
                    &MagicCommand::ChooseModes {
                        decision_id: decision.id,
                        decision_revision: decision.expected_revision,
                        modes: vec![ModeId(if cleave { 2 } else { 1 })],
                    },
                );
            }
            MagicOutcome::SuspendedVariables(_) => {
                assert!(cleave, "normal cost does not announce X");
                *game = root(game, A).expect("variable authority root");
                let decision = game.pending_variable_decision().expect("restored X");
                *id = game.pending_command_id().unwrap().0;
                outcome = issued(game, id, A, &decision.choose_x(1_i64.into()).unwrap());
            }
            MagicOutcome::Suspended(_) => {
                *game = root(game, A).expect("target authority root");
                let decision = game.pending_target_decision().expect("restored target");
                let target = object_in(game, None, ZoneKind::Battlefield, GIANT);
                *id = game.pending_command_id().unwrap().0;
                outcome = issued(
                    game,
                    id,
                    A,
                    &decision.choose_single(Target::Object(target)).unwrap(),
                );
            }
            MagicOutcome::SuspendedPayment(_) => {
                *game = root(game, A).expect("payment authority root");
                let payment = game.pending_payment().expect("restored payment");
                *id = game.pending_command_id().unwrap().0;
                outcome = issued_payment(game, &payment, ClientCommandId(*id));
                if matches!(outcome, MagicOutcome::Committed(_)) {
                    *id += 1;
                }
            }
            MagicOutcome::Committed(_) => return,
            other => panic!("announcement: {other:?}"),
        }
    }
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "announcement: {outcome:?}"
    );
}

#[test]
fn printed_lantern_flare_normal_and_cleave_survive_recipient_roots() {
    for cleave in [false, true] {
        let (mut initial, mut id) = fixture();
        tap_mana(&mut initial, &mut id, A, PLAINS, 1);
        tap_mana(
            &mut initial,
            &mut id,
            A,
            MOUNTAIN,
            if cleave { 2 } else { 1 },
        );
        views(&initial, "before announcement");
        for viewer in [A, B] {
            let mut cast = root(&initial, viewer).expect("precast independent root");
            let mut next = 1000 + u64::from(viewer.0) * 100;
            announce(&mut cast, &mut next, cleave);
            assert_cast_provenance(&cast, cleave);
            views(&cast, "paid spell on stack");
            for stack_viewer in [A, B] {
                let mut resolve = root(&cast, stack_viewer).expect("stack independent root");
                assert_cast_provenance(&resolve, cleave);
                let mut resolve_id = 3000 + u64::from(stack_viewer.0) * 100;
                for _ in 0..2 {
                    assert!(matches!(
                        pass(&mut resolve, &mut resolve_id),
                        MagicOutcome::Committed(_)
                    ));
                }
                let amount = if cleave { 1 } else { 2 };
                assert_eq!(marked(&resolve), amount);
                assert_eq!(life(&resolve), 20 + amount);
                object_in(&resolve, Some(A), ZoneKind::Graveyard, FLARE);
                views(&resolve, "resolved damage and life gain");
                for observer in [A, B] {
                    let final_root = root(&resolve, observer).expect("result independent root");
                    assert_eq!(marked(&final_root), amount);
                    assert_eq!(life(&final_root), 20 + amount);
                }
            }
        }
    }
}
