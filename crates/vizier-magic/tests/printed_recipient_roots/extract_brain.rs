//! Public targets, a private choice of cards and a private cast during resolution.
use crate::common::{
    issued, issued_payment, issued_payment_with_picks, pass, region, submit, wire_pack,
};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{CheckedI64, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const EXTRACT: &str = "bb0eb9c2-c26d-452d-9e02-fc0bec2655c4";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const RITES: &str = "365548fb-5acc-4a8a-b20b-26d28b7d029f";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn puzzle(hand: &[&str], sacrifice: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("extract_brain.jsonl"));
    let mut rows = vec![
        (EXTRACT, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    if sacrifice {
        rows.push((BEAR, A, ZoneKind::Battlefield));
    }
    rows.extend(hand.iter().map(|&card| (card, B, ZoneKind::Hand)));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(card, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(card).unwrap(),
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
            return (game, id);
        }
        committed(&pass(&mut game, &mut id));
    }
}

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn quiet(game: &MagicEngine) {
    for player in [A, B] {
        let copy = root_with_graph(game, player, |graph| {
            assert!(!graph.pending);
            assert!(graph.visible_library.is_empty());
            assert!(graph.draw_cast_source.is_none());
        })
        .unwrap();
        assert!(copy.pending_command_id().is_none());
    }
}

fn waiting(game: &MagicEngine, player: PlayerId) {
    let result = root_with_graph(game, player, |graph| {
        assert!(graph.is_private_wait_for(player));
        assert!(graph.draw_cast_source.is_none());
        assert!(graph.pending_object_group.is_none());
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
        assert!(graph.visible_library.is_empty());
        assert!(graph.visible_other_hands.is_empty());
    });
    assert!(matches!(result, Err(SimulationError::IncompleteKnowledge)));
}

fn answer(game: &mut MagicEngine, player: PlayerId, command: &MagicCommand) -> MagicOutcome {
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, player, command)
}

fn announce(game: &mut MagicEngine, id: &mut u64, x: i64) {
    quiet(game);
    let object = object_in(game, Some(A), ZoneKind::Hand, EXTRACT);
    let result = issued(game, id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(result, MagicOutcome::SuspendedVariables(_)));
    waiting(game, B);
    let mut copy = root(game, A).unwrap();
    for engine in [&mut copy, &mut *game] {
        let decision = engine.pending_variable_decision().unwrap();
        let command = decision.choose_x(CheckedI64::new(x)).unwrap();
        assert!(matches!(
            answer(engine, A, &command),
            MagicOutcome::Suspended(_)
        ));
    }
    waiting(game, B);
    let mut copy = root(game, A).unwrap();
    for engine in [&mut copy, &mut *game] {
        let decision = engine.pending_target_decision().unwrap();
        assert!(decision.choose_single(Target::Player(A)).is_none());
        let command = decision.choose_single(Target::Player(B)).unwrap();
        assert!(matches!(
            answer(engine, A, &command),
            MagicOutcome::SuspendedPayment(_)
        ));
    }
    waiting(game, B);
    let mut copy = root(game, A).unwrap();
    for engine in [&mut copy, &mut *game] {
        let payer = engine.pending_payment().unwrap();
        let command = engine.pending_command_id().unwrap();
        assert_eq!(payer.player, A);
        committed(&issued_payment(engine, &payer, command));
    }
    *id += 1;
    quiet(game);
    committed(&pass(game, id));
    let result = pass(game, id);
    if x == 0 || region(game, B, ZoneKind::Hand).is_empty() {
        committed(&result);
    } else {
        assert!(
            matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
            "{result:?}"
        );
    }
}

