use super::recipient_payment_prefix_tests::Fixture;
use crate::{CardPack, SimulationActionKind};
use vizier_core::PlayerId;

fn fixture(symbol: &str, source: bool) -> Fixture {
    let text = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-00000000f910","name":"Generic Life Activation","layout":"normal","type_line":"Artifact Creature — Construct","oracle_text":"{symbol}: This creature gets +1/+0 until end of turn.","power":"1","toughness":"3"}}
{{"oracle_id":"00000000-0000-4000-8000-00000000f911","name":"Generic Mana Source","layout":"normal","type_line":"Artifact","oracle_text":"{{T}}: Add {{R}}."}}"#
    );
    let pack = CardPack::from_json_lines(&text).expect("typed Oracle cost");
    let board = if source {
        vec!["Generic Life Activation", "Generic Mana Source"]
    } else {
        vec!["Generic Life Activation"]
    };
    Fixture::with_pack(pack, &[], &board)
}

pub(super) fn every_color_life_payment_is_planned_and_committed_from_recipient_state() {
    for symbol in ["{W/P}", "{U/P}", "{B/P}", "{R/P}", "{G/P}"] {
        let mut fixture = fixture(symbol, false);
        let payment = fixture.activate("Generic Life Activation");
        let before = fixture.engine.serialization_record();
        let view = fixture.view();
        assert!(
            view.view()
                .payment
                .as_ref()
                .unwrap()
                .phyrexian_life_available
                .is_available()
        );
        assert!(fixture.engine.project(PlayerId(2)).payment.is_none());
        let report = fixture.plan(&[]).expect("independent recipient planner");
        assert!(!report.truncated, "{symbol}");
        let plan = report.plan.expect("life branch");
        assert_eq!(plan.life_after, 18);
        assert!(
            matches!(plan.decision.steps.as_slice(), [action] if matches!(&action.kind, SimulationActionKind::Pay(selection) if selection.phyrexian_life > 0 && selection.sources.is_empty()))
        );
        assert_eq!(
            fixture.engine.serialization_record(),
            before,
            "planning is read only"
        );
        let selection = fixture
            .engine
            .phyrexian_payment_selection(PlayerId(1))
            .unwrap();
        fixture.pay(&payment, selection);
        assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 18);
    }
}

pub(super) fn recipient_life_payment_keeps_the_generic_mana_source_binding() {
    let mut fixture = fixture("{1}{R/P}", true);
    let payment = fixture.activate("Generic Life Activation");
    let report = fixture.plan(&[]).expect("recipient source plus life");
    assert!(!report.truncated);
    let plan = report.plan.expect("mixed payment");
    assert_eq!(plan.life_after, 18);
    assert!(
        matches!(plan.decision.steps.as_slice(), [action] if matches!(&action.kind, SimulationActionKind::Pay(selection) if selection.phyrexian_life > 0 && selection.sources.len() == 1))
    );
    let selection = fixture
        .engine
        .phyrexian_payment_selection(PlayerId(1))
        .unwrap();
    assert_eq!(selection.sources.len(), 1);
    fixture.pay(&payment, selection);
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 18);
}

pub(super) fn repeated_symbols_offer_full_life_and_exact_mixed_payment() {
    let mut fixture = fixture("{R/P}{R/P}", true);
    let payment = fixture.activate("Generic Life Activation");
    let selections = fixture
        .engine
        .phyrexian_payment_selections(PlayerId(1))
        .unwrap();
    assert!(
        selections
            .iter()
            .any(|selection| selection.phyrexian_life == 4 && selection.sources.is_empty())
    );
    let mixed = selections
        .into_iter()
        .find(|selection| selection.phyrexian_life == 2 && selection.sources.len() == 1)
        .expect("one symbol paid with mana, one with life");
    let report = fixture.plan(&[]).expect("independent mixed payment");
    assert!(!report.truncated);
    let plan = report.plan.expect("mixed life option");
    assert_eq!(plan.life_after, 18);
    assert!(
        matches!(plan.decision.steps.as_slice(), [action] if matches!(&action.kind, SimulationActionKind::Pay(selection) if selection.phyrexian_life == 2 && selection.sources.len() == 1))
    );
    fixture.pay(&payment, mixed);
    assert_eq!(fixture.engine.project(PlayerId(1)).players[0].life, 18);
}
