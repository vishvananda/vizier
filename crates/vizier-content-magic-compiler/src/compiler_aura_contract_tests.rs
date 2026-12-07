#[test]
fn noncreature_auras_reuse_typed_attachment_with_typed_targets() {
    crate::compiler_aura_continuous::tests::enchant_artifact_you_control_uses_source_controller_targeting();
    crate::compiler_aura_continuous::tests::attached_base_power_toughness_compiles_and_renders();
    crate::compiler_aura_continuous::tests::attached_ward_compiles_as_a_granted_trigger_and_renders(
    );
    crate::compiler_aura_continuous::tests::conditional_attached_flying_accepts_either_color();
    crate::compiler_aura_continuous::tests::assigned_aura_sources_compile_to_cardpacks();
    crate::compiler_aura_packet_tests::land_animation_and_death_return_round_trip();
    crate::compiler_aura_packet_tests::mandatory_upkeep_sacrifice_and_creature_types_round_trip();
    crate::compiler_aura_packet_tests::casting_target_restriction_keeps_unrestricted_enchant_round_trip();
    crate::compiler_aura_packet_tests::conditional_entry_untap_and_control_round_trip();
    crate::compiler_aura::attached_aura::tests::enchant_creature_with_another_aura_requires_existing_aura_attachment();
    crate::compiler_aura_card_cap_tests::enchant_nonblack_creature_compiles_to_color_exclusion();
    crate::compiler_aura_card_cap_tests::call_to_serve_complete_oracle_text_compiles();

    crate::compiler_aura_vehicle_tests::creature_or_vehicle_lowers_to_type_or_subtype_union();
    crate::compiler_aura_vehicle_tests::creature_or_vehicle_refuses_unrepresented_restrictions();
    crate::compiler_aura_vehicle_tests::creature_or_vehicle_roundtrips_and_renders_with_attached_modifier();
    crate::compiler_aura_union_tests::union_enchant_is_a_typed_disjunction_and_rejects_near_misses(
    );
    crate::compiler_aura_union_tests::attached_permanent_phasing_roundtrips_and_renders_from_typed_ir();
    let ruleset = default_ruleset().expect("ruleset");
    for (card, expected) in [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000233","name":"Any Land Aura","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land","keywords":["Enchant"]}"#,
            crate::PermanentType::Land,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000234","name":"Any Artifact Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact","keywords":["Enchant"]}"#,
            crate::PermanentType::Artifact,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000237","name":"Any Enchantment Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant enchantment","keywords":["Enchant"]}"#,
            crate::PermanentType::Enchantment,
        ),
    ] {
        let compiled = compile_json_line(card, &ruleset).expect("noncreature Aura");
        let ability = &compiled.abilities[0];

        assert_eq!(ability.mechanic_id, "attachment.aura");
        assert!(matches!(
            ability.spec.targets[0].predicate,
            crate::TargetSpecPredicate::PermanentTypes(ref types)
                if types.as_slice() == [expected]
        ));
    }
}

#[test]
fn control_auras_share_attached_static_controller_operation() {
    let ruleset = default_ruleset().expect("ruleset");
    for (card, expected) in [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000235","name":"Any Control Magic","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.","keywords":["Enchant"]}"#,
            crate::PermanentType::Creature,
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000236","name":"Any Steal Artifact","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nYou control enchanted artifact.","keywords":["Enchant"]}"#,
            crate::PermanentType::Artifact,
        ),
    ] {
        let compiled = crate::compile_oracle_fixture(card, &ruleset).expect("control Aura");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.mechanic_id == "continuous.control_attached")
            .expect("static control ability");

        assert!(matches!(
            &ability.ast,
            AbilityAst::StaticEffects { effects, .. }
                if matches!(effects.as_slice(), [EffectSpec::StaticControl { selector }]
                    if selector.permanent_types == [expected]
                        && selector.attached_to_source())
        ));
        assert_eq!(
            crate::decode_static_operation(&ability.program),
            Ok(crate::StaticOperation::SetControllerToSourceController)
        );
    }
}