fn select(game: &mut MagicEngine, cards: &[&str]) {
    waiting(game, A);
    let mut copy = root_with_graph(game, B, |graph| {
        let group = graph.pending_object_group.as_ref().unwrap();
        assert_eq!(group.decision_player, B);
        assert_eq!(group.candidates.len(), graph.recipient_hand.len());
        assert!(group.inspected.is_empty());
        assert!(graph.visible_library.is_empty());
        assert!(graph.draw_cast_source.is_none());
    })
    .unwrap();
    assert!(
        root_with_graph(game, B, |graph| {
            graph.pending_object_group.as_mut().unwrap().minimum = 0;
        })
        .is_err()
    );
    for engine in [&mut copy, &mut *game] {
        let choice = engine.pending_object_group_decision().unwrap();
        let required = u32::try_from(cards.len()).unwrap();
        assert_eq!((choice.minimum, choice.maximum), (required, required));
        assert_eq!(choice.authority, B);
        assert!(!choice.ordered);
        let selected = cards
            .iter()
            .map(|card| object_in(engine, Some(B), ZoneKind::Hand, card))
            .collect::<Vec<_>>();
        assert!(choice.choose(vec![]).is_none());
        assert!(choice.choose(vec![selected[0], selected[0]]).is_none());
        assert!(
            choice
                .choose(region(engine, B, ZoneKind::Library))
                .is_none()
        );
        let command = choice.choose(selected).unwrap();
        let result = answer(engine, B, &command);
        assert!(
            matches!(result, MagicOutcome::SuspendedObjectChoice(_)),
            "{result:?}"
        );
    }
}

fn inspected(game: &MagicEngine, cards: &[&str]) -> MagicEngine {
    waiting(game, B);
    root_with_graph(game, A, |graph| {
        assert!(graph.visible_library.is_empty());
        assert_eq!(graph.visible_other_hands.len(), cards.len());
        let source = graph.draw_cast_source.as_ref().unwrap();
        assert_eq!(source.player, A);
        assert_eq!(source.count, 1);
        assert_eq!(source.drawn.len(), cards.len());
        for card in cards {
            let definition = game.card_pack().id_for_oracle(card).unwrap();
            assert!(graph.visible_other_hands.iter().any(|row| {
                row.owner == B && row.definition == definition && source.drawn.contains(&row.handle)
            }));
        }
        let progress = graph.resolution_progress.as_ref().unwrap();
        assert_eq!(progress.selections.len(), 1);
        assert_eq!(progress.selections[0].len(), cards.len());
        assert!(progress.selections[0].iter().all(Option::is_some));
    })
    .unwrap()
}

fn resolve_cast(game: &mut MagicEngine, id: u64, card: &str) {
    let mut next = id + 1;
    quiet(game);
    let spell = object_in(game, None, ZoneKind::Stack, card);
    assert_eq!(game.object_owner(spell), Some(B));
    object_in(game, Some(A), ZoneKind::Graveyard, EXTRACT);
    resolve(game, &mut next);
    quiet(game);
}

