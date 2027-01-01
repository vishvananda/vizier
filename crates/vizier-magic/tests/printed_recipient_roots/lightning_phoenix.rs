//! A graveyard source checks each opponent at the end step and on resolution.
use crate::common::{
    advance_quietly, finish_payment, issued, issued_payment, pass, submit, wire_pack,
};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PHOENIX: &str = "e4e0e23b-f172-4e1c-99d0-bb6f66afbc1c";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("lightning_phoenix.jsonl"));
    let mut rows = vec![(PHOENIX, A, ZoneKind::Graveyard)];
    rows.extend([(SHOCK, A, ZoneKind::Hand); 2]);
    rows.extend([(MOUNTAIN, A, ZoneKind::Battlefield); 3]);
    for player in [A, B] {
        rows.extend([(MOUNTAIN, player, ZoneKind::Library); 3]);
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
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn shock(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SHOCK);
    let cast = MagicCommand::CastSpell { object };
    let MagicOutcome::Suspended(targets) = issued(game, id, A, &cast) else {
        panic!("expected a damage target")
    };
    let command = targets.choose_single(Target::Player(player)).unwrap();
    let outcome = submit(game, id, A, command);
    finish_payment(game, id, outcome);
    resolve(game, id);
}

fn advance_to_second_main(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..32 {
        let context = game.state().active_flow_context().unwrap();
        if context.flow().turn.phase == PhaseKind::PostcombatMain {
            return;
        }
        let outcome = advance_quietly(game, id);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("second main phase never began");
}

fn enter_end_step(game: &mut MagicEngine, id: &mut u64, triggers: usize) {
    resolve(game, id);
    let context = game.state().active_flow_context().unwrap();
    assert_eq!(context.flow().turn.step, Some(StepKind::End));
    let stack = context.location(ZoneKind::Stack, None).unwrap();
    assert_eq!(context.objects_in(stack).unwrap().len(), triggers);
    object_in(game, Some(A), ZoneKind::Graveyard, PHOENIX);
}

fn offer(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected the resolving trigger's payment, got {outcome:?}")
    };
    assert_eq!(payment.player, A);
    assert_eq!(payment.authority, A);
}

fn pay(game: &mut MagicEngine) {
    let source = object_in(game, Some(A), ZoneKind::Graveyard, PHOENIX);
    let payment = game.pending_payment().unwrap();
    let id = game.pending_command_id().unwrap();
    let outcome = issued_payment(game, &payment, id);
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    assert!(game.pending_payment().is_none());
    let returned = object_in(game, None, ZoneKind::Battlefield, PHOENIX);
    assert_ne!(returned, source);
    let card = game.current_characteristics(returned).unwrap();
    assert_eq!(card.controller, Some(A));
    assert_eq!(card.power.unwrap().get(), 2);
}

#[test]
fn two_sources_restore_the_trigger_and_its_red_payment() {
    let mut game = fixture();
    let mut id = 1;
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Graveyard, PHOENIX);
    }
    shock(&mut game, &mut id, B);
    shock(&mut game, &mut id, B);
    advance_to_second_main(&mut game, &mut id);

    // Each independent root must reconstruct the turn's damage before the
    // end step. A second pair starts with the trigger already on the stack.
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 200;
        enter_end_step(&mut copy, &mut next, 1);
        offer(&mut copy, &mut next);
        pay(&mut copy);
    }
    enter_end_step(&mut game, &mut id, 1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 300;
        offer(&mut copy, &mut next);
        pay(&mut copy);
    }
    offer(&mut game, &mut id);
    let mut payer = root(&game, A).unwrap();
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    pay(&mut payer);
    pay(&mut game);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, None, ZoneKind::Battlefield, PHOENIX);
    }
}

#[test]
fn damage_to_the_controller_does_not_complete_an_opponents_total() {
    let mut game = fixture();
    let mut id = 1;
    shock(&mut game, &mut id, A);
    shock(&mut game, &mut id, B);
    advance_to_second_main(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 400;
        enter_end_step(&mut copy, &mut next, 0);
    }
    enter_end_step(&mut game, &mut id, 0);
}
