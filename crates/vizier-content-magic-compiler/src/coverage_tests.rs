use crate::{CardCoverage, CompiledCard, CoverageStatus, UnsupportedReason, default_ruleset};

fn vanilla_bear(mana_cost: &str) -> Result<CompiledCard, Box<CardCoverage>> {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c057",
        "name": "Cost Witness",
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": "Creature — Bear",
        "power": "2",
        "toughness": "2",
    });
    crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().expect("ruleset"))
}

fn unpayable_details(coverage: &CardCoverage) -> Vec<(Option<usize>, &str)> {
    coverage
        .diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.reason == UnsupportedReason::UnpayableCost)
        .map(|diagnostic| (diagnostic.face, diagnostic.detail.as_str()))
        .collect()
}

#[test]
fn payable_cost_symbols_compile() {
    for cost in [
        "{1}{G}",
        "{C}",
        "{S}{S}",
        "{X}{R}",
        "{10}",
        "",
        "{1}{G/W}",
        "{2/W}{2/W}{2/W}",
        "{R/G}{G/W}",
        "{W/P}{U/P}{B/P}{R/P}{G/P}",
        "{1}{B/P}{B/P}",
    ] {
        let card = vanilla_bear(cost).unwrap_or_else(|coverage| panic!("{cost}: {coverage:?}"));
        assert_eq!(card.coverage.status, CoverageStatus::Parsed, "{cost}");
    }
}

#[test]
fn phyrexian_and_unrecognized_costs_are_unsupported_blockers() {
    for (cost, expected) in [
        ("{G/W/P}", vec!["phyrexian cost {G/W/P}"]),
        ("{1}{G/W}{G/W/P}", vec!["phyrexian cost {G/W/P}"]),
        ("{Y}", vec!["unpayable cost {Y}"]),
        ("{HW}", vec!["unpayable cost {HW}"]),
    ] {
        let coverage = vanilla_bear(cost).expect_err(cost);
        assert_eq!(coverage.status, CoverageStatus::Unsupported, "{cost}");
        let found = unpayable_details(&coverage);
        assert_eq!(
            found,
            expected
                .into_iter()
                .map(|detail| (Some(0), detail))
                .collect::<Vec<_>>(),
            "{cost}"
        );
    }
}

#[test]
fn every_face_cost_is_checked() {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c058",
        "name": "Left // Right",
        "layout": "split",
        "card_faces": [
            {"name": "Left", "mana_cost": "{1}{G}", "type_line": "Instant",
             "oracle_text": "Draw a card."},
            {"name": "Right", "mana_cost": "{G/W/P}", "type_line": "Instant",
             "oracle_text": "Draw a card."},
        ],
    });
    let coverage =
        crate::compile_oracle_fixture(&source.to_string(), &default_ruleset().expect("ruleset"))
            .expect_err("composite phyrexian face");
    assert_eq!(
        unpayable_details(&coverage),
        vec![(Some(1), "phyrexian cost {G/W/P}")]
    );
}
