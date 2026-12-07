//! CR 702.119: the printed alternative mana cost and its creature sacrifice.
use crate::{AbilityAst, AbilityZone, AdditionalCostSpec, CardCoverage, PermanentType};

pub(super) fn ability(mana: crate::ManaCostExpr) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: vec![AdditionalCostSpec::Sacrifice(
            crate::TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )],
        targets: Vec::new(),
        mode_choice: None,
        effects: Vec::new(),
        duration: None,
    }
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("emerge") {
        card.keywords.retain(|keyword| keyword != "Emerge");
    } else if card.keywords.iter().any(|keyword| keyword == "Emerge") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Emerge requires its printed alternative cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_costs_compile_render_and_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{3}", "{5}{W}", "{6}{U}{U}", "{X}{G}", "{G/U}"] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000007119",
                "name": "Generic Emerge Subject", "layout": "normal",
                "mana_cost": "{9}", "type_line": "Creature — Eldrazi",
                "oracle_text": format!("Emerge {cost} (You may cast this spell by sacrificing a creature and paying the emerge cost reduced by that creature's mana value.)"),
                "power": "2", "toughness": "2", "keywords": ["Emerge"]
            }).to_string();
            let compiled = crate::compile_json_line(&source, &rules).unwrap();
            assert!(
                compiled.coverage.diagnostics.is_empty(),
                "{:?}",
                compiled.coverage.diagnostics
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&pack.catalog).unwrap(),
                format!("Emerge {cost}")
            );
        }
    }
}
