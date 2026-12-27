//! All captured-subject query families coexist with unlinked payment sources.
use super::*;

#[test]
fn private_payment_with_retained_mana_preserves_captured_rule_families() {
    use vizier_rules::CapturedRuleKind as Rule;
    directed_attack_rule_preserves_recipient_payment_roots();
    for (rule, player) in [
        (Rule::AttackIfAble, false),
        (Rule::AttackIfAble, true),
        (Rule::CantAttack, false),
        (Rule::CantAttack, true),
        (Rule::CantBlock, false),
        (Rule::CantBlockSource, false),
        (Rule::ControlBlockers, true),
        (Rule::ControlOpposingBlockers, true),
        (Rule::CastSpellsAsThoughFlash, true),
        (Rule::CantRegenerate, false),
        (Rule::CantRegenerateDamagedBySource, false),
        (Rule::CantPreventOrRedirectDamageToObject, false),
        (Rule::ExileDamagedBySourceInsteadOfDying, false),
    ] {
        let first = captured_rule_payment(rule, player, "Forest", false);
        let second = captured_rule_payment(rule, player, "Mountain", false);
        assert_eq!(first, second, "private twins: {rule:?}, player={player}");
    }
}

fn captured_rule_payment(
    rule: vizier_rules::CapturedRuleKind,
    player_subject: bool,
    opponent: &str,
    directed: bool,
) -> (crate::PlayerView, crate::SimulationDecision) {
    use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
    use vizier_rules::DurationKind;

    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .unwrap();
    let card = |name: &str, owner, zone| crate::PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card("Grizzly Bears", PlayerId(1), ZoneKind::Hand),
        card("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
        card("Black Lotus", PlayerId(1), ZoneKind::Battlefield),
    ];
    cards.extend((0..40).map(|_| card(opponent, PlayerId(2), ZoneKind::Library)));
    let mut fixture = Fixture::with_cards(pack, cards);
    let lotus = fixture
        .engine
        .available_mana_abilities(PlayerId(1))
        .into_iter()
        .find(|ability| ability.mana_kind == Some(ManaKind::Green.into()))
        .unwrap();
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            10,
            MagicCommand::ActivateManaAbility { activation: lotus },
        ),
        MagicOutcome::Committed(_)
    ));
    let source = fixture.engine.player(PlayerId(1)).unwrap().mana[0]
        .source
        .clone();
    assert!(matches!(source, ObjectReference::LastKnown(_)));
    let bear = fixture
        .engine
        .objects_in(fixture.engine.location(ZoneKind::Battlefield, None))[0];
    let effect = create(
        &fixture.engine,
        QueryEffectRequest {
            id: fixture
                .engine
                .state
                .effects()
                .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
                .unwrap()[0],
            source: &source,
            controller: if rule == vizier_rules::CapturedRuleKind::CastSpellsAsThoughFlash {
                PlayerId(1)
            } else {
                PlayerId(2)
            },
            program: vizier_content_magic::ProgramId::from_index(0),
            subject: if directed {
                Subject::DirectedAttack(ObjectReference::Live(bear), PlayerId(2))
            } else if player_subject {
                Subject::Player(PlayerId(1))
            } else {
                Subject::Object(ObjectReference::Live(bear))
            },
            duration: DurationKind::UntilEndOfTurn,
            rule,
        },
    )
    .unwrap()
    .unwrap();
    assert!(matches!(
        fixture.engine.commit(
            crate::game::test_support::Driver::new().meta(&fixture.engine, PlayerId(1)),
            crate::state::RulesSource::Rule(crate::state::RuleTag(998)),
            vec![effect],
        ),
        MagicOutcome::Committed(_)
    ));

    let view = fixture.view();
    let graph = view.recipient().graph();
    assert_eq!(graph.players[0].mana.len(), 1);
    assert_eq!(graph.effects.len(), 1);
    let facts = RecipientPaymentFacts::from_view(
        fixture.engine.card_pack(),
        graph,
        view.recipient().knowledge(),
        view.recipient().rights(),
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_payment_facts_with_bindings(
        MatchId([97; 16]),
        [97; 32],
        fixture.engine.card_pack().clone(),
        graph,
        &facts,
    )
    .unwrap();
    let rebound = crate::HypotheticalPosition::new(root, 97, bindings)
        .into_semantic_position()
        .unwrap();
    assert_eq!(
        rebound.references(PlayerId(1)).unwrap().effects,
        graph.effects
    );
    let before = fixture.engine.serialization_record();
    let request = view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let prepared = prepare_recipient_interactions(
        fixture.engine.card_pack(),
        &request,
        view.view(),
        PaymentPlanningLimits {
            outcome_scope: PaymentOutcomeScope::CostBoundary,
            ..PaymentPlanningLimits::default()
        },
    )
    .expect("private payment beside attack restriction");
    let plan = prepared
        .payments
        .into_iter()
        .find_map(|offer| offer.report.ok()?.plan)
        .expect("whole payment beside captured rule");
    assert_eq!(fixture.engine.serialization_record(), before);
    let payment = fixture.cast("Grizzly Bears");
    let pending_view = fixture.view();
    let request = pending_view
        .recipient()
        .search_request(&CostFactsOnly, &[], 1, [97; 32]);
    let limits = PaymentPlanningLimits {
        outcome_scope: PaymentOutcomeScope::CostBoundary,
        ..Default::default()
    };
    let picks = pending_view
        .view()
        .payment
        .as_ref()
        .unwrap()
        .floating
        .iter()
        .take(2)
        .map(|offer| offer.id)
        .collect::<Vec<_>>();
    let prefix = prepare_recipient_payment_prefix(
        fixture.engine.card_pack(),
        &request,
        pending_view.view(),
        &picks,
        limits,
    )
    .expect("selected floating-mana prefix");
    assert!(prefix.selected.remaining.is_empty());
    let whole = plan_recipient_payment_with_picks(
        fixture.engine.card_pack(),
        &request,
        pending_view.view(),
        &picks,
        limits,
    )
    .expect("whole Pay")
    .plan
    .expect("payable");
    assert_eq!(whole.life_after, plan.life_after);
    assert!(matches!(
        submit(
            &mut fixture.engine,
            PlayerId(1),
            1,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::auto_pay(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        fixture.engine.player(PlayerId(1)).unwrap().life.get(),
        whole.life_after
    );
    assert_eq!(
        fixture
            .engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.amount.get())
            .sum::<i64>(),
        1
    );
    (view, plan.decision)
}

fn directed_attack_rule_preserves_recipient_payment_roots() {
    use vizier_rules::CapturedRuleKind;
    assert_eq!(
        captured_rule_payment(CapturedRuleKind::AttackIfAble, false, "Forest", true),
        captured_rule_payment(CapturedRuleKind::AttackIfAble, false, "Mountain", true),
    );
}
