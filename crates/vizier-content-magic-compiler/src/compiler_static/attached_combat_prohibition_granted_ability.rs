#[cfg(test)]
pub(crate) mod tests {
    use crate::AbilityAst;

    pub(crate) fn attached_combat_prohibition_composes_with_a_granted_activated_ability() {
        let source = r#"{"oracle_id":"0c9336c0-c0ec-4fb4-af7c-a7766265e927","name":"Hold for Ransom","layout":"normal","type_line":"Enchantment — Aura","mana_cost":"{1}{W}","oracle_text":"Enchant creature\nEnchanted creature can't attack or block and has \"{7}: Hold for Ransom's controller sacrifices it and draws a card. Activate only as a sorcery.\""}"#;
        let rules = crate::default_ruleset().unwrap();
        let card = crate::compile_oracle_fixture(source, &rules).expect("Hold for Ransom");
        assert!(
            card.abilities
                .iter()
                .any(|ability| matches!(&ability.ast, AbilityAst::StaticEffects { .. }))
        );
        assert!(card.abilities.iter().any(|ability| matches!(
            &ability.ast,
            AbilityAst::StaticGrantAbility { granted, .. }
                if matches!(granted.as_ref(), AbilityAst::ActivatedEffects { .. })
        )));
        assert!(
            crate::compile_oracle_fixture(
                &source.replace("Hold for Ransom's controller", "Another Aura's controller"),
                &rules
            )
            .is_err()
        );
    }
}
