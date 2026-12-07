//! Storied's enduring story is a persistent player fact, not a current board threshold.
use crate::{
    EffectCondition, PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier,
};

pub(crate) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<PermanentSetCondition> {
    matches!(condition, EffectCondition::SourceControllerHasEnduringStory).then_some(
        PermanentSetCondition {
            negated,
            quantifier: PermanentSetQuantifier::SourceControllerHasEnduringStory,
            predicate: PermanentSetPredicate::default(),
        },
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn storied_compiles_and_renders_without_reminder_or_name_dispatch() {
        let ruleset = crate::default_ruleset().unwrap();
        for (kind, text) in [
            (
                "Creature",
                "Storied\nAs long as you have an enduring story, this creature gets +1/+0 and has vigilance.",
            ),
            ("Artifact", "Storied"),
            ("Enchantment", "Storied"),
            ("Land", "Storied"),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000a195", "name":"Generic Storykeeper", "layout":"normal", "type_line":kind, "oracle_text":text, "power":"3", "toughness":"3"}).to_string();
            let card = crate::compile_json_line(&source, &ruleset).expect(text);
            assert!(
                card.card
                    .keywords
                    .iter()
                    .any(|keyword| keyword == "Storied")
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog = crate::build_catalog(vec![card], &linked).unwrap();
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).unwrap(), text);
        }
    }
}

#[cfg(test)]
pub(crate) mod oracle_tests {
    pub(crate) fn storied_reminder_and_short_self_reference_compile() {
        let source = serde_json::json!({"oracle_id":"69cc089a-abd3-4edb-bc79-f02daac70837", "name":"Ori, Keeper of Songs", "layout":"normal", "mana_cost":"{2}{W}", "type_line":"Legendary Creature — Dwarf Bard", "power":"3", "toughness":"3", "keywords":["Storied"], "oracle_text":"Storied (If you control three or more artifacts, legendaries, and/or Sagas, you have an enduring story for the rest of the game.)\nAs long as you have an enduring story, Ori gets +1/+0 and has vigilance."}).to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let result = crate::compile_json_line(&source, &ruleset);
        let card = result.unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Storied\nAs long as you have an enduring story, Ori gets +1/+0 and has vigilance."
        );
    }
}
