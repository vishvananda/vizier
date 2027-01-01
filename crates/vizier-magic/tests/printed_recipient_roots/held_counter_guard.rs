//! The counter rule reads the casting record even after the witness changes
//! zones or the battlefield changes controllers (rules 601.2i and 701.6a).
use crate::common::{issued, issued_payment_with_picks, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    CardObservation, CommittedBatch, MagicEventKind, PhaseKind, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DRAW: &str = "46bc0aaf-987f-4c8d-b98b-50b90f97c9a3";
const DRAGON: &str = "3f48f6a7-906d-4287-8440-06bfabc93b89";
const WINGS: &str = "0bb2b3cc-d3e6-40e9-a5da-d589e8e8f0bd";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";
const DOMINATE: &str = "77db8db4-9fe4-478e-b919-5348b0b87b0d";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn setup(witness: Option<&str>, controller: Option<PlayerId>) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("held_counter_guard.jsonl"));
    let mut cards = Vec::new();
    let mut add = |oracle, owner, zone, count| {
        cards.extend(
            std::iter::repeat_with(|| PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .take(count),
        );
    };
    if let Some(card) = witness {
        add(card, A, ZoneKind::Hand, 1);
    }
    add(DRAW, A, ZoneKind::Hand, 1);
    add(BEAR, A, ZoneKind::Hand, 1);
    add(COUNTER, B, ZoneKind::Hand, 1);
    add(BEAR, B, ZoneKind::Battlefield, 1);
    add(ISLAND, A, ZoneKind::Battlefield, 6);
    add(ISLAND, B, ZoneKind::Battlefield, 2);
    if witness == Some(WINGS) {
        add(ISLAND, A, ZoneKind::Battlefield, 2);
    }
    if let Some(player) = controller {
        let thief = if player == A { B } else { A };
        add(DRAGON, player, ZoneKind::Battlefield, 1);
        add(DOMINATE, thief, ZoneKind::Hand, 1);
        add(ISLAND, thief, ZoneKind::Battlefield, 5);
    }
    for player in [A, B] {
        add(BEAR, player, ZoneKind::Library, 6);
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([122; 16]),
        [122; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        advance(&mut game, &mut id);
    }
    (game, id)
}

fn advance(game: &mut MagicEngine, id: &mut u64) -> CommittedBatch {
    let outcome = pass(game, id);
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("priority failed: {outcome:?}");
    };
    batch
}

fn resolve_top(game: &mut MagicEngine, id: &mut u64) -> CommittedBatch {
    advance(game, id);
    advance(game, id)
}

fn cast(game: &mut MagicEngine, id: &mut u64, player: PlayerId, card: &str) -> MagicOutcome {
    let object = object_in(game, Some(player), ZoneKind::Hand, card);
    issued(game, id, player, &MagicCommand::CastSpell { object })
}

fn choose_x(game: &mut MagicEngine, number: i64) -> MagicOutcome {
    let decision = game.pending_variable_decision().unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let choice = decision.choose_x(CheckedI64::new(number)).unwrap();
    issued(game, &mut id, decision.player, &choice)
}

fn pay(game: &mut MagicEngine, id: &mut u64, picks: &[ObjectId]) -> CommittedBatch {
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    let outcome = issued_payment_with_picks(game, &payment, command, picks);
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("payment failed: {outcome:?}");
    };
    *id = command.0 + 1;
    batch
}

fn target(game: &mut MagicEngine, id: &mut u64, object: ObjectId) {
    let targets = game.pending_target_decision().unwrap();
    let choice = targets.choose_single(Target::Object(object)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, id, targets.player, &choice),
        MagicOutcome::SuspendedPayment(_)
    ));
    pay(game, id, &[]);
}

fn hidden_wait(game: &MagicEngine) {
    let wait = root_with_graph(game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        assert!(graph.pending_variables.is_none());
        assert!(graph.pending_payment.is_none());
        assert!(graph.visible_other_hands.is_empty());
    });
    assert!(matches!(wait, Err(SimulationError::IncompleteKnowledge)));
}

