#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn genju_return_triggers_for_an_enchanted_swamp_and_is_optional() {
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000067","name":"Generic Swamp Genju Trigger","layout":"normal","mana_cost":"{B}","type_line":"Enchantment — Aura","keywords":["Enchant"],"oracle_text":"Enchant Swamp\nWhen enchanted Swamp is put into a graveyard, you may return this card from your graveyard to your hand."}"#;
        let compiled = crate::compile_oracle_fixture(source, &crate::default_ruleset().unwrap())
            .expect("attached Swamp graveyard trigger");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
            .expect("trigger ability");
        let trigger = ability.spec.trigger.as_ref().expect("trigger data");
        assert_eq!(trigger.subject, crate::TriggerSubject::AttachedObject);
        assert_eq!(trigger.from_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Graveyard));
        assert_eq!(
            trigger.object_filter,
            Some(crate::TargetSpecPredicate::PermanentSubtype(
                "Swamp".to_owned()
            ))
        );
        assert!(ability.trigger_optional);
        assert!(vizier_content_magic::attached_source_return::is_program(
            &ability.program,
            true
        ));
    }
}
