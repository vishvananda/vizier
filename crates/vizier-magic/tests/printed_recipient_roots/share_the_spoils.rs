//! CR 305.1, 601.2, 603.3, 607.2a and 609.4b. One record grants both
//! kinds of play. A separate trigger above the spell refills the record.
use crate::common::{advance_quietly, issued, issued_payment, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHARE: &str = "d39af66c-4997-48b8-a704-f21d93247d7d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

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

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("share-the-spoils.jsonl"));
    let mut rows = vec![(SHARE, A, ZoneKind::Hand)];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Battlefield),
            5,
        ));
        let card = if player == A { BEAR } else { FOREST };
        rows.extend(std::iter::repeat_n((card, player, ZoneKind::Library), 8));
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
        MatchId([98; 16]),
        [98; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    main_phase(&mut game, &mut id, A);
    for viewer in [A, B] {
        let _ = root(&game, viewer).unwrap();
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, SHARE);
    let MagicOutcome::SuspendedPayment(pending) =
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("pay for enchantment")
    };
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(&mut game, &pending, command),
        MagicOutcome::Committed(_)
    ));
    id = command.0 + 1;
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        resolve(&mut copy, &mut 500);
        assert_eq!(exiled(&copy), 2);
    }
    resolve(&mut game, &mut id);
    assert_eq!(region(&game, A, ZoneKind::Library).len(), 7);
    assert_eq!(region(&game, B, ZoneKind::Library).len(), 7);
    (game, id)
}

fn exiled(game: &MagicEngine) -> usize {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Exile, None).unwrap())
        .unwrap()
        .len()
}

fn refill(game: &mut MagicEngine, id: &mut u64, actor: PlayerId) {
    let before = region(game, actor, ZoneKind::Library).len();
    assert_eq!(exiled(game), 1);
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        resolve(&mut copy, &mut 800);
        assert_eq!(region(&copy, actor, ZoneKind::Library).len(), before - 1);
        assert_eq!(exiled(&copy), 2);
        assert!(matches!(
            root_with_graph(game, viewer, |graph| {
                let announcement = graph
                    .stack
                    .iter_mut()
                    .find_map(|entry| entry.references.triggered.as_mut())
                    .unwrap();
                assert_eq!(announcement.controller, A);
                assert_eq!(announcement.captures.len(), 1);
                announcement.captures.clear();
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
    resolve(game, id);
    assert_eq!(region(game, actor, ZoneKind::Library).len(), before - 1);
    assert_eq!(exiled(game), 2);
}

fn reject(game: &mut MagicEngine, id: &mut u64, actor: PlayerId, command: MagicCommand) {
    let before = game.state().clone();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(actor, 7),
            actor,
            &command
        )
        .is_err()
    );
    assert!(matches!(
        submit(game, id, actor, command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(game.state(), &before);
    // A rejected payload still owns this command ID.
    *id += 1;
}

fn cast(game: &mut MagicEngine, id: &mut u64, actor: PlayerId) {
    let object = object_in(game, None, ZoneKind::Exile, BEAR);
    let MagicOutcome::SuspendedPayment(pending) =
        issued(game, id, actor, &MagicCommand::CastSpell { object })
    else {
        panic!("pay green with red mana")
    };
    let mut payer = root(game, actor).unwrap();
    let payment = payer.pending_payment().unwrap();
    let command = payer.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(&mut payer, &payment, command),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(exiled(&payer), 1);
    let other = if actor == A { B } else { A };
    match root(game, other) {
        Ok(observer) => assert!(
            observer
                .pending_payment()
                .is_none_or(|waiting| waiting.player == actor)
        ),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer of payment: {error:?}"),
    }
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &pending, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
    refill(game, id, actor);
    let _ = object_in(game, None, ZoneKind::Stack, BEAR);
    resolve(game, id);
    let object = object_in(game, None, ZoneKind::Exile, FOREST);
    reject(game, id, actor, MagicCommand::PlayLand { object });
}

#[test]
fn active_player_spends_permission_on_land_and_refills_own_library() {
    let (game, _) = fixture();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 700;
        let object = object_in(&copy, None, ZoneKind::Exile, FOREST);
        assert!(matches!(
            issued(&mut copy, &mut id, A, &MagicCommand::PlayLand { object }),
            MagicOutcome::Committed(_)
        ));
        refill(&mut copy, &mut id, A);
        let land = object_in(&copy, None, ZoneKind::Battlefield, FOREST);
        assert_eq!(
            copy.current_characteristics(land).unwrap().controller,
            Some(A)
        );
        let object = object_in(&copy, None, ZoneKind::Exile, BEAR);
        reject(&mut copy, &mut id, A, MagicCommand::CastSpell { object });
    }
}

#[test]
fn refill_resolves_before_the_spell_for_both_controllers() {
    let (mut game, mut id) = fixture();
    cast(&mut game, &mut id, A);
    main_phase(&mut game, &mut id, B);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        cast(&mut copy, &mut 900, B);
        assert_eq!(region(&copy, A, ZoneKind::Library).len(), 6);
        assert_eq!(region(&copy, B, ZoneKind::Library).len(), 5);
    }
}
