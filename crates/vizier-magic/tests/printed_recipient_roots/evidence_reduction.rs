//! Rules 601.2b, 601.2f, 601.2h, 701.59 and 608.2. One evidence payment
//! can take several cards, and remains private until the cast commits.
use crate::common::{issued, issued_payment_with_picks, pass, region, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{CheckedI64, Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{CastMethod, MagicEventKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentOutcomeScope,
    PaymentPlanningLimits, PuzzleCard, PuzzleSetup, RecipientPaymentFactsSource, SemanticLocation,
    SemanticRegionHandle, SimulationError, Target, TargetSelection, ViewerProjection,
    VisibleManaRequirementKind, prepare_recipient_payment_prefix,
};

const SOURCE: &str = include_str!("evidence_reduction.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "ff387264-31da-4f6b-88c6-2843f56acbda";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";

fn fixture(lands: usize, enough: bool) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
        (CRAB, A, ZoneKind::Graveyard),
        (SHOCK, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Graveyard),
    ];
    if enough {
        rows.push((BEAR, A, ZoneKind::Graveyard));
    }
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield),
        lands,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn begin(game: &mut MagicEngine) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let mut id = 100;
    assert!(matches!(
        issued(game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedVariables(_)
    ));
}

fn payer_root(game: &MagicEngine) -> MagicEngine {
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.pending_variables.is_none());
        assert!(graph.pending_targets.is_none());
        assert!(graph.pending_payment.is_none());
    });
    match observer {
        Ok(copy) => assert!(copy.open_decision().is_none()),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer wait: {error:?}"),
    }
    root(game, A).expect("payer must resume the exact announcement")
}

fn elect(game: &mut MagicEngine, paid: bool) {
    let offer = game.project(A).variable.unwrap();
    assert!(offer.prompt.contains("Collect evidence 6"));
    assert!(offer.prompt.contains("{2} less"));
    assert!(game.project(B).variable.is_none());
    let choice = game.pending_variable_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert!(choice.choose_x(CheckedI64::new(2)).is_none());
    let command = choice.choose_x(CheckedI64::new(i64::from(paid))).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Suspended(_)
    ));
}

fn target(game: &mut MagicEngine) {
    let choice = game.pending_target_decision().unwrap();
    assert_eq!(choice.groups.len(), 2);
    let groups = choice
        .groups
        .iter()
        .zip([BEAR, CRAB])
        .map(|(group, oracle)| {
            let object = object_in(game, None, ZoneKind::Battlefield, oracle);
            assert_eq!(group.legal_targets, [Target::Object(object)]);
            TargetSelection {
                group_id: group.id,
                targets: vec![Target::Object(object)],
                divisions: Vec::new(),
            }
        })
        .collect();
    let command = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups,
    };
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
}

fn evidence(game: &MagicEngine, paid: bool) -> Vec<ObjectId> {
    if !paid {
        return Vec::new();
    }
    [CRAB, BEAR]
        .map(|card| object_in(game, Some(A), ZoneKind::Graveyard, card))
        .to_vec()
}

fn quote(game: &MagicEngine, paid: bool) {
    let scope = StreamScope {
        session: game.match_id().0,
        recipient: A,
        rules: game.card_pack().ruleset().hash(),
        content: game.card_pack().canonical_hash(),
        schema: CURSOR_SCHEMA,
    };
    let cursor = ObservationCursor::new(
        scope,
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let original = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&original).unwrap();
    let view = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(original, view);
    let offer = view.view().payment.as_ref().unwrap();
    assert_eq!(offer.sacrifices.len(), if paid { 3 } else { 0 });
    assert!(
        offer
            .sacrifices
            .iter()
            .all(|item| item.label == "Collect evidence")
    );
    let pending = game.pending_payment().unwrap();
    let picks: Vec<_> = evidence(game, paid)
        .iter()
        .map(|card| {
            let index = pending.sacrifices.iter().position(|id| id == card).unwrap();
            offer.sacrifices[index].id
        })
        .collect();
    let recipient = view.recipient();
    let facts = RecipientPaymentFactsSource;
    let request = recipient.search_request(&facts, &[], 1, [0; 32]);
    for count in 0..=picks.len() {
        let prefix = prepare_recipient_payment_prefix(
            game.card_pack(),
            &request,
            view.view(),
            &picks[..count],
            PaymentPlanningLimits {
                outcome_scope: PaymentOutcomeScope::CostBoundary,
                work_per_transition: 4096,
                ..PaymentPlanningLimits::default()
            },
        )
        .unwrap();
        assert_eq!(
            prefix.selected.additional_costs_complete,
            count == picks.len()
        );
        assert_eq!(prefix.selected.remaining, offer.remaining);
        let amount = |kind| {
            offer
                .remaining
                .iter()
                .filter(|r| r.kind == kind)
                .map(|r| r.amount)
                .sum::<i64>()
        };
        assert_eq!(
            amount(VisibleManaRequirementKind::Generic),
            if paid { 1 } else { 3 }
        );
        assert_eq!(amount(VisibleManaRequirementKind::Green), 1);
        assert_eq!(offer.remaining.len(), 2);
    }
}

