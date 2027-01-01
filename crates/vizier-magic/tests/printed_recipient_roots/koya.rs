//! A delayed ability can offer a payment even when no card remains to return.
use crate::common::{
    advance_quietly, finish_payment, issued, issued_payment, pass, submit, wire_pack,
};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{EffectKind, ObjectRole, PhaseKind, StepKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, SimulationError, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const KOYA: &str = "e7cd87d4-028c-49d9-9416-69f57e7dfec5";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const BLINK: &str = "6879f5ce-7a1b-4606-bad1-885779b0d456";
const PULL: &str = "2903bd66-6948-445b-a18a-12e2ce1a86c3";
const CREMATE: &str = "c6a2e410-b182-48d1-aeb2-bc8de27e9cd2";

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("koya.jsonl"));
    let mut rows = vec![
        (KOYA, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (BLINK, A, ZoneKind::Hand),
        (PULL, A, ZoneKind::Hand),
        (CREMATE, A, ZoneKind::Hand),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
    ];
    for land in [PLAINS, SWAMP] {
        rows.extend(std::iter::repeat_n((land, A, ZoneKind::Battlefield), 4));
    }
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, owner, ZoneKind::Library), 4));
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
        MatchId([127; 16]),
        [127; 32],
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
    {
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

#[track_caller]
fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn stack_len(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn until_end(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..48 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player && turn.step == Some(StepKind::End) {
            return;
        }
        committed(&advance_quietly(game, id));
    }
    panic!("end step missing")
}

fn cast() -> (MagicEngine, u64) {
    let (mut game, mut id) = setup();
    for viewer in [A, B] {
        root(&game, viewer).expect("initial root");
    }
    tap_mana(&mut game, &mut id, A, PLAINS, 3);
    let object = object_in(&game, Some(A), ZoneKind::Hand, KOYA);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    (game, id)
}

fn choose(game: &mut MagicEngine, id: &mut u64, target: bool) {
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Suspended(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    let pending = game.pending_target_decision().expect("entry target");
    assert_eq!(pending.authority, A);
    assert_eq!(pending.groups.len(), 1);
    let group = &pending.groups[0];
    assert_eq!((group.minimum, group.maximum), (0, 1));
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let koya = object_in(game, None, ZoneKind::Battlefield, KOYA);
    assert_eq!(group.legal_targets, [Target::Object(bear)]);
    let select = |targets| MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets,
            divisions: vec![],
        }],
    };
    *id = game.pending_command_id().unwrap().0;
    let before = game.state().canonical_hash();
    let mut rejected = game.clone();
    assert!(matches!(
        submit(&mut rejected, id, A, select(vec![Target::Object(koya)])),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state().canonical_hash(), before);
    let command = select(target.then_some(Target::Object(bear)).into_iter().collect());
    let mut chooser = root(game, A).expect("entry target root");
    let choice = chooser.pending_target_decision().unwrap();
    assert_eq!(choice.authority, A);
    let local = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(choice.groups[0].legal_targets, [Target::Object(local)]);
    let answer = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: target
                .then_some(Target::Object(local))
                .into_iter()
                .collect(),
            divisions: vec![],
        }],
    };
    let mut local_id = chooser.pending_command_id().unwrap().0;
    committed(&issued(&mut chooser, &mut local_id, A, &answer));
    assert_eq!(stack_len(&chooser), 1);
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    committed(&issued(game, id, A, &command));
}

