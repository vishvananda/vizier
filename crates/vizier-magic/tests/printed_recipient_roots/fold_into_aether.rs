//! A counter result, then the former controller's optional hand choice.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticReferenceGraph,
    SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FOLD: &str = "bc2f807b-555d-4a62-ab14-75fe62c64b97";
const SPELL: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const OTHER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const LAND: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MANA: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const HERALD: &str = "f21c3d22-6149-475f-ae6e-37a25ef020e5";

fn fixture(protected: bool, creatures: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("fold_into_aether.jsonl"));
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (FOLD, B, ZoneKind::Hand),
        (OTHER, B, ZoneKind::Hand),
        (LAND, A, ZoneKind::Hand),
        (if creatures { BEAR } else { LAND }, A, ZoneKind::Hand),
        (if creatures { CRAB } else { LAND }, A, ZoneKind::Hand),
    ];
    if protected {
        rows.push((HERALD, B, ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n((MANA, B, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((LAND, player, ZoneKind::Library), 3));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([86; 16]),
        [86; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..12 {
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
    (game, id)
}

fn stack(game: &MagicEngine) -> Vec<ObjectId> {
    let context = game.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .to_vec()
}

fn respond(protected: bool, creatures: bool) -> (MagicEngine, u64) {
    let (mut game, mut id) = fixture(protected, creatures);
    for seat in [A, B] {
        root(&game, seat).unwrap();
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let mut game = root(&game, B).unwrap();
    let [spell] = stack(&game)[..] else {
        panic!("one spell")
    };
    let object = object_in(&game, Some(B), ZoneKind::Hand, FOLD);
    let MagicOutcome::Suspended(targets) =
        issued(&mut game, &mut id, B, &MagicCommand::CastSpell { object })
    else {
        panic!("target spell")
    };
    assert!(
        targets
            .choose_single(Target::Object(object_in(
                &game,
                None,
                ZoneKind::Battlefield,
                MANA
            )))
            .is_none()
    );
    assert!(targets.choose_single(Target::Object(spell)).is_some());
    let mut game = root(&game, B).unwrap();
    let spell = object_in(&game, None, ZoneKind::Stack, SPELL);
    let targets = game.pending_target_decision().unwrap();
    let command = targets.choose_single(Target::Object(spell)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    match issued(&mut game, &mut id, B, &command) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(_) => {
            game = root(&game, B).unwrap();
            let payment = game.pending_payment().unwrap();
            let pending = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, pending),
                MagicOutcome::Committed(_)
            ));
            id = pending.0 + 1;
        }
        outcome => panic!("unexpected payment outcome {outcome:?}"),
    }
    assert_eq!(stack(&game).len(), 2);
    (game, id)
}

fn offer(game: &MagicEngine, viewer: PlayerId, mut id: u64) -> MagicEngine {
    let mut copy = root(game, viewer).unwrap();
    // The second pass commits and opens the resolving player's choice.
    crate::knight::resolve(&mut copy, &mut id);
    object_in(&copy, Some(A), ZoneKind::Graveyard, SPELL);
    let choice = copy.pending_value_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (A, A));
    assert!(choice.candidates.contains(&DecisionValue::Bool(true)));
    assert!(choice.candidates.contains(&DecisionValue::Bool(false)));
    copy
}

fn waiting(game: &MagicEngine, hidden_cards: bool) -> SemanticReferenceGraph {
    let mut seen = None;
    let other = root_with_graph(game, B, |graph| seen = Some(graph.clone()));
    let graph = seen.unwrap();
    if hidden_cards {
        assert!(graph.is_private_wait_for(B));
    }
    if graph.is_private_wait_for(B) {
        assert!(matches!(other, Err(SimulationError::IncompleteKnowledge)));
    } else {
        let observer = other.unwrap();
        assert!(
            observer
                .pending_value_decision()
                .is_none_or(|v| v.authority == A)
        );
    }
    graph
}

fn answer(game: &MagicEngine, yes: bool, choosing: bool) -> MagicEngine {
    let mut copy = root(game, A).unwrap();
    let choice = copy.pending_value_decision().unwrap();
    assert_eq!(choice.authority, A);
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Bool(yes),
    };
    let mut id = copy.pending_command_id().unwrap().0;
    let outcome = issued(&mut copy, &mut id, A, &command);
    if choosing {
        assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    copy
}

fn settled(game: &MagicEngine, entered: bool) {
    for seat in [A, B] {
        let view = root(game, seat).unwrap();
        assert!(view.open_decision().is_none());
        assert!(stack(&view).is_empty());
        object_in(&view, Some(B), ZoneKind::Graveyard, FOLD);
        object_in(&view, Some(A), ZoneKind::Graveyard, SPELL);
        object_in(&view, Some(B), ZoneKind::Hand, OTHER);
        object_in(&view, Some(A), ZoneKind::Hand, BEAR);
        if entered {
            let crab = object_in(&view, None, ZoneKind::Battlefield, CRAB);
            assert_eq!(
                view.current_characteristics(crab).unwrap().controller,
                Some(A)
            );
        } else {
            object_in(&view, Some(A), ZoneKind::Hand, CRAB);
        }
    }
}

#[test]
fn the_countered_spell_controller_can_decline_or_put_one_creature_onto_the_battlefield() {
    let (game, id) = respond(false, true);
    for seat in [A, B] {
        let deciding = offer(&game, seat, id);
        waiting(&deciding, false);
        settled(&answer(&deciding, false, false), false);
        let choosing = answer(&deciding, true, true);
        waiting(&choosing, true);
        let mut copy = root(&choosing, A).unwrap();
        let choice = copy.pending_object_group_decision().unwrap();
        assert_eq!((choice.authority, choice.player), (A, A));
        assert_eq!((choice.minimum, choice.maximum), (1, 1));
        let bear = object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
        let crab = object_in(&copy, Some(A), ZoneKind::Hand, CRAB);
        assert_eq!(choice.candidates.len(), 2);
        assert!(choice.candidates.contains(&bear));
        assert!(choice.candidates.contains(&crab));
        assert!(
            choice
                .choose(vec![object_in(&copy, Some(A), ZoneKind::Hand, LAND)])
                .is_none()
        );
        assert!(choice.choose(vec![bear, crab]).is_none());
        assert!(choice.choose(vec![]).is_none());
        let command = choice.choose(vec![crab]).unwrap();
        let mut next = copy.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut copy, &mut next, A, &command),
            MagicOutcome::Committed(_)
        ));
        settled(&copy, true);
    }
}

