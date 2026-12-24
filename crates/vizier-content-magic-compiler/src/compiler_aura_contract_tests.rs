#[test]
fn noncreature_auras_reuse_typed_attachment_with_typed_targets() {
    use vizier_rules::ObjectPredicate as P;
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
    crate::compiler_aura_card_cap_tests::call_to_serve_complete_oracle_text_compiles();

    crate::compiler_aura_union_tests::attached_permanent_phasing_roundtrips_and_renders_from_typed_ir();
    let rules = default_ruleset().unwrap();
    let source = |text: &str| serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000ae02",
        "name": "Generic Vehicle Aura", "layout": "normal",
        "type_line": "Enchantment — Aura", "oracle_text": text,
        "keywords": ["Enchant"]
    }).to_string();
    let nonblack = crate::compile_json_line(&source("Enchant nonblack creature"), &rules).unwrap();
    let crate::TargetSpecPredicate::ObjectMatching {
        domain, predicate: P::All(parts), inputs,
    } = &nonblack.abilities[0].spec.targets[0].predicate else {
        panic!("expected nonblack creature predicate");
    };
    assert_eq!(*domain, vizier_content_magic::TargetObjectDomain::Permanent);
    assert!(inputs.is_empty());
    assert_eq!(parts.len(), 2);
    assert!(parts.contains(&P::CardTypes(crate::PermanentType::Creature.runtime_bit())));
    assert!(parts.contains(&P::Not(Box::new(P::Colors(crate::ManaColor::Black.runtime_bit())))));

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
        let compiled = crate::compile_oracle_fixture(card, &ruleset)
            .expect("noncreature Aura");
        let ability = &compiled.abilities[0];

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
            .find(|ability| {
                crate::decode_static_operation(&ability.program)
                    == Ok(crate::StaticOperation::SetControllerToSourceController)
            })
            .expect("static control ability");
        let selector = ability.static_selector.as_ref().expect("attached selector");
        assert!(selector.attached_to_source());
        assert_eq!(selector.permanent_types, [expected]);
    }
}
