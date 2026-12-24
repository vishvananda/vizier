//! Threshold is an ability word for a seven-card graveyard condition.
//! The effect remains the ordinary typed conditional static contribution.

use crate::EffectCondition;

pub(crate) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    let EffectCondition::SourceControllerGraveyardCardCountAtLeast(count) = condition else {
        return None;
    };
    Some(crate::PermanentSetCondition {
        negated,
        quantifier: crate::PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(
            *count,
        ),
        predicate: crate::PermanentSetPredicate::default(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        AbilityAst, EffectSpec, ReminderPolicy, RulesTextRenderer, build_catalog,
        compile_json_line, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn assert_threshold_effects_are_typed_and_render_from_their_condition() {
        let ruleset = default_ruleset().expect("ruleset");
        for (index, body) in [
            "this creature gets +2/+2",
            "this creature gets +7/+7",
            "this creature has flying",
            "this creature gets +1/+1 and has first strike",
            "this creature gets +1/+1 and has flying",
            "this creature gets +3/+3 and has flying",
        ]
        .into_iter()
        .enumerate()
        {
            let oracle = format!(
                "Threshold — As long as there are seven or more cards in your graveyard, {body}."
            );
            // Both accepted clause orders lower to the same typed program,
            // and each renders in the order its Oracle text prints.
            let mut programs = Vec::new();
            for text in [
                oracle.clone(),
                format!(
                    "Threshold — This creature{} as long as there are seven or more cards in your graveyard.",
                    { body.strip_prefix("this creature").expect("source creature") }
                ),
            ] {
                let source = serde_json::json!({
                    "oracle_id": format!("00000000-0000-4000-8000-{:012x}", index + 1000),
                    "name": format!("Generic Threshold Creature {index}"),
                    "layout": "normal", "mana_cost": "{2}{G}",
                    "type_line": "Creature — Beast", "oracle_text": &text,
                    "keywords": ["Threshold"], "power": "2", "toughness": "2"
                })
                .to_string();
                let compiled = compile_json_line(&source, &ruleset).expect("threshold compiles");
                assert!(compiled.abilities.iter().any(|ability| ability.static_condition == Some(EffectCondition::SourceControllerGraveyardCardCountAtLeast(7)) || matches!(&ability.ast,
                AbilityAst::StaticEffects { effects, .. } if matches!(effects.as_slice(),
                    [EffectSpec::Conditional { condition: EffectCondition::SourceControllerGraveyardCardCountAtLeast(7), .. }]
                )
            )));
                programs.push(compiled.abilities[0].program.clone());
                let linked =
                    ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
                let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
                let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(report.is_complete(), "{:?}", report.errors);
                assert_eq!(report.plain_text(&catalog).expect("text"), text);
            }
            assert_eq!(programs[0], programs[1]);
        }
        let text = "Threshold — As long as there are seven or more cards in your graveyard, all green creatures get +1/+1.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001999",
            "name": "Generic Threshold Color Lord", "layout": "normal",
            "mana_cost": "{2}{G}", "type_line": "Creature — Beast",
            "oracle_text": text, "keywords": ["Threshold"], "power": "2", "toughness": "2"
        })
        .to_string();
        let compiled = compile_json_line(&source, &ruleset).expect("color threshold");
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = build_catalog(vec![compiled], &linked).unwrap();
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