fn commit_draw_spell(game: &mut MagicEngine, id: &mut u64, revealed: Option<&str>) {
    let picks = revealed
        .map(|card| object_in(game, Some(A), ZoneKind::Hand, card))
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(game.pending_payment().unwrap().sacrifices, picks);
    let batch = pay(game, id, &picks);
    let shown: Vec<_> = batch
        .events
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ObjectKnowledgeGranted {
                viewer,
                grants,
                observation: Some(CardObservation::Revealed),
                ..
            } = &event.kind
            {
                assert_eq!(*viewer, A);
                assert_eq!(grants.len(), 1);
                Some(grants[0].object)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(shown, picks);
    let hand = region(game, A, ZoneKind::Hand);
    assert!(picks.iter().all(|card| hand.contains(card)));
}

fn announce(game: &mut MagicEngine, id: &mut u64, witness: Option<&str>, reveal: bool) {
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
    }
    let MagicOutcome::SuspendedVariables(decision) = cast(game, id, A, DRAW) else {
        panic!("missing optional cost");
    };
    assert_eq!(decision.variables.len(), 1);
    assert_eq!(
        decision.variables[0].maximum.get(),
        i64::from(witness.is_some())
    );
    assert!(decision.choose_x(CheckedI64::new(2)).is_none());
    hidden_wait(game);
    let mut announced = root(game, A).unwrap();
    let chosen = witness.filter(|_| reveal);
    for active in [&mut announced, &mut *game] {
        assert!(matches!(
            choose_x(active, i64::from(reveal)),
            MagicOutcome::SuspendedPayment(_)
        ));
        hidden_wait(active);
        let mut restored = root(active, A).unwrap();
        let mut next = restored.pending_command_id().unwrap().0;
        commit_draw_spell(&mut restored, &mut next, chosen);
    }
    commit_draw_spell(game, id, chosen);
}

fn stack_root(
    game: &MagicEngine,
    viewer: PlayerId,
    held: bool,
    paid: bool,
    retained: Option<&str>,
) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        assert_eq!(graph.stack.len(), 1);
        let references = &graph.stack[0].references;
        let choices = references.choices.as_ref().unwrap();
        assert_eq!(choices.held_as_cast, held);
        assert_eq!(choices.variables.len(), 1);
        assert_eq!(choices.variables[0].1.get(), i64::from(paid));
        assert_eq!(references.ordered.len(), usize::from(paid));
        if let Some(card) = retained.filter(|_| viewer == B) {
            assert_eq!(graph.visible_other_hands.len(), 1);
            let seen = &graph.visible_other_hands[0];
            assert_eq!(seen.owner, A);
            assert_eq!(Some(seen.definition), game.card_pack().id_for_oracle(card));
            assert_eq!(
                references.ordered[0],
                vizier_magic_wire::SemanticReferenceTarget::Object(
                    vizier_magic_wire::SemanticObjectReference::Present(seen.handle)
                )
            );
        } else {
            assert!(graph.visible_other_hands.is_empty());
        }
    })
    .unwrap()
}

fn counter_and_finish(game: &mut MagicEngine, id: &mut u64, protected: bool) {
    let hand = region(game, A, ZoneKind::Hand).len();
    let library = region(game, A, ZoneKind::Library).len();
    let spell = object_in(game, None, ZoneKind::Stack, DRAW);
    advance(game, id);
    assert!(matches!(
        cast(game, id, B, COUNTER),
        MagicOutcome::Suspended(_)
    ));
    target(game, id, spell);
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            assert_eq!(graph.stack.len(), 2);
        })
        .unwrap();
    }
    let batch = resolve_top(game, id);
    // Even a protected spell was a legal target. Only a successful counter
    // removes it in the counterspell's transaction.
    let removed = batch.events.iter().any(|event| {
        matches!(&event.kind, MagicEventKind::ZoneChanged(changes)
            if changes.transitions.iter().any(|change| change.old_object == spell))
    });
    assert_eq!(removed, !protected);
    object_in(game, Some(B), ZoneKind::Graveyard, COUNTER);
    if protected {
        assert_eq!(object_in(game, None, ZoneKind::Stack, DRAW), spell);
        for viewer in [A, B] {
            root_with_graph(game, viewer, |graph| {
                assert_eq!(graph.stack.len(), 1);
            })
            .unwrap();
        }
        let resolution = resolve_top(game, id);
        let mut drawn = 0;
        for event in &resolution.events {
            if let MagicEventKind::CardsDrawn { cards, player, .. } = &event.kind {
                assert_eq!(*player, A);
                drawn += cards.transitions.len();
            }
        }
        assert_eq!(drawn, 4);
    }
    let gain = if protected { 4 } else { 0 };
    assert_eq!(region(game, A, ZoneKind::Hand).len(), hand + gain);
    assert_eq!(region(game, A, ZoneKind::Library).len(), library - gain);
    object_in(game, Some(A), ZoneKind::Graveyard, DRAW);
}

