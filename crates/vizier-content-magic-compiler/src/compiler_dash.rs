//! Dash composes a printed alternative cost, a haste grant and an exact-source return.
use crate::{
    AbilityAst, AbilityZone, CardCoverage, EffectDuration, EffectRecipient, EffectSpec,
    GrantedKeyword, ZoneMoveDestination,
};
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(super) fn dash(mana: crate::ManaCostExpr) -> AbilityAst {
    let mut activation = crate::ability_spec::ordinary_activation(mana, false);
    activation.active_zones = Some(vec![AbilityZone::Hand]);
    AbilityAst::ActivatedEffects {
        activation,
        additional_costs: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        effects: vec![
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Haste,
                recipient: EffectRecipient::Source,
            },
            EffectSpec::ScheduleEffect {
                boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
                unless_paid: None,
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::Move(ZoneMoveDestination::OwnerHand),
                },
            },
        ],
        duration: Some(EffectDuration::WhileSource),
    }
}

pub(super) fn finish(card: &mut crate::source::NormalizedCard, coverage: &mut CardCoverage) {
    if coverage.mechanic_ids.contains("dash") {
        card.keywords.retain(|keyword| keyword != "Dash");
    } else if card.keywords.iter().any(|keyword| keyword == "Dash") {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 4,
            detail: "Dash requires its printed alternative cost".to_owned(),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    fn source(oracle: &str) -> String {
        serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000007109", "name": "Generic Dash Subject",
            "layout": "normal", "mana_cost": "{9}", "type_line": "Creature — Robot",
            "oracle_text": oracle, "power": "3", "toughness": "3", "keywords": ["Dash"],
        })
        .to_string()
    }

    pub(crate) fn printed_costs_compile_render_and_roundtrip() {
        let rules = crate::default_ruleset().unwrap();
        for cost in ["{0}", "{3}", "{2}{B}", "{1}{R}", "{G/U}", "{R/P}"] {
            let oracle = format!("Dash {cost}");
            let source = source(&format!(
                "{oracle} (You may cast this spell for its dash cost. If you do, it gains haste, and it's returned from the battlefield to its owner's hand at the beginning of the next end step.)"
            ));
            let compiled = crate::compile_oracle_fixture(&source, &rules).expect("dash compiles");
            assert_eq!(compiled.abilities[0].mechanic_id, "dash");
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .plain_text(&pack.catalog)
                    .unwrap();
            assert_eq!(rendered, oracle);
        }
    }
    pub(crate) fn near_misses_refuse_instead_of_erasing_costs() {
        let rules = crate::default_ruleset().unwrap();
        for clause in [
            "Dash",
            "Dashing {1}",
            "Dash {1}: Draw a card.",
            "Dash—Pay 3 life.",
            "Dash {T}",
            "Dash {1}, Sacrifice a creature.",
        ] {
            assert!(
                crate::compile_oracle_fixture(&source(clause), &rules).is_err(),
                "{clause}"
            );
        }
    }
}