#[test]
fn extract_brain_private_subset_is_the_entire_offer() {
    let (mut game, mut id) = puzzle(&[BOLT, BEAR, FOREST], false);
    announce(&mut game, &mut id, 2);
    select(&mut game, &[BEAR, FOREST]);
    let mut copy = inspected(&game, &[BEAR, FOREST]);
    // Removing even an uncastable land is not a faithful offer.
    assert!(
        root_with_graph(&game, A, |graph| {
            let land = graph
                .visible_other_hands
                .iter()
                .find(|card| card.definition == game.card_pack().id_for_oracle(FOREST).unwrap())
                .unwrap()
                .handle;
            graph
                .draw_cast_source
                .as_mut()
                .unwrap()
                .drawn
                .retain(|&id| id != land);
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            graph
                .resolution_progress
                .as_mut()
                .unwrap()
                .selections
                .clear();
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.visible_other_hands.pop();
        })
        .is_err()
    );
    for engine in [&mut copy, &mut game] {
        let choice = engine.pending_object_choice_decision().unwrap();
        let bear = object_in(engine, Some(B), ZoneKind::Hand, BEAR);
        let bolt = object_in(engine, Some(B), ZoneKind::Hand, BOLT);
        assert_eq!(choice.authority, A);
        assert_eq!(choice.candidates, vec![bear]);
        let mut attempt = engine.clone();
        let before = attempt.state().clone();
        let mut cmd_id = attempt.pending_command_id().unwrap().0;
        let forged = MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: bolt,
        };
        assert!(matches!(
            submit(&mut attempt, &mut cmd_id, A, forged),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(attempt.state(), &before);
        let mut decline = engine.clone();
        committed(&answer(&mut decline, A, &choice.cancel()));
        assert_eq!(region(&decline, B, ZoneKind::Hand).len(), 3);
        quiet(&decline);
        let command = choice.choose(bear).unwrap();
        let command_id = engine.pending_command_id().unwrap().0;
        committed(&answer(engine, A, &command));
        resolve_cast(engine, command_id, BEAR);
        let permanent = object_in(engine, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(engine.object_owner(permanent), Some(B));
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .controller,
            Some(A)
        );
        let kept = root_with_graph(engine, A, |graph| {
            assert_eq!(graph.visible_other_hands.len(), 1);
            assert_eq!(
                graph.visible_other_hands[0].definition,
                engine.card_pack().id_for_oracle(FOREST).unwrap()
            );
        });
        assert!(kept.is_ok());
    }
}

#[test]
fn extract_brain_preserves_additional_costs_in_the_casters_root() {
    let (mut game, mut id) = puzzle(&[BOLT, RITES], true);
    announce(&mut game, &mut id, 1);
    select(&mut game, &[RITES]);
    let mut copy = inspected(&game, &[RITES]);
    for engine in [&mut copy, &mut game] {
        let choice = engine.pending_object_choice_decision().unwrap();
        let rites = object_in(engine, Some(B), ZoneKind::Hand, RITES);
        let command = choice.choose(rites).unwrap();
        assert!(matches!(
            answer(engine, A, &command),
            MagicOutcome::SuspendedPayment(_)
        ));
    }
    let mut copy = inspected(&game, &[RITES]);
    for engine in [&mut copy, &mut game] {
        let cost = engine.pending_payment().unwrap();
        let bear = object_in(engine, None, ZoneKind::Battlefield, BEAR);
        assert_eq!(cost.player, A);
        assert_eq!(cost.sacrifices, vec![bear]);
        let command = engine.pending_command_id().unwrap();
        committed(&issued_payment_with_picks(engine, &cost, command, &[bear]));
        object_in(engine, Some(A), ZoneKind::Graveyard, BEAR);
        let before = region(engine, A, ZoneKind::Hand).len();
        resolve_cast(engine, command.0, RITES);
        assert_eq!(region(engine, A, ZoneKind::Hand).len(), before + 2);
        object_in(engine, Some(B), ZoneKind::Graveyard, RITES);
    }
}

#[test]
fn extract_brain_short_hand_still_requires_the_spells_target() {
    let (mut game, mut id) = puzzle(&[BOLT], false);
    announce(&mut game, &mut id, 2);
    select(&mut game, &[BOLT]);
    let mut copy = inspected(&game, &[BOLT]);
    for engine in [&mut copy, &mut game] {
        let choice = engine.pending_object_choice_decision().unwrap();
        let bolt = object_in(engine, Some(B), ZoneKind::Hand, BOLT);
        let command = choice.choose(bolt).unwrap();
        assert!(matches!(
            answer(engine, A, &command),
            MagicOutcome::Suspended(_)
        ));
    }
    let mut copy = inspected(&game, &[BOLT]);
    for engine in [&mut copy, &mut game] {
        let target = engine.pending_target_decision().unwrap();
        assert_eq!(target.authority, A);
        let command = target.choose_single(Target::Player(B)).unwrap();
        let command_id = engine.pending_command_id().unwrap().0;
        committed(&answer(engine, A, &command));
        resolve_cast(engine, command_id, BOLT);
        object_in(engine, Some(B), ZoneKind::Graveyard, BOLT);
    }
}

#[test]
fn extract_brain_zero_or_empty_skips_both_choices() {
    for (hand, x) in [(vec![BEAR], 0), (vec![], 1)] {
        let (mut game, mut id) = puzzle(&hand, false);
        announce(&mut game, &mut id, x);
        quiet(&game);
        object_in(&game, Some(A), ZoneKind::Graveyard, EXTRACT);
        assert_eq!(region(&game, B, ZoneKind::Hand).len(), hand.len());
        root_with_graph(&game, A, |graph| {
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
    }
}
