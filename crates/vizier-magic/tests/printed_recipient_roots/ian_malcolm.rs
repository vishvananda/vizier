//! CR 121.2, 400.7, 601.2, 607.2a, 609.4b. The opponent controls
//! the permission source. The active player casts from that source's record.
use crate::common::{advance_quietly, issued, issued_payment, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const IAN: &str = "57ff1665-0a7b-4d98-bd8f-cc07cf04f701";
const RECALL: &str = "550c74d4-1fcb-406a-b02a-639a760a4380";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RESHAPER: &str = "38538aff-b6f9-4c30-992e-7fd78da3c44a";

fn fixture(prize: &str) -> MagicEngine {
    let pack = wire_pack(include_str!("ian-malcolm.jsonl"));
    let mut rows = vec![(IAN, B, ZoneKind::Battlefield)];
    for player in [A, B] {
        rows.push((RECALL, player, ZoneKind::Hand));
        rows.extend(std::iter::repeat_n(
            (ISLAND, player, ZoneKind::Battlefield),
            5,
        ));
        let card = if player == A { ISLAND } else { prize };
        rows.extend(std::iter::repeat_n((card, player, ZoneKind::Library), 12));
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
        MatchId([97; 16]),
        [97; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn main_phase(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    for _ in 0..50 {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.normal_turn_player == player
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        let step = advance_quietly(game, id);
        assert!(matches!(step, MagicOutcome::Committed(_)), "{step:?}");
    }
    panic!("main phase");
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &pending, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
}

fn recall(game: &mut MagicEngine, id: &mut u64, caster: PlayerId) {
    let object = object_in(game, Some(caster), ZoneKind::Hand, RECALL);
    let MagicOutcome::Suspended(target) =
        issued(game, id, caster, &MagicCommand::CastSpell { object })
    else {
        panic!("choose the drawing player")
    };
    let command = target.choose_single(Target::Player(B)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, caster, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(game, id);
    resolve(game, id);
    for player in [A, B] {
        let mut copy = root(game, player).unwrap();
        let mut next = 500;
        resolve(&mut copy, &mut next);
        assert_eq!(exiled(&copy), exiled(game) + 1);
    }
    resolve(game, id);
}

fn exiled(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Exile, None).unwrap())
        .unwrap()
        .len()
}

fn cast(game: &mut MagicEngine, id: &mut u64, prize: &str) {
    let object = object_in(game, None, ZoneKind::Exile, prize);
    assert!(matches!(
        issued(game, id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut payment_root = root(game, A).unwrap();
    let mut next = payment_root.pending_command_id().unwrap().0;
    pay(&mut payment_root, &mut next);
    resolve(&mut payment_root, &mut next);
    let _ = object_in(&payment_root, None, ZoneKind::Battlefield, prize);
    match root(game, B) {
        Ok(observer) => assert!(
            observer
                .pending_payment()
                .is_none_or(|waiting| waiting.player == A)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer of payment: {error:?}"),
    }
    pay(game, id);
    for player in [A, B] {
        let mut copy = root(game, player).unwrap();
        let mut next = 700;
        resolve(&mut copy, &mut next);
        let card = object_in(&copy, None, ZoneKind::Battlefield, prize);
        assert_eq!(
            copy.current_characteristics(card).unwrap().controller,
            Some(A)
        );
    }
    resolve(game, id);
}

fn rejected(game: &mut MagicEngine, id: &mut u64, player: PlayerId, prize: &str) {
    let object = object_in(game, None, ZoneKind::Exile, prize);
    let command = MagicCommand::CastSpell { object };
    let before = game.state().clone();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(player, 7),
            player,
            &command
        )
        .is_err()
    );
    assert!(matches!(
        submit(game, id, player, command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state(), &before);
    // A rejected payload still owns this command ID.
    *id += 1;
}

#[test]
fn active_player_casts_foreign_spell_paying_colorless_from_islands() {
    let mut game = fixture(RESHAPER);
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    for viewer in [A, B] {
        let _ = root(&game, viewer).unwrap();
    }
    recall(&mut game, &mut id, A);
    assert_eq!(exiled(&game), 1);
    assert_eq!(region(&game, B, ZoneKind::Library).len(), 8);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        cast(&mut copy, &mut 600, RESHAPER);
        assert_eq!(exiled(&copy), 0);
        assert!(matches!(
            root_with_graph(&game, viewer, |graph| {
                let row = graph
                    .battlefield
                    .iter_mut()
                    .find(|row| !row.designations.is_empty())
                    .unwrap();
                row.designations[0].slot = 1;
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
    cast(&mut game, &mut id, RESHAPER);
    assert_eq!(exiled(&game), 0);
}

#[test]
fn recorded_cards_share_one_use_and_the_owner_cannot_cast_them() {
    let mut game = fixture(BEAR);
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    recall(&mut game, &mut id, A);
    main_phase(&mut game, &mut id, B);
    recall(&mut game, &mut id, B);
    assert_eq!(exiled(&game), 2);
    rejected(&mut game, &mut id, B, BEAR);
    main_phase(&mut game, &mut id, A);
    cast(&mut game, &mut id, BEAR);
    assert_eq!(exiled(&game), 1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        rejected(&mut copy, &mut 800, A, BEAR);
    }
    rejected(&mut game, &mut id, A, BEAR);
}
