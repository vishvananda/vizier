//! Targeted attack requirements lower independently of their source trigger.
use crate::EffectSpec;

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if matches!(effect, EffectSpec::RequireSourceAttackAtRandomOpponent) {
        crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::combat::EFFECT_REQUIRE_SOURCE_ATTACK_AT_RANDOM_OPPONENT,
        );
        true
    } else if matches!(effect, EffectSpec::RequireAttackAtPlayer) {
        hash.bytes(b"effect.require-attack-at-player-v1");
        true
    } else {
        false
    }
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn directed_entry_attack_compiles_and_renders_without_identity() {
        let text =
            "When this creature enters, target creature attacks target opponent this turn if able.";
        let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000f508", "name":"Generic Combat Guide", "layout":"normal", "mana_cost":"{1}", "type_line":"Creature", "power":"1", "toughness":"1", "oracle_text":text}).to_string();
        let ruleset = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(&source, &ruleset).unwrap();
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&catalog).unwrap(), text);
    }
}
