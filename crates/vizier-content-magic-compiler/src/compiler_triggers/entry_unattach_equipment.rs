#[cfg(test)]
use crate::{AbilityAst, EffectSpec};

#[cfg(test)]
pub(crate) fn unattach_equipment() -> (AbilityAst, &'static str, &'static str) {
    (
        super::source_entry_trigger_ast(None, None, vec![EffectSpec::DetachAttachedObject]),
        "trigger.source_enters_unattach_equipment",
        "trigger.source_enters_unattach_equipment",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec};

    pub(crate) fn aura_entry_unattaches_its_enchanted_equipment() {
        let parsed = super::unattach_equipment();
        assert!(matches!(
            parsed.0,
            AbilityAst::TriggeredEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::DetachAttachedObject])
        ));
    }

    pub(crate) fn generic_equipment_aura_compiles_and_renders() {
        let oracle = "Enchant Equipment\nWhen this Aura enters, unattach enchanted Equipment.\nYou control enchanted Equipment.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000003",
            "name": "Generic Equipment Aura",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
        });
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
            .expect("generic Equipment Aura compiles");
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("rendered text"),
            oracle
        );
    }
}
