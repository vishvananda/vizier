//! Fixtures for intrinsic Aura activations.

#[cfg(test)]
pub(super) mod tests {
    use crate::default_ruleset;

    pub(crate) fn packet_oracles_round_trip() {
        attached_untap_activation_has_admitted_artifact();
        attached_temporary_keyword_has_admitted_artifact();
        compiles_attached_untap_keyword_and_choice_pump();
        compiles_a_single_attached_power_toughness_change();
        compiles_attached_tap_cost_target_exclusion_and_white_limit();
        for source in include_str!("compiler_activated_aura_intrinsics_oracles.jsonl").lines() {
            crate::compiler::assert_packet_artifact_round_trip(source);
        }
    }

    fn compile(text: &str, type_line: &str) -> crate::CompiledCard {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000949",
            "name": "Generic Aura Ability Test",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": type_line,
            "oracle_text": text,
            "keywords": ["Enchant"],
        })
        .to_string();
        crate::compiler::compile_oracle_fixture(&source, &default_ruleset().expect("ruleset"))
            .expect("Aura abilities compile")
    }

    pub(crate) fn attached_untap_activation_has_admitted_artifact() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000949",
            "name": "Generic Aura Ability Test",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\n{U}: Untap enchanted creature.",
            "keywords": ["Enchant"],
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
    }

    pub(crate) fn attached_temporary_keyword_has_admitted_artifact() {
        let text = "Enchant creature\n{U}: Enchanted creature gains flying until end of turn.";
        let card = compile(text, "Enchantment — Aura");
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000949",
            "name": "Generic Aura Ability Test",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"],
        })
        .to_string();
        let round_trip = std::panic::catch_unwind(|| {
            crate::compiler::assert_packet_artifact_round_trip(&source);
        });
        assert!(
            round_trip.is_ok(),
            "compiled abilities: {:#?}",
            card.abilities
        );
    }

    pub(crate) fn compiles_attached_untap_keyword_and_choice_pump() {
        let oracle_text = "Enchant creature\n{U}: Untap enchanted creature.\n{U}: Enchanted creature gains flying until end of turn.\n{U}: Enchanted creature gains shroud until end of turn.\n{1}: Enchanted creature gets +1/-1 or -1/+1 until end of turn.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000949",
            "name": "Generic Aura Ability Test",
            "layout": "normal",
            "mana_cost": "{1}{U}",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle_text,
            "keywords": ["Enchant"],
        })
        .to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let card = compile(oracle_text, "Enchantment — Aura");
        assert_eq!(card.abilities.len(), 5);
        assert!(card.abilities.iter().any(|ability| {
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::Choose { .. }))
        }));
    }

    pub(crate) fn compiles_a_single_attached_power_toughness_change() {
        let card = compile(
            "Enchant creature\n{1}: Enchanted creature gets +1/-1 until end of turn.",
            "Enchantment — Aura",
        );
        assert_eq!(card.abilities.len(), 2);
        assert!(
            card.abilities[1]
                .program
                .operations
                .iter()
                .any(|operation| matches!(
                    operation,
                    vizier_rules::Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        ..
                    }
                ))
        );
    }

    pub(crate) fn compiles_attached_tap_cost_target_exclusion_and_white_limit() {
        let card = compile(
            "Enchant creature you control\nTap enchanted creature: Target creature other than the creature tapped this way gets +2/+1 until end of turn. Activate only if enchanted creature is untapped.\nTap enchanted creature: Untap target artifact, creature, or land. Activate only if enchanted creature is white and untapped and only once each turn.",
            "Enchantment — Aura",
        );
        assert_eq!(card.abilities.len(), 3);
        let pump = &card.abilities[1];
        assert_eq!(
            pump.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                crate::PermanentType::Creature,
            ])
        );
        let untapper = &card.abilities[2];
        assert_eq!(
            untapper.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypes(vec![
                crate::PermanentType::Artifact,
                crate::PermanentType::Creature,
                crate::PermanentType::Land,
            ])
        );
        let activation = untapper.spec.activation.as_ref().unwrap();
        assert_eq!(activation.tracking, crate::ActivationTracking::OnceEachTurn);
        assert_eq!(activation.timing, crate::ActivationTiming::Any);
        assert!(activation.conditions.iter().any(|condition| {
            condition.value == crate::ActivationConditionValue::AttachedObjectIsWhite
                && condition.operand == 1
        }));
        assert!(pump.spec.activation.as_ref().unwrap().conditions.is_empty());
    }
}
