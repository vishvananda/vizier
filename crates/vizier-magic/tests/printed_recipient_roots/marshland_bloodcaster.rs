//! A one-shot alternative cost in the announcement and payment of a printed spell.
use crate::common::{issued, issued_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CASTER: &str = "5ecf35b1-0bfd-4c60-a791-5a3b918dd630";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MACHETE: &str = "394fae8f-3757-4e08-b97c-5d7c451f4e72";
const PRINTED: ModeId = ModeId(701_591);
const LIFE: ModeId = ModeId(701_594);

fn life(game: &MagicEngine) -> i64 {
    game.state()
        .active_instance()
        .players
        .get(&A)
        .unwrap()
        .life
        .get()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "next spell life offer", stage);
    }
}

fn fixture(starting_life: i64) -> MagicEngine {
    let pack = wire_pack(include_str!("marshland_bloodcaster.jsonl"));
    let cards = [
        (CASTER, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (CRAB, A, ZoneKind::Hand),
        (MACHETE, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
    ]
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
        MatchId([102; 16]),
        [102; 32],
        pack,
        &PuzzleSetup {
            life: [starting_life, 20],
            cards,
        },
    )
    .unwrap()
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_payment().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    *id = game.pending_command_id().unwrap().0;
    let paid = issued_payment(game, &pending, ClientCommandId(*id));
    assert!(matches!(paid, MagicOutcome::Committed(_)), "{paid:?}");
    *id += 1;
}

fn resolve(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..2 {
        let outcome = pass(game, id);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    let before = life(game);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, CASTER),
            ability_ordinal: 1,
        },
    };
    let outcome = issued(game, id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    views(game, "activation payment");
    pay(game, id);
    views(game, "activated ability on the stack");
    resolve(game, id);
    assert_eq!(life(game), before);
    views(game, "awaiting a cast");
}

fn cast(game: &MagicEngine, oracle: &str) -> MagicCommand {
    MagicCommand::CastSpell {
        object: object_in(game, Some(A), ZoneKind::Hand, oracle),
    }
}

fn begin(game: &mut MagicEngine, id: &mut u64, oracle: &str) {
    let command = cast(game, oracle);
    let outcome = issued(game, id, A, &command);
    let MagicOutcome::SuspendedModes(decision) = outcome else {
        panic!("expected the cost election, got {outcome:?}");
    };
    assert_eq!((decision.player, decision.authority), (A, A));
    assert_eq!(decision.modes, [PRINTED, LIFE]);
    assert!(decision.choose_modes(vec![PRINTED, LIFE]).is_none());
    assert!(decision.choose_modes(vec![ModeId(701_600)]).is_none());
    views(game, "private cost election");
}

fn choose(game: &mut MagicEngine, id: &mut u64, mode: ModeId) {
    let decision = game.pending_mode_decision().unwrap();
    assert_eq!(decision.modes, [PRINTED, LIFE]);
    let command = decision.choose_modes(vec![mode]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    views(game, "announced cost");
}

fn cannot_cast(game: &MagicEngine, id: u64, oracle: &str) {
    let mut copy = game.clone();
    let before = copy.state().canonical_hash();
    let mut next = id;
    let result = submit(&mut copy, &mut next, A, cast(game, oracle));
    assert!(
        matches!(result, MagicOutcome::Rejected(CommandRejection::CannotPay)),
        "{result:?}"
    );
    assert_eq!(copy.state().canonical_hash(), before);
}

#[test]
fn both_recipients_rebuild_the_offer_and_continue_the_issued_cast() {
    let mut game = fixture(20);
    let mut id = 1;
    views(&game, "initial");
    activate(&mut game, &mut id);
    for viewer in [A, B] {
        // Start from each seat's decoded information and fixture hypotheses.
        // While the cast is private, only A can recover the cursor.
        let mut copy = root(&game, viewer).unwrap();
        let mut next = id;
        begin(&mut copy, &mut next, CRAB);
        let mut restored = root(&copy, A).unwrap();
        assert!(matches!(
            root(&copy, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        choose(&mut restored, &mut next, LIFE);
        let mut payer = root(&restored, A).unwrap();
        assert!(matches!(
            root(&restored, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        pay(&mut payer, &mut next);
        assert_eq!(life(&payer), 16);
        views(&payer, "spell on the stack");
        resolve(&mut payer, &mut next);
        object_in(&payer, None, ZoneKind::Battlefield, CRAB);
        cannot_cast(&payer, next, BEAR);
        views(&payer, "resolved");
    }
}

#[test]
fn bad_mode_and_wrong_life_amount_leave_the_offer_intact() {
    let mut game = fixture(20);
    let mut id = 1;
    activate(&mut game, &mut id);
    begin(&mut game, &mut id, CRAB);
    assert!(matches!(
        root_with_graph(&game, A, |graph| {
            graph.pending_modes.as_mut().unwrap().modes[1] = ModeId(701_600);
        }),
        Err(SimulationError::InvalidObservation)
    ));
    choose(&mut game, &mut id, LIFE);
    let payment = game.pending_payment().unwrap();
    for wrong in [3, 5] {
        let mut trial = game.clone();
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                phyrexian_life: wrong,
                ..PaymentSelection::default()
            }),
        };
        let mut next = id;
        let denied = submit(&mut trial, &mut next, A, command);
        assert!(matches!(
            denied,
            MagicOutcome::Rejected(CommandRejection::CannotPay)
        ));
        assert_eq!(trial.state(), game.state());
        assert_eq!(trial.pending_payment(), Some(payment.clone()));
    }
    pay(&mut game, &mut id);
    assert_eq!(life(&game), 16);
}

#[test]
fn canceling_payment_preserves_the_offer_and_exact_life_is_payable() {
    let mut game = fixture(4);
    let mut id = 1;
    activate(&mut game, &mut id);
    begin(&mut game, &mut id, CRAB);
    choose(&mut game, &mut id, LIFE);
    let payment = game.pending_payment().unwrap();
    let command = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Cancel,
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &command),
        MagicOutcome::DecisionAborted
    ));
    id += 1;
    assert_eq!(life(&game), 4);
    views(&game, "cancelled payment");
    begin(&mut game, &mut id, CRAB);
    choose(&mut game, &mut id, LIFE);
    pay(&mut game, &mut id);
    assert_eq!(life(&game), 0);
}

#[test]
fn ordinary_mana_uses_the_next_cast_and_life_has_a_hard_limit() {
    let mut game = fixture(20);
    let mut id = 1;
    activate(&mut game, &mut id);
    begin(&mut game, &mut id, MACHETE);
    choose(&mut game, &mut id, PRINTED);
    pay(&mut game, &mut id);
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        assert_eq!(life(&copy), 20);
        object_in(&copy, None, ZoneKind::Battlefield, MACHETE);
        cannot_cast(&copy, id, CRAB);
    }

    let mut poor = fixture(3);
    let mut next = 1;
    activate(&mut poor, &mut next);
    cannot_cast(&poor, next, CRAB);
    begin(&mut poor, &mut next, BEAR);
    choose(&mut poor, &mut next, LIFE);
    pay(&mut poor, &mut next);
    assert_eq!(life(&poor), 1);
}
