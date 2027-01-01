//! A modal spell hands a private discard to the opponent, then inspects a
//! bounded library window. Each root resumes only its recipient's own offer.
use super::common::{issued, issued_payment, pass, region, wire_pack};
use super::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ModeId, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ObjectGroupChoiceKind, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection,
};

const SOURCE: &str = include_str!("wail_of_the_forgotten.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WAIL: &str = "030b5408-f216-43e4-8593-f78d22821876";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn fixture(permanents: usize) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (WAIL, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Battlefield),
        (SHOCK, B, ZoneKind::Hand),
        (FOREST, B, ZoneKind::Graveyard),
        (MOUNTAIN, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Graveyard),
        permanents,
    ));
    for card in [PLAINS, MOUNTAIN, ISLAND, SWAMP] {
        rows.push((card, A, ZoneKind::Library));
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
        MatchId([111; 16]),
        [111; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 100;
    while {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn private_root(game: &MagicEngine, chooser: PlayerId) -> MagicEngine {
    let waiting = if chooser == A { B } else { A };
    let hidden = game.card_pack().id_for_oracle(SHOCK).unwrap();
    let observer = root_with_graph(game, waiting, |graph| {
        assert!(graph.is_private_wait_for(waiting));
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.pending_object_group.is_none());
        assert!(graph.visible_library.is_empty());
        assert!(
            graph
                .visible_other_hands
                .iter()
                .all(|card| card.definition != hidden)
        );
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, chooser).expect("chooser must be able to continue")
}

fn answer(game: &mut MagicEngine, player: PlayerId, command: &MagicCommand) -> MagicOutcome {
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, player, command)
}

fn announce(game: &mut MagicEngine, maximum: u32) {
    let object = object_in(game, Some(A), ZoneKind::Hand, WAIL);
    let mut id = 1;
    let MagicOutcome::SuspendedModes(modes) =
        issued(game, &mut id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("missing mode announcement");
    };
    assert_eq!((modes.minimum, modes.maximum), (1, maximum));
    assert_eq!(modes.authority, A);
    assert!(modes.choose_none().is_none());
    assert!(modes.choose_modes(vec![ModeId(2), ModeId(2)]).is_none());
}

fn all_modes(game: &mut MagicEngine) {
    let modes = game.pending_mode_decision().unwrap();
    let command = modes
        .choose_modes(vec![ModeId(1), ModeId(2), ModeId(3)])
        .unwrap();
    let MagicOutcome::Suspended(targets) = answer(game, A, &command) else {
        panic!("expected two target groups");
    };
    let [permanent, opponent] = targets.groups.as_slice() else {
        panic!("the look has no target");
    };
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(permanent.legal_targets, [Target::Object(bear)]);
    assert_eq!(opponent.legal_targets, [Target::Player(B)]);
}

fn target_and_pay(game: &mut MagicEngine) {
    let pending = game.pending_target_decision().unwrap();
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let groups = pending
        .groups
        .iter()
        .zip([Target::Object(bear), Target::Player(B)])
        .map(|(group, target)| TargetSelection {
            group_id: group.id,
            targets: vec![target],
            divisions: Vec::new(),
        })
        .collect();
    let command = MagicCommand::ChooseTargets {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        groups,
    };
    let MagicOutcome::SuspendedPayment(payment) = answer(game, A, &command) else {
        panic!("expected mana payment");
    };
    let payer = private_root(game, A);
    assert_eq!(payer.pending_payment().unwrap().authority, A);
    let id = game.pending_command_id().unwrap();
    let outcome = issued_payment(game, &payment, id);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn discard_returned_card(game: &mut MagicEngine) {
    let pending = game.pending_object_choice_decision().expect("discard");
    let bear = object_in(game, Some(B), ZoneKind::Hand, BEAR);
    let shock = object_in(game, Some(B), ZoneKind::Hand, SHOCK);
    assert_eq!(pending.authority, B);
    assert_eq!(pending.candidates.len(), 2);
    assert!(pending.candidates.contains(&shock));
    let command = pending.choose(bear).unwrap();
    let outcome = answer(game, B, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    object_in(game, Some(B), ZoneKind::Graveyard, BEAR);
    object_in(game, Some(B), ZoneKind::Hand, SHOCK);
}

fn choose_middle(game: &mut MagicEngine) {
    let library = region(game, A, ZoneKind::Library);
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(library.len(), 4);
    assert_eq!(pending.authority, A);
    assert_eq!(pending.kind, ObjectGroupChoiceKind::LibrarySelection);
    assert_eq!(
        (pending.minimum, pending.maximum, pending.ordered),
        (1, 1, false)
    );
    assert_eq!(pending.candidates.len(), 3);
    assert!(pending.choose(vec![library[0]]).is_none());
    assert!(pending.choose(Vec::new()).is_none());
    let command = pending.choose(vec![library[2]]).unwrap();
    let outcome = answer(game, A, &command);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    assert_eq!(region(game, A, ZoneKind::Hand).len(), 1);
    assert_eq!(
        region(game, A, ZoneKind::Library),
        [library[0], library[1], library[3]]
    );
}

fn definition(game: &MagicEngine, id: ObjectId) -> vizier_core::CardDefId {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects()
        .find(|(object, _)| *object == id)
        .unwrap()
        .1
        .representation
        .card_like()
        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
        .unwrap()
}

fn order_remainder(game: &mut MagicEngine) {
    let library = region(game, A, ZoneKind::Library);
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(
        (pending.minimum, pending.maximum, pending.ordered),
        (2, 2, true)
    );
    assert!(pending.choose(vec![library[1], library[1]]).is_none());
    assert!(pending.choose(vec![library[0], library[1]]).is_none());
    let order = [library[2], library[1]];
    let expected = order.map(|card| definition(game, card));
    let command = pending.choose(order.to_vec()).unwrap();
    let outcome = answer(game, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(game.open_decision().is_none());
    assert_eq!(region(game, A, ZoneKind::Library), [library[0]]);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), 1);
    let grave = region(game, A, ZoneKind::Graveyard);
    assert_eq!(grave.len(), 12);
    assert_eq!(definition(game, grave[9]), expected[0]);
    assert_eq!(definition(game, grave[10]), expected[1]);
    assert_eq!(
        grave[11],
        object_in(game, Some(A), ZoneKind::Graveyard, WAIL)
    );
}

#[test]
fn seven_permanents_exclude_instants_and_the_opponents_graveyard() {
    let mut game = fixture(7);
    announce(&mut game, 1);
    let mut copy = private_root(&game, A);
    let modes = copy.pending_mode_decision().unwrap();
    assert_eq!(modes.maximum, 1);
    assert!(modes.choose_modes(vec![ModeId(1), ModeId(3)]).is_none());
    let command = modes.choose_modes(vec![ModeId(3)]).unwrap();
    assert!(matches!(
        answer(&mut copy, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.pending_modes.as_mut().unwrap().maximum = 3;
        })
        .is_err()
    );
}

#[test]
fn each_recipient_resumes_their_own_mode_without_replaying_earlier_effects() {
    let mut game = fixture(8);
    for player in [A, B] {
        root(&game, player).unwrap();
    }
    announce(&mut game, 3);
    all_modes(&mut private_root(&game, A));
    all_modes(&mut game);
    target_and_pay(&mut private_root(&game, A));
    target_and_pay(&mut game);
    for player in [A, B] {
        root(&game, player).unwrap();
    }
    let mut id = 20;
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
    ));
    discard_returned_card(&mut private_root(&game, B));
    discard_returned_card(&mut game);

    let mut selection = private_root(&game, A);
    assert!(
        root_with_graph(&game, A, |graph| {
            let group = graph.pending_object_group.as_mut().unwrap();
            assert_eq!(group.mode_position, Some(3));
            assert_eq!(group.inspected.len(), 3);
            group.mode_position = Some(2);
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.pending_object_group.as_mut().unwrap().mode_position = None;
        })
        .is_err()
    );
    choose_middle(&mut selection);
    order_remainder(&mut selection);
    choose_middle(&mut game);
    assert!(
        root_with_graph(&game, A, |graph| {
            let group = graph.pending_object_group.as_mut().unwrap();
            assert_eq!(group.inspected.len(), 2);
            group.inspected[0].depth = Some(2);
        })
        .is_err()
    );
    order_remainder(&mut private_root(&game, A));
    order_remainder(&mut game);
    for player in [A, B] {
        root(&game, player).unwrap();
    }
}
