use super::*;

const MANA_BODY: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000715","name":"Mana body","layout":"normal","mana_cost":"{W}","type_line":"Creature","power":"1","toughness":"1","oracle_text":"{T}: Add {G}."}"#;

fn prepared(fixture: &Fixture, limits: PaymentPlanningLimits) -> RecipientPreparedOffer {
    let view = fixture.view();
    prepare_recipient_interactions(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [6; 32]),
        view.view(),
        limits,
    )
    .expect("provisional preparation")
    .payments
    .into_iter()
    .next()
    .expect("activated offer")
}

fn mana_fixture(name: &str, bodies: usize) -> Fixture {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{MANA_BODY}")).expect("pack");
    let battlefield: Vec<_> = [name, "Mana body"]
        .into_iter()
        .chain(std::iter::repeat_n("Body", bodies))
        .collect();
    Fixture::with_pack(pack, &[], &battlefield)
}

fn comparison(fixture: &Fixture, pay: &SimulationAction) -> Hash256 {
    let view = fixture.view();
    let (root, _) = crate::game::analysis::recipient_payment::materialize_position(
        &fixture.engine.pack,
        &view
            .recipient()
            .search_request(&fixture.decks, &[], 1, [6; 32]),
        PaymentPlanningLimits::default(),
    )
    .expect("recipient root");
    let super::PaymentTransition::Complete { position, .. } =
        root.fork_after(pay, 65_536).expect("whole payment")
    else {
        panic!("complete whole payment")
    };
    crate::game::analysis::recipient_payment_comparison::key(&root, pay, &position, view.view())
        .expect("complete cost comparison")
}

fn permanent_lineage(view: &crate::MagicView, handle: u64) -> u64 {
    view.battlefield
        .iter()
        .find(|row| row.handle == handle)
        .expect("permitted identity")
        .lineage
}

fn rebound_costs(
    before: &crate::MagicView,
    after: &crate::MagicView,
    handles: &[AnalysisHandle],
) -> Vec<u64> {
    handles
        .iter()
        .map(|handle| {
            let lineage = permanent_lineage(before, handle.0);
            let actual = after
                .battlefield
                .iter()
                .find(|row| row.lineage == lineage)
                .expect("payment identity")
                .handle;
            after
                .payment
                .as_ref()
                .expect("payment")
                .sacrifices
                .iter()
                .find(|offer| offer.object == actual)
                .expect("actual cost offer")
                .id
        })
        .collect()
}

#[test]
fn provisional_counted_costs_explore_choices_that_preserve_the_only_mana_source() {
    let name = "Tap owner";
    let mut fixture = mana_fixture(name, 2);
    let before = fixture.engine.serialization_record();
    let view = fixture.view();
    let mana = view
        .view()
        .battlefield
        .iter()
        .find(|row| {
            row.definition
                == crate::VisiblePermanentDefinition::Card(
                    fixture
                        .engine
                        .pack
                        .id_for_name("Mana body")
                        .expect("mana definition"),
                )
        })
        .expect("mana body")
        .handle;
    let result = prepared(&fixture, PaymentPlanningLimits::default());
    assert!(
        result.comparison_key.is_some(),
        "{name}: {:?}",
        result.report
    );
    let report = result.report.expect("supported cost preview");
    let plan = report.plan.expect("payable representative cost");
    assert_eq!(plan.decision.steps.len(), 1);
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("one whole Pay");
    };
    assert_eq!(selection.sacrifices.len(), 2);
    assert!(!selection.sacrifices.contains(&AnalysisHandle(mana)));
    assert_eq!(selection.sources.len(), 1);
    assert_eq!(selection.sources[0].source, AnalysisHandle(mana));
    assert_eq!(fixture.engine.serialization_record(), before);
    // A first-legal-object policy would consume the only mana source.
    fixture.activate(name);
    let payment = fixture.view();
    let costs = &payment.view().payment.as_ref().expect("payment").sacrifices;
    let picks = rebound_costs(view.view(), payment.view(), &selection.sacrifices);
    assert_eq!(
        permanent_lineage(payment.view(), costs[0].object),
        permanent_lineage(view.view(), mana)
    );
    let actual = fixture
        .plan(&picks)
        .expect("chosen costs")
        .plan
        .expect("payable");
    assert_eq!(
        Some(comparison(&fixture, &actual.decision.steps[0])),
        result.comparison_key
    );
    assert!(
        fixture
            .plan(&[costs[0].id, costs[1].id])
            .expect("legal chosen costs")
            .plan
            .is_none()
    );
}

#[test]
fn distinct_object_cost_choices_have_distinct_comparison_keys() {
    let mut fixture = Fixture::with_pack(
        pack(),
        &[],
        &["Sacrifice owner", "Body", "Body", "Body", "Forest"],
    );
    fixture.activate("Sacrifice owner");
    let view = fixture.view();
    let costs = &view.view().payment.as_ref().expect("payment").sacrifices;
    let left = fixture
        .plan(&[costs[0].id, costs[1].id])
        .expect("left")
        .plan
        .expect("payable");
    let right = fixture
        .plan(&[costs[1].id, costs[2].id])
        .expect("right")
        .plan
        .expect("payable");
    assert_ne!(
        comparison(&fixture, &left.decision.steps[0]),
        comparison(&fixture, &right.decision.steps[0])
    );
}

