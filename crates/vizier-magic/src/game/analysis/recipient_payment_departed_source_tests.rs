//! The payment planner keeps the facts of an attack while it also retains the
//! departed spell that made a damage effect (rules 508.5, 615.1).

use vizier_core::{Hash256, MatchId, PlayerId};

use crate::game::test_support::{Driver, engine_with_card_source_and_opening, object_in};
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{EffectKind, MagicEventKind, RuleTag, RulesSource, TypedValue, ZoneKind};
use crate::{
    CommandOrigin, MagicCommand, MagicEngine, MagicOutcome, PaymentOutcomeScope,
    PaymentPlanningLimits, RecipientPaymentFactsSource, SemanticLocation, SemanticRegionHandle,
    Target, ViewerProjection, plan_recipient_payment_with_picks,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SHIELD: &str = "00000000-0000-4000-8000-000000009911";
const BOLT: &str = "00000000-0000-4000-8000-000000009912";
const ATTACKER: &str = "00000000-0000-4000-8000-000000009913";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

/// Season of the Witch is in no deck. It asks whether a creature could attack,
/// so the pack records who attacked whom.
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000009911","name":"Generic Color Shield","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Prevent all damage that black sources and red sources would deal this turn."}
{"oracle_id":"00000000-0000-4000-8000-000000009912","name":"Generic Bolt","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Generic Bolt deals 2 damage to any target.","colors":["R"]}
{"oracle_id":"00000000-0000-4000-8000-000000009913","name":"Generic Hasty Bear","layout":"normal","mana_cost":"{G}","type_line":"Creature","oracle_text":"Haste","power":"2","toughness":"2","keywords":["Haste"],"colors":["G"]}
{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","produced_mana":["R"]}
{"oracle_id":"307813c5-c3a8-46c5-8ed4-3b244dd169dc","name":"Season of the Witch","layout":"normal","mana_cost":"{B}{B}{B}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, sacrifice this enchantment unless you pay 2 life.\nAt the beginning of the end step, destroy all untapped creatures that didn't attack this turn, except for creatures that couldn't attack."}"#;

/// A attacks B, B casts the shield, and A is asked to pay for a spell.
fn pending_payment() -> MagicEngine {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"departed-source1"),
        CARDS,
        &[BOLT, ATTACKER, MOUNTAIN],
        &[SHIELD, MOUNTAIN, MOUNTAIN],
        3,
    );
    let requests = [ATTACKER, MOUNTAIN].map(|oracle| {
        let object = object_in(&engine, Some(A), ZoneKind::Hand, oracle);
        crate::game::zone_move::plan(
            &engine,
            &crate::state::TargetRef::Object(object),
            engine.location(ZoneKind::Battlefield, None),
            A,
        )
        .expect("legal move")
        .expect("present object")
    });
    let batch = engine.zone_batch(&requests).expect("moves");
    let mut driver = Driver::new();
    let mut setup = driver.meta(&engine, A);
    setup.origin = CommandOrigin::System;
    let outcome = engine.commit(
        setup,
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;

    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    let attacker = object_in(&engine, None, ZoneKind::Battlefield, ATTACKER);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::DeclareAttackers {
            attackers: vec![attacker],
            defender: B,
            attacker_defenders: Vec::new(),
            bands: Vec::new(),
        },
    );
    driver.pass_holder(&mut engine);
    let shield = object_in(&engine, Some(B), ZoneKind::Hand, SHIELD);
    driver.commit(&mut engine, B, MagicCommand::CastSpell { object: shield });
    driver.resolve(&mut engine);

    let bolt = object_in(&engine, Some(A), ZoneKind::Hand, BOLT);
    let outcome = driver.submit(
        &mut engine,
        A,
        MagicCommand::CastSpell { object: bolt },
        String::new(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("target decision: {outcome:?}");
    };
    let target = decision
        .choose_single(Target::Player(B))
        .expect("legal target");
    let outcome = driver.submit(&mut engine, A, target, String::new());
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    engine
}

#[test]
fn a_departed_damage_effect_source_keeps_the_payment_plan_during_an_attack() {
    let engine = pending_payment();
    // Both conditions of the fault hold: the attack is recorded on the player,
    // and the effect of the departed spell is active.
    assert!(
        engine
            .player(A)
            .expect("player")
            .designations
            .iter()
            .any(|record| record.value == TypedValue::Player(B))
    );
    assert!(
        engine
            .rules_query()
            .effects()
            .any(|(_, effect)| matches!(effect.kind, EffectKind::Prevention(_)))
    );
    let mut projection = ViewerProjection::for_player_view(A, 1);
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: A,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .expect("player view");
    let facts = RecipientPaymentFactsSource;
    let report = plan_recipient_payment_with_picks(
        engine.card_pack(),
        &view.recipient().search_request(&facts, &[], 1, [0; 32]),
        view.view(),
        &[],
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            work_per_transition: 4096,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("the planner has every fact that it reads");
    assert!(report.plan.is_some());
}
