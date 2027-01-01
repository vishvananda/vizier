//! Both casting choices of an instant with a counted counter payment.
use crate::common::{finish_payment, issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{CheckedI64, MatchId, PlayerId};
use vizier_magic_wire::state::{ManaRequirement, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SimulationError, Target,
};

const SOURCE: &str = include_str!("negotiators.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const PROTECT: &str = "7ccd666a-0d56-4fe3-b16b-d035bf2ad420";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (MEMNITE, A, ZoneKind::Hand),
        (PROTECT, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 3));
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
        MatchId([118; 16]),
        [118; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

// The other viewer sees the wait and has no authority to continue it.
fn private_wait(game: &MagicEngine, viewer: PlayerId) {
    let other = root_with_graph(game, viewer, |graph| {
        assert!(graph.pending);
        assert!(graph.pending_payment.is_none());
        assert!(graph.pending_targets.is_none());
    });
    assert!(matches!(other, Err(SimulationError::IncompleteKnowledge)));
}

fn announce(game: &mut MagicEngine, kick: bool) {
    let mut id = 100;
    let object = object_in(game, Some(A), ZoneKind::Hand, MEMNITE);
    let outcome = issued(game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(game, &mut id, outcome);
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));

    let object = object_in(game, Some(B), ZoneKind::Hand, PROTECT);
    assert!(matches!(
        issued(game, &mut id, B, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    private_wait(game, A);
    *game = root(game, B).unwrap();
    let decision = game.pending_target_decision().unwrap();
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert!(decision.choose_single(Target::Object(bear)).is_none());
    let spell = object_in(game, None, ZoneKind::Stack, MEMNITE);
    let choose = decision.choose_single(Target::Object(spell)).unwrap();
    id = game.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(cost) = issued(game, &mut id, B, &choose) else {
        panic!("missing casting payment");
    };
    assert!(cost.kicker_available);
    private_wait(game, A);
    *game = root(game, B).unwrap();
    if kick {
        let cost = game.pending_payment().unwrap();
        let command = MagicCommand::ChoosePayment {
            decision_id: cost.id,
            decision_revision: cost.expected_revision,
            choice: ManaPaymentChoice::Kick,
        };
        id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(game, &mut id, B, &command),
            MagicOutcome::SuspendedPayment(_)
        ));
        private_wait(game, A);
        *game = root(game, B).unwrap();
    }
    let payment = game.pending_payment().unwrap();
    assert_eq!(payment.kicker_available, !kick);
    let command = game.pending_command_id().unwrap();
    issued_payment(game, &payment, command);
}

fn tokens(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects().filter(|(_, state)| state.is_token()).count()
}

fn reach_payment(game: &mut MagicEngine, kick: bool) -> MagicEngine {
    let mut id = 500;
    assert_eq!(tokens(game), 0);
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, &mut id),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert_eq!(tokens(game), usize::from(kick));
    private_wait(game, B);
    let payer = root_with_graph(game, A, |graph| {
        let request = graph.pending_payment.as_ref().unwrap();
        assert!(request.instruction_payment);
        assert_eq!(request.decision_player, A);
        assert_eq!(
            request.remaining,
            [ManaRequirement::Generic(CheckedI64::new(if kick {
                2
            } else {
                1
            }))]
        );
    })
    .unwrap();
    assert!(matches!(
        root_with_graph(game, A, |graph| {
            graph.pending_payment.as_mut().unwrap().remaining.clear();
        }),
        Err(SimulationError::InvalidObservation)
    ));
    payer
}

fn settle(mut game: MagicEngine, pay: bool, kick: bool) {
    assert_eq!(tokens(&game), usize::from(kick));
    let cost = game.pending_payment().unwrap();
    assert_eq!(cost.authority, A);
    let command_id = game.pending_command_id().unwrap();
    if pay {
        issued_payment(&mut game, &cost, command_id);
    } else {
        let decline = MagicCommand::ChoosePayment {
            decision_id: cost.id,
            decision_revision: cost.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        };
        let mut id = command_id.0;
        assert!(matches!(
            issued(&mut game, &mut id, A, &decline),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert_eq!(tokens(&copy), usize::from(kick));
        object_in(&copy, Some(B), ZoneKind::Graveyard, PROTECT);
        if pay {
            object_in(&copy, None, ZoneKind::Stack, MEMNITE);
            let mut id = 900;
            crate::knight::resolve(&mut copy, &mut id);
            object_in(&copy, None, ZoneKind::Battlefield, MEMNITE);
        } else {
            object_in(&copy, Some(A), ZoneKind::Graveyard, MEMNITE);
        }
        assert_eq!(tokens(&copy), usize::from(kick));
    }
}

#[test]
fn both_recipients_resume_the_counted_counter_after_the_kicker_election() {
    let initial = fixture();
    for kick in [false, true] {
        let mut game = root(&initial, if kick { B } else { A }).unwrap();
        announce(&mut game, kick);
        for viewer in [A, B] {
            let mut stack = root(&game, viewer).unwrap();
            let payer = reach_payment(&mut stack, kick);
            settle(payer, viewer == A, kick);
        }
    }
}
