//! Resolution reads the departing permanent once. The two tokens keep the
//! resulting signed base values when each viewer reconstructs the game.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "eea18c55-8695-4ba1-9b38-3e7638692f5f";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MACHETE: &str = "394fae8f-3757-4e08-b97c-5d7c451f4e72";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn position() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("saw_in_half.jsonl"));
    let card = |id: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        PuzzleCard {
            plus_one_counters: 2,
            ..card(CRAB, B, ZoneKind::Battlefield)
        },
        PuzzleCard {
            attached_to: Some(0),
            ..card(MACHETE, B, ZoneKind::Battlefield)
        },
        card(SPELL, A, ZoneKind::Hand),
    ];
    cards.extend(std::iter::repeat_n(
        card(SWAMP, A, ZoneKind::Battlefield),
        3,
    ));
    for player in [A, B] {
        cards.extend(std::iter::repeat_n(
            card(BEAR, player, ZoneKind::Library),
            4,
        ));
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([96; 16]),
        [96; 32],
        pack,
        &PuzzleSetup {
            cards,
            life: [20; 2],
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn target(game: &MagicEngine) -> MagicCommand {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    let equipment = object_in(game, None, ZoneKind::Battlefield, MACHETE);
    assert!(decision.choose_single(Target::Object(equipment)).is_none());
    let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
    decision.choose_single(Target::Object(crab)).unwrap()
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let payment = game.pending_payment().unwrap();
    assert_eq!(payment.player, A);
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued_payment(game, &payment, ClientCommandId(*id)),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
}

fn check_copies(game: &MagicEngine) {
    object_in(game, Some(B), ZoneKind::Graveyard, CRAB);
    object_in(game, Some(A), ZoneKind::Graveyard, SPELL);
    let flow = game.state().active_flow_context().unwrap();
    let mut count = 0;
    for (id, token) in flow.objects().filter(|(_, object)| object.is_token()) {
        count += 1;
        assert!(
            matches!(&token.role, ObjectRole::Permanent(permanent) if permanent.base_controller == B)
        );
        assert!(token.counters.is_empty());
        let copy = token
            .representation
            .card_like()
            .unwrap()
            .copy
            .as_ref()
            .unwrap();
        let base = &copy.copiable;
        assert_eq!(
            (base.power.unwrap().get(), base.toughness.unwrap().get()),
            (3, 5)
        );
        let live = game.current_characteristics(id).unwrap();
        assert_eq!(
            (live.power.unwrap().get(), live.toughness.unwrap().get()),
            (3, 5)
        );
    }
    assert_eq!(count, 2);
}

fn continue_target(game: &mut MagicEngine, id: &mut u64) {
    let command = target(game);
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &command);
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let mut payer = root(game, A).unwrap();
        let mut payer_id = payer.pending_command_id().unwrap().0;
        pay(&mut payer, &mut payer_id);
        resolve(&mut payer, &mut payer_id);
        check_copies(&payer);
        match root(game, B) {
            Ok(observer) => assert!(
                observer
                    .pending_payment()
                    .is_none_or(|payment| payment.player == A)
            ),
            Err(SimulationError::IncompleteKnowledge) => {}
            Err(error) => panic!("observer payment root {error:?}"),
        }
        pay(game, id);
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    resolve(game, id);
    check_copies(game);
}

#[test]
fn last_known_size_and_controller_survive_both_recipient_roots() {
    let (mut game, mut id) = position();
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let crab = object_in(&copy, None, ZoneKind::Battlefield, CRAB);
        let current = copy.current_characteristics(crab).unwrap();
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            (5, 9)
        );
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    let mut chooser = root(&game, A).unwrap();
    let mut next = chooser.pending_command_id().unwrap().0;
    continue_target(&mut chooser, &mut next);
    match root(&game, B) {
        Ok(observer) => assert!(
            observer
                .pending_target_decision()
                .is_none_or(|choice| choice.authority == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer target root {error:?}"),
    }
    continue_target(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_copies(&copy);
        let mut next = 1000;
        assert!(matches!(
            pass(&mut copy, &mut next),
            MagicOutcome::Committed(_)
        ));
    }
}