fn check_outcomes(
    game: &mut MagicEngine,
    id: &mut u64,
    held: bool,
    paid: bool,
    retained: Option<&str>,
) {
    for viewer in [A, B] {
        let mut copy = stack_root(game, viewer, held, paid, retained);
        let mut next = 10;
        counter_and_finish(&mut copy, &mut next, held || paid);
    }
    counter_and_finish(game, id, held || paid);
    for viewer in [A, B] {
        root_with_graph(game, viewer, |graph| {
            assert!(graph.stack.is_empty());
            let visible = retained.filter(|_| viewer == B);
            assert_eq!(
                graph.visible_other_hands.len(),
                usize::from(visible.is_some())
            );
            if let Some(card) = visible {
                let seen = &graph.visible_other_hands[0];
                assert_eq!(Some(seen.definition), game.card_pack().id_for_oracle(card));
            }
        })
        .unwrap();
    }
}

#[test]
fn optional_reveal_discloses_only_the_paid_card_and_declining_allows_countering() {
    for paid in [true, false] {
        let (mut game, mut id) = setup(Some(DRAGON), None);
        announce(&mut game, &mut id, Some(DRAGON), paid);
        check_outcomes(&mut game, &mut id, false, paid, paid.then_some(DRAGON));
    }
}

#[test]
fn changing_dragon_control_after_cast_neither_creates_nor_removes_protection() {
    for original in [A, B] {
        let (mut game, mut id) = setup(None, Some(original));
        announce(&mut game, &mut id, None, false);
        let held = original == A;
        for viewer in [A, B] {
            stack_root(&game, viewer, held, false, None);
        }
        let thief = if held { B } else { A };
        if thief == B {
            advance(&mut game, &mut id);
        }
        let dragon = object_in(&game, None, ZoneKind::Battlefield, DRAGON);
        assert!(matches!(
            cast(&mut game, &mut id, thief, DOMINATE),
            MagicOutcome::SuspendedVariables(_)
        ));
        assert!(matches!(choose_x(&mut game, 2), MagicOutcome::Suspended(_)));
        target(&mut game, &mut id, dragon);
        resolve_top(&mut game, &mut id);
        for viewer in [A, B] {
            root_with_graph(&game, viewer, |graph| {
                assert!(graph.battlefield.iter().any(|row| {
                    row.characteristics.controller == Some(thief)
                        && row.representation.card_definition()
                            == game.card_pack().id_for_oracle(DRAGON)
                }));
            })
            .unwrap();
        }
        check_outcomes(&mut game, &mut id, held, false, None);
    }
}

#[test]
fn a_revealed_changeling_can_leave_the_hand_before_the_counter_attempt() {
    let (mut game, mut id) = setup(Some(WINGS), None);
    announce(&mut game, &mut id, Some(WINGS), true);
    stack_root(&game, B, false, true, Some(WINGS));
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert!(matches!(
        cast(&mut game, &mut id, A, WINGS),
        MagicOutcome::Suspended(_)
    ));
    target(&mut game, &mut id, bear);
    resolve_top(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, WINGS);
    check_outcomes(&mut game, &mut id, false, true, None);
}

#[test]
fn a_controlled_permanent_never_pays_the_elected_reveal() {
    let (mut game, mut id) = setup(Some(DRAGON), Some(A));
    assert!(matches!(
        cast(&mut game, &mut id, A, DRAW),
        MagicOutcome::SuspendedVariables(_)
    ));
    assert!(matches!(
        choose_x(&mut game, 1),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut restored = root(&game, A).unwrap();
    for payer in [&mut game, &mut restored] {
        let payment = payer.pending_payment().unwrap();
        let witness = object_in(payer, Some(A), ZoneKind::Hand, DRAGON);
        assert_eq!(payment.sacrifices, [witness]);
        let permanent = object_in(payer, None, ZoneKind::Battlefield, DRAGON);
        let bear = object_in(payer, Some(A), ZoneKind::Hand, BEAR);
        let before = payer.state().canonical_hash();
        for invalid in [permanent, bear] {
            let mut next = payer.pending_command_id().unwrap().0;
            let result = crate::common::submit(
                payer,
                &mut next,
                A,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: vizier_magic_wire::ManaPaymentChoice::AutoPay {
                        sacrifices: vec![invalid],
                    },
                },
            );
            assert!(matches!(result, MagicOutcome::Rejected(_)));
            assert_eq!(payer.state().canonical_hash(), before);
            assert_eq!(payer.pending_payment().unwrap(), payment);
        }
        hidden_wait(payer);
        commit_draw_spell(payer, &mut id, Some(DRAGON));
        stack_root(payer, B, true, true, Some(DRAGON));
    }
}
