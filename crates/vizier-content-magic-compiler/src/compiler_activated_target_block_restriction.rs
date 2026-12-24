#[cfg(test)]
#[path = "compiler_activated_target_block_restriction_cost_tests.rs"]
pub(crate) mod cost_tests;

#[cfg(test)]
pub(crate) mod tests {
    use super::cost_tests;

    fn general_block_restrictions_preserve_additional_costs_and_round_trip() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008704",
            "name": "Generic Sacrifice Blocking Restriction",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Creature — Ogre",
            "power": "3",
            "toughness": "3",
            "oracle_text": "{R}, Sacrifice an artifact: Target creature can't block this turn.",
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }

    pub(crate) fn compiles_target_creature_cant_block_the_ability_source() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000001263",
            "name": "Generic Activation Subject", "layout": "normal", "mana_cost": "{2}",
            "type_line": "Creature — Ogre", "power": "2", "toughness": "3",
            "oracle_text": "{2}{R}: Target creature can't block this creature this turn.",
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap())
            .expect("blocking restriction");
        let ability = &compiled.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.spec.activation.is_some());
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }

    pub(crate) fn targeted_activated_block_restriction_is_typed_and_renderable() {
        general_block_restrictions_preserve_additional_costs_and_round_trip();
        cost_tests::general_target_block_restriction_preserves_discard_activation_cost();
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000008703",
            "name": "Generic Blocking Hex",
            "layout": "normal",
            "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant land\nEnchanted land has \"{T}: Target creature can't block this turn.\"",
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }
}
