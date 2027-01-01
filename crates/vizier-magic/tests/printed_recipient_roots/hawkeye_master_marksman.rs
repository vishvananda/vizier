//! Tapping to attack opens a payment before any modal targets exist.
use crate::common::{issued, pass, region};
use crate::knight::{object_in, resolve};
use crate::repeated_mana::{
    A, B, BEAR, both, check_prompt, chooser, committed, life, modes, pay_twice, position,
    resolve_both, resume,
};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, Target, TargetSelection};

const SOURCE: &str = include_str!("hawkeye_master_marksman.jsonl");
const HAWKEYE: &str = "6b59bb1f-f2d4-4d47-bd57-23927d588381";

const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn attacking() -> MagicEngine {
    let (mut game, mut id) = position(
        SOURCE,
        &[
            (HAWKEYE, A, ZoneKind::Battlefield),
            (BEAR, B, ZoneKind::Battlefield),
            (BEAR, A, ZoneKind::Hand),
            (FOREST, A, ZoneKind::Hand),
        ],
        4,
    );
    while game.state().active_flow_context().unwrap().flow().turn.step
        != Some(StepKind::DeclareAttackers)
    {
        committed(&pass(&mut game, &mut id));
    }
    let attacker = object_in(&game, None, ZoneKind::Battlefield, HAWKEYE);
    committed(&issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::DeclareAttackers {
            attackers: vec![attacker],
            attacker_defenders: Vec::new(),
            defender: B,
            bands: Vec::new(),
        },
    ));
    pay_twice(&mut game, &mut id);
    game
}

#[test]
fn attacking_pays_for_two_distinct_targeted_modes() {
    let mut game = attacking();
    check_prompt(&game);
    modes(&mut game, &[2, 1]);
    let mut copy = chooser(&game);
    for engine in [&mut copy, &mut game] {
        let decision = engine.pending_target_decision().unwrap();
        assert_eq!(decision.groups.len(), 2);
        let victim = object_in(engine, None, ZoneKind::Battlefield, BEAR);
        let groups = decision
            .groups
            .iter()
            .zip([Target::Object(victim), Target::Player(B)])
            .map(|(group, target)| {
                assert!(group.legal_targets.contains(&target));
                TargetSelection {
                    group_id: group.id,
                    targets: vec![target],
                    divisions: Vec::new(),
                }
            })
            .collect();
        committed(&resume(
            engine,
            &MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups,
            },
        ));
    }
    resolve_both(&game, (20, 18));
    resolve(&mut game, &mut 1_000);
    assert_eq!(life(&game, B), 18);
    both(&game);
}

#[test]
fn damage_precedes_private_discard_without_repeating_on_resume() {
    let mut game = attacking();
    modes(&mut game, &[2, 3]);
    let target = game.pending_target_decision().unwrap();
    committed(&resume(
        &mut game,
        &target.choose_single(Target::Player(B)).unwrap(),
    ));
    both(&game);
    let mut id = 950;
    committed(&pass(&mut game, &mut id));
    let outcome = pass(&mut game, &mut id);
    assert!(
        game.pending_object_choice_decision().is_some(),
        "{outcome:?}"
    );
    assert_eq!(life(&game, B), 18);
    let mut copy = chooser(&game);
    for engine in [&mut copy, &mut game] {
        let before = region(engine, A, ZoneKind::Library).len();
        let card = object_in(engine, Some(A), ZoneKind::Hand, FOREST);
        let pending = engine.pending_object_choice_decision().unwrap();
        committed(&resume(engine, &pending.choose(card).unwrap()));
        assert_eq!(region(engine, A, ZoneKind::Library).len() + 1, before);
        object_in(engine, Some(A), ZoneKind::Graveyard, FOREST);
        assert_eq!(life(engine, B), 18);
        both(engine);
    }
}