fn ask(game: &mut MagicEngine, id: &mut u64) {
    assert_eq!(stack_len(game), 1);
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let payment = game.pending_payment().expect("delayed payment");
    assert_eq!((payment.player, payment.authority), (A, A));
    assert!(matches!(
        root_with_graph(game, A, |graph| {
            let payment = graph.pending_payment.as_mut().unwrap();
            assert!(payment.instruction_payment);
            payment.decision_player = B;
        }),
        Err(SimulationError::InvalidObservation)
    ));
    assert!(matches!(
        root_with_graph(game, B, |graph| {
            assert!(graph.pending && graph.pending_payment.is_none());
            assert_eq!(graph.decision_control.unwrap().authority, A);
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
}

fn finish(game: &mut MagicEngine, pay: bool, zone: ZoneKind) {
    let payment = game.pending_payment().unwrap();
    assert_eq!(payment.authority, A);
    let command_id = game.pending_command_id().unwrap();
    let outcome = if pay {
        issued_payment(game, &payment, command_id)
    } else {
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        };
        let mut id = command_id.0;
        issued(game, &mut id, A, &command)
    };
    committed(&outcome);
    assert!(game.open_decision().is_none());
    assert_eq!(stack_len(game), 0);
    let bear = object_in(game, None, zone, BEAR);
    if zone == ZoneKind::Battlefield {
        let context = game.state().active_flow_context().unwrap();
        assert!(context.objects().any(|(id, row)| {
            id == bear
                && matches!(&row.role, ObjectRole::Permanent(p)
                if p.base_controller == B && !p.tapped)
        }));
    }
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("settled root");
        object_in(&copy, None, zone, BEAR);
    }
}

#[test]
fn delayed_payment_survives_departure_and_rejects_duplicate_receipts() {
    let (cast, _) = cast();
    for viewer in [A, B] {
        let mut game = root(&cast, viewer).expect("cast root");
        let mut id = 100;
        choose(&mut game, &mut id, true);
        resolve(&mut game, &mut id);
        object_in(&game, None, ZoneKind::Exile, BEAR);
        tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
        let source = object_in(&game, None, ZoneKind::Battlefield, KOYA);
        cast_target(&mut game, &mut id, A, SHOCK, source);
        resolve(&mut game, &mut id);
        object_in(&game, Some(A), ZoneKind::Graveyard, KOYA);
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let registration = graph
                    .effects
                    .iter_mut()
                    .find(|effect| matches!(&effect.kind, EffectKind::DelayedTrigger(_)))
                    .unwrap();
                assert_eq!(registration.captured.len(), 1);
                registration.captured.push(registration.captured[0].clone());
            })
            .is_err()
        );
        let mut game = root(&game, viewer).expect("registered trigger with departed source");
        until_end(&mut game, &mut id, A);
        let mut game = root(&game, viewer).expect("delayed trigger on stack");
        ask(&mut game, &mut id);
        let mut payer = root(&game, A).expect("payment continuation");
        finish(&mut payer, true, ZoneKind::Exile);
        let mut decline = root(&game, A).expect("decline continuation");
        finish(&mut decline, false, ZoneKind::Battlefield);
        id = game.pending_command_id().unwrap().0 + 1;
        finish(&mut game, true, ZoneKind::Exile);
        until_end(&mut game, &mut id, B);
        assert_eq!(stack_len(&game), 0);
        object_in(&game, None, ZoneKind::Exile, BEAR);
    }
}

#[test]
fn empty_group_still_offers_payment_but_an_illegal_target_does_not() {
    let (mut omitted, mut id) = cast();
    let mut removed = omitted.clone();
    let mut second = id;
    choose(&mut omitted, &mut id, false);
    resolve(&mut omitted, &mut id);
    for viewer in [A, B] {
        let mut game = root(&omitted, viewer).expect("empty receipt");
        until_end(&mut game, &mut id, A);
        ask(&mut game, &mut id);
        finish(&mut game, true, ZoneKind::Battlefield);
    }
    choose(&mut removed, &mut second, true);
    tap_mana(&mut removed, &mut second, A, MOUNTAIN, 1);
    let bear = object_in(&removed, None, ZoneKind::Battlefield, BEAR);
    cast_target(&mut removed, &mut second, A, SHOCK, bear);
    resolve(&mut removed, &mut second);
    resolve(&mut removed, &mut second);
    for viewer in [A, B] {
        let mut game = root(&removed, viewer).expect("all targets illegal");
        until_end(&mut game, &mut second, A);
        assert_eq!(stack_len(&game), 0);
        object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
    }
}

#[test]
fn return_ignores_a_second_exile_of_the_same_card() {
    let (mut game, mut id) = cast();
    choose(&mut game, &mut id, true);
    resolve(&mut game, &mut id);
    let exiled = object_in(&game, None, ZoneKind::Exile, BEAR);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    cast_target(&mut game, &mut id, A, PULL, exiled);
    resolve(&mut game, &mut id);
    let grave = object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
    tap_mana(&mut game, &mut id, A, SWAMP, 1);
    cast_target(&mut game, &mut id, A, CREMATE, grave);
    resolve(&mut game, &mut id);
    assert_ne!(object_in(&game, None, ZoneKind::Exile, BEAR), exiled);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("second exile");
        until_end(&mut copy, &mut id, A);
        ask(&mut copy, &mut id);
        finish(&mut copy, false, ZoneKind::Exile);
    }
}

#[test]
fn registration_during_end_step_waits_for_the_following_end_step() {
    // Settle the original entry, including its empty selection, before
    // blinking the permanent during that end step.
    let (mut game, mut id) = cast();
    choose(&mut game, &mut id, false);
    resolve(&mut game, &mut id);
    until_end(&mut game, &mut id, A);
    ask(&mut game, &mut id);
    id = game.pending_command_id().unwrap().0 + 1;
    finish(&mut game, false, ZoneKind::Battlefield);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    let source = object_in(&game, None, ZoneKind::Battlefield, KOYA);
    cast_target(&mut game, &mut id, A, BLINK, source);
    choose(&mut game, &mut id, true);
    resolve(&mut game, &mut id);
    assert_eq!(stack_len(&game), 0);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("late registration");
        object_in(&copy, None, ZoneKind::Exile, BEAR);
        until_end(&mut copy, &mut id, B);
        ask(&mut copy, &mut id);
        finish(&mut copy, false, ZoneKind::Battlefield);
    }
}