#[test]
fn a_hand_with_no_creatures_has_the_same_public_offer() {
    let (with_cards, first) = respond(false, true);
    let (no_cards, second) = respond(false, false);
    let first = offer(&with_cards, B, first);
    let second = offer(&no_cards, B, second);
    assert_eq!(waiting(&first, false), waiting(&second, false));
    let result = answer(&second, true, false);
    for seat in [A, B] {
        let view = root(&result, seat).unwrap();
        assert!(stack(&view).is_empty());
        object_in(&view, Some(A), ZoneKind::Graveyard, SPELL);
        object_in(&view, Some(B), ZoneKind::Hand, OTHER);
        object_in(&view, Some(A), ZoneKind::Hand, LAND);
    }
}

#[test]
fn a_counter_prohibition_leaves_the_spell_on_the_stack_without_an_offer() {
    let (game, id) = respond(true, true);
    for seat in [A, B] {
        let mut copy = root(&game, seat).unwrap();
        let mut next = id;
        resolve(&mut copy, &mut next);
        assert_eq!(stack(&copy).len(), 1);
        assert!(copy.open_decision().is_none());
        object_in(&copy, Some(B), ZoneKind::Graveyard, FOLD);
        let mut copy = root(&copy, seat).unwrap();
        resolve(&mut copy, &mut next);
        object_in(&copy, None, ZoneKind::Battlefield, SPELL);
        object_in(&copy, Some(A), ZoneKind::Hand, CRAB);
        object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
    }
}
