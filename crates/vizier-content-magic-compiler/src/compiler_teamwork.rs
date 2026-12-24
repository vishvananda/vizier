//! Teamwork's keyword supplies an optional cost, not a resolution instruction.
#[cfg(test)]
use crate::{AbilityAst, EffectSpec, StaticRuleEffect};
#[path = "compiler_teamwork_lower.rs"]
mod lower;
pub(super) use lower::{lower, primary};

#[cfg(test)]
pub(crate) fn declaration(threshold: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticEffectDiscardMayTopdeck(
            StaticRuleEffect::Teamwork(threshold),
        )),
        "keyword.teamwork",
        "cost.teamwork",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn numeric_teamwork_uses_a_typed_optional_cost() {
        let ruleset = crate::default_ruleset().unwrap();
        for line in
            include_str!("../../../fixtures/cards/teamwork-foundation-exemplars.jsonl").lines()
        {
            let card =
                crate::compile_json_line(line, &ruleset).expect("every teamwork exemplar compiles");
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
            let catalog =
                crate::build_catalog(vec![card], &linked).expect("typed teamwork catalog");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let value: serde_json::Value = serde_json::from_str(line).unwrap();
            let oracle =
                crate::compiler_reminder::strip(value["oracle_text"].as_str().unwrap()).unwrap();
            assert_eq!(
                report.plain_text(&catalog).unwrap(),
                oracle
                    .lines()
                    .map(str::trim_end)
                    .collect::<Vec<_>>()
                    .join("\n")
            );
        }
        for threshold in [0_u16, 1, 2, 3, 65535] {
            let (ast, _, _) = super::declaration(threshold);
            let spec = crate::AbilitySpec::from_ast(&ast);
            let program = crate::compiler::lower_spec(&spec);
            assert_eq!(
                vizier_content_magic::decode_teamwork(&program),
                Some(threshold)
            );
        }
    }
}
