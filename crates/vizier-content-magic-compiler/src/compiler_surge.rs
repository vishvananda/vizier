//! CR 702.117: a printed alternative cost gated by an earlier friendly spell.
use crate::{AbilityAst, AbilityZone, CardCoverage};

pub(super) fn surge(mana: crate::ManaCostExpr) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: Vec::new(),
        duration: None,
    }
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("surge") {
        card.keywords.retain(|keyword| keyword != "Surge");
    } else if card.keywords.iter().any(|keyword| keyword == "Surge") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Surge requires its printed alternative cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_costs_roundtrip_and_preserve_other_clauses() {
        let rules = crate::default_ruleset().unwrap();
        for (kind, tail, keywords) in [
            ("Creature", "\nFlying", vec!["Surge", "Flying"]),
            ("Instant", "\nTarget player draws two cards.", vec!["Surge"]),
        ] {
            for cost in ["{0}", "{1}{R}", "{W/U}", "{B/P}"] {
                let source = serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-000000007117",
                    "name": "Generic Surge Subject", "layout": "normal", "mana_cost": "{9}",
                    "type_line": kind, "power": "3", "toughness": "2", "keywords": keywords,
                    "oracle_text": format!("Surge {cost}{tail}")
                })
                .to_string();
                let card = crate::compile_json_line(&source, &rules).unwrap();
                assert!(
                    card.coverage.diagnostics.is_empty(),
                    "{:?}",
                    card.coverage.diagnostics
                );
                let evidence = crate::draft_evidence(&[card]).unwrap();
                let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
                let pack = crate::load_cardpack(&bytes).unwrap();
                assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
                let report =
                    crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                        .render_card(pack.catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(
                    report.plain_text(&pack.catalog).unwrap(),
                    format!("Surge {cost}{tail}")
                );
            }
        }
    }
}
