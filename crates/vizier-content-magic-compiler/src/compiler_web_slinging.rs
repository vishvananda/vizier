//! CR 702.188: alternative mana payment plus returning a tapped creature.
use crate::{AbilityAst, AbilityZone, CardCoverage};

pub(crate) fn web_slinging(mana: crate::ManaCostExpr) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: vec![crate::AdditionalCostSpec::Extension(
            crate::ability_spec::AdditionalCostExtension::ReturnPermanentsToHand {
                predicate: crate::TargetSpecPredicate::TappedCreature,
                count: crate::NumberExpr::Constant(1),
            },
        )],
        targets: Vec::new(),
        mode_choice: None,
        effects: Vec::new(),
        duration: None,
    }
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("web-slinging") {
        card.keywords.retain(|keyword| keyword != "Web-slinging");
    } else if card
        .keywords
        .iter()
        .any(|keyword| keyword == "Web-slinging")
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 12,
            detail: "Web-slinging requires its printed alternative cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn printed_costs_roundtrip_and_preserve_other_clauses() {
        let rules = crate::default_ruleset().unwrap();
        for (kind, tail, keywords) in [
            ("Creature", "\nFlying", vec!["Web-slinging", "Flying"]),
            (
                "Instant",
                "\nTarget player draws two cards.",
                vec!["Web-slinging"],
            ),
        ] {
            for cost in ["{0}", "{1}{R}", "{X}{U}", "{W/U}", "{B/P}"] {
                let source = serde_json::json!({
                    "oracle_id": "00000000-0000-4000-8000-000000007117",
                    "name": "Generic Web-slinging Subject", "layout": "normal", "mana_cost": "{9}",
                    "type_line": kind, "power": "3", "toughness": "2", "keywords": keywords,
                    "oracle_text": format!("Web-slinging {cost}{tail}")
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
                    format!("Web-slinging {cost}{tail}")
                );
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod entry_tests {
    pub(crate) fn entry_condition_and_token_payoff_roundtrip() {
        let source = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000007188", "name":"Generic Web-slinging Brood", "layout":"normal",
            "mana_cost":"{1}{G}", "type_line":"Creature", "power":"2", "toughness":"3", "keywords":["Web-slinging"],
            "oracle_text":"Web-slinging {4}{G}{G}\nWhen this creature enters, if it was cast using web-slinging, you gain 3 life and create two 2/1 green Spider creature tokens with reach."
        }).to_string();
        let compiled =
            crate::compile_json_line(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[compiled]).unwrap();
        let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&pack).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&pack.catalog).unwrap(),
            serde_json::from_str::<serde_json::Value>(&source).unwrap()["oracle_text"]
                .as_str()
                .unwrap()
        );
        assert!(pack.catalog.abilities.iter().any(|ability| {
            ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.intervening_condition
                    == Some(crate::TriggerConditionDefinition::SourceWasWebSlung)
            })
        }));
    }
}
