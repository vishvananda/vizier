use super::*;
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::{
    PaymentOutcomeScope, PaymentPlanningLimits, SemanticLocation, SemanticRegionHandle,
    SimulationActionKind, plan_recipient_payment,
};
use std::collections::BTreeMap;
use vizier_core::Hash256;

fn checkpoint(engine: &MagicEngine) -> crate::RecipientCheckpoint {
    let scope = StreamScope {
        session: engine.match_id().0,
        recipient: PlayerId(1),
        rules: engine.pack.ruleset().hash(),
        content: engine.pack.canonical_hash(),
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
    engine
        .recipient_checkpoint(PlayerId(1), cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}

fn recommend(
    engine: MagicEngine,
    board: &[&str],
    hand: &[&str],
    spell: &str,
) -> crate::RecipientPaymentReport {
    recommend_with_limits(engine, board, hand, spell, PaymentPlanningLimits::default())
}

fn recommend_with_limits(
    engine: MagicEngine,
    board: &[&str],
    hand: &[&str],
    spell: &str,
    limits: PaymentPlanningLimits,
) -> crate::RecipientPaymentReport {
    let pack = engine.pack.clone();
    let decks = BTreeMap::from([
        (
            PlayerId(1),
            board
                .iter()
                .chain(hand)
                .map(|name| pack.id_for_name(name).unwrap())
                .collect(),
        ),
        (
            PlayerId(2),
            vec![pack.id_for_name("Island").unwrap(); board.len() + hand.len()],
        ),
    ]);
    let checkpoint = checkpoint(&engine);
    let cast = engine.semantic_legal_actions(1024).unwrap().actions.into_iter().find(|action| {
        if !matches!(action.kind, SimulationActionKind::Cast(_)) { return false; }
        let (_, command) = engine.semantic_dispatch(action, ActorId(1), ClientCommandId(9000)).unwrap();
        matches!(command, MagicCommand::CastSpell { object } if engine.card_definition(object) == pack.id_for_name(spell))
    }).expect("offered spell");
    // The planner owns only this recipient checkpoint and the declared decks.
    // No authoritative engine survives the call boundary.
    drop(engine);
    let prefix = [cast];
    plan_recipient_payment(
        &pack,
        &checkpoint.search_request(&decks, &prefix, 1, [8; 32]),
        limits,
    )
    .expect("recipient payment")
}

#[test]
fn recipient_payment_keeps_follow_up_color_after_host_is_dropped() {
    let board = ["Island", "Plains"];
    let hand = ["Small Artifact", "Reconstruction"];
    let engine = engine(&board, &hand);
    let report = recommend(engine, &board, &hand, "Small Artifact");
    let plan = report.plan.expect("plan");
    assert_eq!(plan.life_after, 20);
    assert_eq!(plan.opportunities.expect("forecast").affordable, 1);
    assert!(!plan.assumes_no_responses);
    assert!(!plan.changed_from_announcement);
    assert!(report.candidates >= 2);
    assert!(matches!(
        plan.decision.steps.as_slice(),
        [step] if matches!(step.kind, SimulationActionKind::Pay(_))
    ));
}

/// How many sources the plan's one payment activates.
fn sources(plan: &crate::RecipientPaymentPlan) -> usize {
    match plan.decision.steps.as_slice() {
        [step] => match &step.kind {
            SimulationActionKind::Pay(selection) => selection.sources.len(),
            kind => panic!("a payment: {kind:?}"),
        },
        steps => panic!("one payment: {steps:?}"),
    }
}

#[test]
fn recipient_payment_simulates_venom_without_resolving_the_announced_spell() {
    let board = ["Island", "Psychic Venom"];
    let hand = ["Small Artifact"];
    let mut engine = engine(&board, &hand);
    let land = named(&engine, ZoneKind::Battlefield, "Island")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, land);
    let report = recommend(engine, &board, &hand, "Small Artifact");
    let plan = report.plan.expect("venom is payable");
    assert_eq!(plan.life_after, 18);
    assert!(plan.assumes_no_responses);
    assert_eq!(sources(&plan), 1);
}

#[test]
fn cost_boundary_does_not_resolve_payment_triggers_or_rank_future_castability() {
    let board = ["Island", "Psychic Venom"];
    let hand = ["Small Artifact"];
    let mut engine = engine(&board, &hand);
    let land = named(&engine, ZoneKind::Battlefield, "Island")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, land);
    let forecast = recommend(engine.clone(), &board, &hand, "Small Artifact");
    let boundary = recommend_with_limits(
        engine,
        &board,
        &hand,
        "Small Artifact",
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    );
    let plan = boundary.plan.expect("atomic payment completes");
    assert_eq!(plan.life_after, 20, "Venom is still an unresolved trigger");
    assert!(!plan.assumes_no_responses);
    assert_eq!(
        plan.opportunities, None,
        "unevaluated, not zero opportunities"
    );
    assert_eq!(sources(&plan), 1);
    assert!(!boundary.truncated);
    assert!(
        boundary.nodes < forecast.nodes,
        "no speculative pass/resolve work"
    );
    assert_eq!(forecast.plan.expect("forecast").life_after, 18);
}

#[test]
fn recipient_payment_preserves_an_affordable_activated_ability() {
    let board = ["Island", "Plains", "Blue Device"];
    let hand = ["Small Artifact"];
    let report = recommend(engine(&board, &hand), &board, &hand, "Small Artifact");
    assert_eq!(
        report
            .plan
            .expect("plan")
            .opportunities
            .expect("forecast")
            .affordable,
        1
    );
}

#[test]
fn recipient_payment_runs_finite_prevention_through_the_rules_engine() {
    let board = ["Island", "Psychic Venom"];
    let hand = ["Small Artifact"];
    let mut engine = engine(&board, &hand);
    let land = named(&engine, ZoneKind::Battlefield, "Island")[0];
    let aura = named(&engine, ZoneKind::Hand, "Psychic Venom")[0];
    attach(&mut engine, aura, land);
    let effect = engine
        .state
        .effects()
        .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap()[0];
    let event = crate::game::prevention::shield_event(
        engine.rules_query(),
        effect,
        land,
        PlayerId(1),
        crate::game::query::CORE_SPELL_PROGRAM,
        &crate::state::TargetRef::Player(PlayerId(1)),
        1,
    )
    .unwrap();
    let mut metadata = meta(&engine, PlayerId(1), 999);
    metadata.origin = crate::CommandOrigin::System;
    committed(&engine.commit(
        metadata,
        crate::state::RulesSource::Rule(crate::state::RuleTag(1000)),
        vec![event],
    ));
    let report = recommend(engine, &board, &hand, "Small Artifact");
    assert_eq!(report.plan.expect("prevention-aware plan").life_after, 19);
}

#[test]
fn recipient_payment_finds_one_source_before_spending_its_candidate_budget() {
    // Many interchangeable lands made depth-first enumeration reach its limit
    // before trying the single source. Extra sources must not improve a plan.
    let board = [
        "Island", "Island", "Plains", "Plains", "Plains", "Plains", "Plains", "Plains",
    ];
    let hand = ["Small Artifact", "Blue Device", "Two Mana Artifact"];
    let report = recommend(engine(&board, &hand), &board, &hand, "Small Artifact");
    let plan = report.plan.expect("one-mana payment");
    assert_eq!(sources(&plan), 1, "one source");
    assert!(plan.opportunities.expect("forecast").affordable >= 1);
}
