//! The departed source and the surviving exile card have separate identities.
use crate::common::{
    issued, issued_payment, issued_payment_with_picks, pass, region, view_roundtrip_and_root,
    wire_pack,
};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHIP: &str = "bde67dfb-706b-4942-a365-984ea6e97a2b";
const DESTROY: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
const PULL: &str = "2903bd66-6948-445b-a18a-12e2ce1a86c3";
const LAND: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FIVE: &str = "b4c404d8-9f2d-4429-ac36-449ae319abb7";
const SIX: &str = "075fd933-689c-4199-85bd-e7994d936145";
const PILOT: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("linked_owner.jsonl"));
    let mut rows = vec![
        (SHIP, A, ZoneKind::Hand),
        (DESTROY, A, ZoneKind::Hand),
        (PULL, A, ZoneKind::Hand),
        (FIVE, B, ZoneKind::Battlefield),
        (SIX, B, ZoneKind::Battlefield),
        (PILOT, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((LAND, A, ZoneKind::Battlefield), 6));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([83; 16]),
        [83; 32],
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
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, target: Option<(&str, ZoneKind)>) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let Some((card, zone)) = target {
        let MagicOutcome::Suspended(choice) = outcome else {
            panic!("target");
        };
        let object = object_in(game, None, zone, card);
        let command = choice.choose_single(Target::Object(object)).unwrap();
        *id = game.pending_command_id().unwrap().0;
        outcome = issued(game, id, A, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        *id = game.pending_command_id().unwrap().0;
        committed(&issued_payment(game, &payment, ClientCommandId(*id)));
        *id += 1;
    } else {
        committed(&outcome);
    }
}

fn check(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "linked owner", stage);
    }
}

fn enter(game: &mut MagicEngine, id: &mut u64, take: bool) {
    cast(game, id, SHIP, None);
    committed(&pass(game, id));
    let outcome = pass(game, id);
    assert!(matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
    ));
    check(game, "target");
    let pending = game.pending_target_decision().unwrap();
    let group = &pending.groups[0];
    assert_eq!((group.minimum, group.maximum), (0, 1));
    let target = Target::Object(object_in(game, None, ZoneKind::Battlefield, FIVE));
    let illegal = Target::Object(object_in(game, None, ZoneKind::Battlefield, SIX));
    assert!(group.legal_targets.contains(&target));
    assert!(!group.legal_targets.contains(&illegal));
    let command = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: take.then_some(target).into_iter().collect(),
            divisions: vec![],
        }],
    };
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &command));
    resolve(game, id);
    check(game, "entry resolved");
}

fn choose(game: &mut MagicEngine, index: usize) {
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (B, B));
    assert_eq!(pending.candidates.len(), 2);
    let mut id = game.pending_command_id().unwrap().0;
    assert_eq!((pending.minimum, pending.maximum), (1, 1));
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        objects: vec![pending.candidates[index]],
    };
    committed(&issued(game, &mut id, B, &command));
    assert_eq!(region(game, B, ZoneKind::Library).len(), 2);
    assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 1);
    let manifested = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let card = game.current_characteristics(manifested).unwrap();
    assert_eq!(card.power.unwrap().get(), 2);
    assert_eq!(card.toughness.unwrap().get(), 2);
    object_in(game, None, ZoneKind::Exile, FIVE);
}

#[test]
fn departed_exiler_survives_both_roots_and_owner_alone_chooses() {
    let (mut game, mut id) = fixture();
    check(&game, "initial");
    enter(&mut game, &mut id, true);
    cast(
        &mut game,
        &mut id,
        DESTROY,
        Some((SHIP, ZoneKind::Battlefield)),
    );
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        let mut next = id;
        committed(&pass(&mut independent, &mut next));
        assert!(matches!(
            pass(&mut independent, &mut next),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        choose(&mut independent, usize::from(viewer == A));
    }
    committed(&pass(&mut game, &mut id));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    assert!(game.project(A).object_group.is_none());
    assert!(game.project(B).object_group.is_some());
    assert!(matches!(
        root(&game, A),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut owner = root(&game, B).unwrap();
    choose(&mut owner, 0);
    choose(&mut game, 1);
    check(&game, "manifested");
}

#[test]
fn no_card_and_card_removed_in_response_leave_no_owner() {
    for take in [false, true] {
        let (mut game, mut id) = fixture();
        enter(&mut game, &mut id, take);
        cast(
            &mut game,
            &mut id,
            DESTROY,
            Some((SHIP, ZoneKind::Battlefield)),
        );
        resolve(&mut game, &mut id);
        if take {
            cast(&mut game, &mut id, PULL, Some((FIVE, ZoneKind::Exile)));
            resolve(&mut game, &mut id);
            object_in(&game, Some(B), ZoneKind::Graveyard, FIVE);
        }
        for viewer in [A, B] {
            let mut independent = root(&game, viewer).unwrap();
            let mut next = id;
            resolve(&mut independent, &mut next);
            assert_eq!(region(&independent, B, ZoneKind::Library).len(), 4);
            assert!(independent.pending_object_group_decision().is_none());
        }
        resolve(&mut game, &mut id);
        assert_eq!(region(&game, B, ZoneKind::Library).len(), 4);
        check(&game, "empty link");
    }
}

#[test]
fn crew_payment_in_each_root_preserves_the_link() {
    let (mut game, mut id) = fixture();
    enter(&mut game, &mut id, true);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let source = object_in(&copy, None, ZoneKind::Battlefield, SHIP);
        let pilot = object_in(&copy, None, ZoneKind::Battlefield, PILOT);
        let command = MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 3,
            },
        };
        let mut next = id;
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut next, A, &command)
        else {
            panic!("crew contribution");
        };
        let pending = copy.pending_command_id().unwrap();
        committed(&issued_payment_with_picks(
            &mut copy,
            &payment,
            pending,
            &[pilot],
        ));
        next = pending.0 + 1;
        resolve(&mut copy, &mut next);
        assert_eq!(
            copy.current_characteristics(source)
                .unwrap()
                .power
                .unwrap()
                .get(),
            2
        );
        object_in(&copy, None, ZoneKind::Exile, FIVE);
        check(&copy, "crewed");
    }
}