#[test]
fn provisional_sacrifice_can_use_mana_before_sacrificing_its_source() {
    let fixture = mana_fixture("Sacrifice owner", 1);
    let before = fixture.engine.serialization_record();
    let result = prepared(&fixture, PaymentPlanningLimits::default());
    assert!(result.comparison_key.is_some(), "{:?}", result.report);
    let plan = result
        .report
        .expect("sacrifice domain")
        .plan
        .expect("payable");
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole Pay");
    };
    assert_eq!(selection.sacrifices.len(), 2);
    assert_eq!(selection.sources.len(), 1);
    assert!(selection.sacrifices.contains(&selection.sources[0].source));
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn provisional_cost_exhaustion_is_distinct_from_an_insufficient_budget() {
    let fixture = mana_fixture("Tap owner", 1);
    let before = fixture.engine.serialization_record();
    let report = prepared(&fixture, PaymentPlanningLimits::default())
        .report
        .expect("cost domain");
    assert!(report.plan.is_none());
    assert!(
        !report.truncated,
        "all choices consume the only mana source"
    );
    let report = prepared(
        &fixture,
        PaymentPlanningLimits {
            nodes: 1,
            ..PaymentPlanningLimits::default()
        },
    )
    .report
    .expect("bounded preview");
    assert!(report.plan.is_none());
    assert!(
        report.truncated,
        "budget expiry cannot establish unpayability"
    );
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn whole_payment_rejects_reusing_a_mana_tap_for_an_additional_tap_cost() {
    let mut fixture = mana_fixture("Tap owner", 1);
    let payment = fixture.activate("Tap owner");
    let before = fixture.engine.state.canonical_hash();
    let cursor = fixture.engine.in_flight.clone();
    let pending = fixture.engine.pending_payment();
    let outcome = fixture.driver.submit(
        &mut fixture.engine,
        PlayerId(1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: payment.sources,
                sacrifices: payment.sacrifices,
                ..Default::default()
            }),
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    assert_eq!(fixture.engine.state.canonical_hash(), before);
    assert_eq!(fixture.engine.in_flight, cursor);
    assert_eq!(fixture.engine.pending_payment(), pending);
    assert!(fixture.engine.batches.is_empty());
}

#[test]
fn provisional_graveyard_exile_uses_a_complete_single_graveyard_cost() {
    let fixture = Fixture::with_zones(
        pack(),
        &[
            ("Night Soil", PlayerId(1), ZoneKind::Battlefield),
            ("Forest", PlayerId(1), ZoneKind::Battlefield),
            ("Body", PlayerId(1), ZoneKind::Graveyard),
            ("Body", PlayerId(1), ZoneKind::Graveyard),
            ("Body", PlayerId(2), ZoneKind::Graveyard),
        ],
    );
    let before = fixture.engine.serialization_record();
    let result = prepared(&fixture, PaymentPlanningLimits::default());
    assert!(result.comparison_key.is_some(), "{:?}", result.report);
    let plan = result
        .report
        .expect("exile domain")
        .plan
        .expect("payable exile");
    let SimulationActionKind::Pay(selection) = &plan.decision.steps[0].kind else {
        panic!("whole Pay");
    };
    let view = fixture.view();
    let own = &view
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .expect("own graveyard")
        .cards;
    assert_eq!(selection.sacrifices.len(), 2);
    assert!(
        selection
            .sacrifices
            .iter()
            .all(|handle| own.iter().any(|row| row.handle == handle.0))
    );
    assert_eq!(selection.sources.len(), 1);
    assert_eq!(fixture.engine.serialization_record(), before);
}

#[test]
fn a_complete_thirty_two_part_selection_can_commit_without_a_thirty_third_part() {
    let source = CARDS.replace("{1}, Tap two", "{0}, Tap 32");
    let pack = CardPack::from_json_lines(&source).expect("32-object cost");
    let battlefield: Vec<_> = std::iter::once("Tap owner")
        .chain(std::iter::repeat_n("Body", 32))
        .collect();
    let mut fixture = Fixture::with_pack(pack, &[], &battlefield);
    fixture.activate("Tap owner");
    let view = fixture.view();
    let picks: Vec<_> = view
        .view()
        .payment
        .as_ref()
        .expect("payment")
        .sacrifices
        .iter()
        .map(|offer| offer.id)
        .collect();
    assert_eq!(picks.len(), 32);
    let before = fixture.engine.serialization_record();
    let report = fixture.plan(&picks).expect("complete selected costs");
    let plan = report.plan.expect("32 parts can pay");
    assert_eq!(plan.decision.steps.len(), 1);
    assert!(
        matches!(&plan.decision.steps[0].kind, SimulationActionKind::Pay(selection)
        if selection.sacrifices.len() == 32 && selection.sources.is_empty())
    );
    assert_eq!(fixture.engine.serialization_record(), before);
}