fn pay(game: &mut MagicEngine, paid: bool) {
    let pending = game.pending_payment().unwrap();
    let picks = evidence(game, paid);
    let command = game.pending_command_id().unwrap();
    let MagicOutcome::Committed(batch) = issued_payment_with_picks(game, &pending, command, &picks)
    else {
        panic!("expected payment to commit");
    };
    let collections = batch
        .events
        .iter()
        .filter(|event| {
            matches!(
                event.kind,
                MagicEventKind::EvidenceCollected { player: A, .. }
            )
        })
        .count();
    assert_eq!(collections, usize::from(paid));
    assert_eq!(
        region(game, A, ZoneKind::Graveyard).len(),
        if paid { 1 } else { 3 }
    );
    assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 1);
    if paid {
        for oracle in [CRAB, BEAR] {
            object_in(game, None, ZoneKind::Exile, oracle);
        }
    }
    object_in(game, Some(A), ZoneKind::Graveyard, SHOCK);
    check_stack(game, paid);
}

fn check_stack(game: &MagicEngine, paid: bool) {
    let object = object_in(game, None, ZoneKind::Stack, SPELL);
    let flow = game.state().active_flow_context().unwrap();
    let (_, row) = flow.objects().find(|(id, _)| *id == object).unwrap();
    let ObjectRole::Spell(spell) = &row.role else {
        panic!("expected a spell");
    };
    assert_eq!(spell.cast_via, CastMethod::Normal);
    assert_eq!(
        spell.choices.ordered_objects.len(),
        if paid { 2 } else { 0 }
    );
    assert_eq!(spell.cost.reductions.len(), usize::from(paid));
    if paid {
        assert_eq!(spell.cost.reductions[0].amount.get(), 2);
    }
}

fn check_damage(game: &MagicEngine) {
    let attacker = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let victim = object_in(game, None, ZoneKind::Battlefield, CRAB);
    let current = game.current_characteristics(attacker).unwrap();
    assert_eq!(current.power.unwrap().get(), 4);
    let flow = game.state().active_flow_context().unwrap();
    let (_, row) = flow.objects().find(|(id, _)| *id == victim).unwrap();
    let ObjectRole::Permanent(permanent) = &row.role else {
        panic!("creature should survive");
    };
    assert_eq!(permanent.damage.marked.get(), 4);
    object_in(game, Some(A), ZoneKind::Graveyard, SPELL);
}

#[test]
fn evidence_and_full_cost_resume_in_independent_recipient_roots() {
    let initial = fixture(4, true);
    for viewer in [A, B] {
        root(&initial, viewer).unwrap();
    }
    for paid in [false, true] {
        let mut game = initial.clone();
        begin(&mut game);
        let mut variables = payer_root(&game);
        elect(&mut variables, paid);
        elect(&mut game, paid);
        let mut targets = payer_root(&game);
        target(&mut targets);
        target(&mut game);
        let mut payment = payer_root(&game);
        quote(&game, paid);
        pay(&mut payment, paid);
        pay(&mut game, paid);
        for viewer in [A, B] {
            let mut stack = root(&game, viewer).unwrap();
            check_stack(&stack, paid);
            let mut id = 500;
            resolve(&mut stack, &mut id);
            check_damage(&stack);
        }
        let mut id = 101;
        resolve(&mut game, &mut id);
        check_damage(&game);
        for viewer in [A, B] {
            check_damage(&root(&game, viewer).unwrap());
        }
    }
}

#[test]
fn evidence_offer_requires_both_resources_and_rejects_invalid_subsets_atomically() {
    let mut full_price = fixture(4, false);
    begin(&mut full_price);
    let choice = payer_root(&full_price).pending_variable_decision().unwrap();
    assert!(choice.choose_x(CheckedI64::new(1)).is_none());
    assert!(choice.choose_x(CheckedI64::ZERO).is_some());

    let mut game = fixture(2, true);
    begin(&mut game);
    let choice = payer_root(&game).pending_variable_decision().unwrap();
    assert!(choice.choose_x(CheckedI64::ZERO).is_none());
    elect(&mut game, true);
    target(&mut game);
    let mut copy = payer_root(&game);
    let forged = root_with_graph(&game, A, |graph| {
        graph.pending_payment.as_mut().unwrap().remaining.clear();
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    let payment = copy.pending_payment().unwrap();
    let crab = object_in(&copy, Some(A), ZoneKind::Graveyard, CRAB);
    let other = object_in(&copy, Some(B), ZoneKind::Graveyard, BEAR);
    assert!(!payment.sacrifices.contains(&other));
    for sacrifices in [vec![crab], vec![crab, crab], vec![crab, other]] {
        let mut refused = copy.clone();
        let before = refused.state().clone();
        let mut id = refused.pending_command_id().unwrap().0;
        let command = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay { sacrifices },
        };
        assert!(matches!(
            submit(&mut refused, &mut id, A, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(refused.state(), &before);
        assert_eq!(refused.pending_payment().as_ref(), Some(&payment));
    }
    pay(&mut copy, true);
}
