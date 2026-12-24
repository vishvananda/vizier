pub(super) fn assert_spell_target_reduction_lowers_to_typed_modifier() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000011d","name":"Any Target Spell Reduction","layout":"normal","type_line":"Creature","oracle_text":"Spells that target this creature cost {2} less to cast."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target spell reduction");
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        compiled.abilities[0].program,
        crate::compiler_effects::constant_restriction_program(
            vec![2],
            vizier_rules::RestrictionKind::SpellCostReductionWhenTargetingSource,
        )
    );
}

pub(super) fn assert_graveyard_activated_abilities_lower_to_typed_contribution() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000011e","name":"Any Graveyard Ability Copy","layout":"normal","type_line":"Creature","oracle_text":"As long as this creature is on the battlefield, it has all activated abilities of all creature cards in all graveyards."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("graveyard ability copy");
    assert_eq!(compiled.abilities.len(), 1);
    assert!(matches!(
        compiled.abilities[0].program.operations.as_slice(),
        [vizier_rules::Operation::EmitContribution {
            kind: vizier_rules::ContributionKind::GrantActivatedAbilitiesFromAllGraveyards,
            inputs,
        }, vizier_rules::Operation::Return] if inputs.is_empty()
    ));
}

pub(super) fn assert_flying_and_intrinsic_combat_restrictions_compile_and_render_together() {
    use crate::{ReminderPolicy, RulesTextRenderer};
    use vizier_content_magic::BasicLandType;
    use vizier_rules::RestrictionKind;

    let ruleset = crate::default_ruleset().expect("ruleset");
    let cases = [
        (
            "Creature — Drake",
            "{1}{U}{B}",
            "2",
            "3",
            "This creature attacks each combat if able.",
            (RestrictionKind::AttacksEachCombatIfAble, vec![]),
        ),
        (
            "Creature — Goblin Scout",
            "{1}{R}",
            "1",
            "2",
            "This creature attacks each combat if able.",
            (RestrictionKind::AttacksEachCombatIfAble, vec![]),
        ),
        (
            "Creature — Elemental",
            "{3}{U}",
            "4",
            "3",
            "This creature can't attack unless defending player controls an Island.",
            (
                RestrictionKind::CantAttackUnlessDefenderControlsBasicLand,
                vec![i64::from(BasicLandType::Island.runtime_bit())],
            ),
        ),
        (
            "Artifact Creature — Bird Construct",
            "{3}",
            "2",
            "1",
            "This creature can't block.",
            (RestrictionKind::CantBlockAttackerPowerAtLeast, vec![i64::MIN]),
        ),
    ];
    for (type_line, mana_cost, power, toughness, clause, restriction) in cases {
        let oracle_text = format!("Flying\n{clause}");
        // Keep canonical keyword metadata, but use a generic identity so
        // the compound behavior cannot depend on a card name or Oracle ID.
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000011f",
            "name": "Generic Restricted Flyer",
            "layout": "normal",
            "type_line": type_line,
            "mana_cost": mana_cost,
            "power": power,
            "toughness": toughness,
            "oracle_text": oracle_text,
            "keywords": ["Flying"],
        })
        .to_string();
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("restricted flyer");
        assert_eq!(compiled.abilities.len(), 1);
        assert_eq!(
            compiled.abilities[0].program,
            crate::compiler_effects::constant_restriction_program(restriction.1, restriction.0),
        );
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked restricted flyer ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("flyer catalog");
        let face = catalog
            .face(catalog.cards[0].default_face)
            .expect("flyer face");
        assert_eq!(
            face.keywords,
            [catalog
                .registries
                .keywords
                .id_for("Flying")
                .expect("flying keyword")],
        );
        let rendered =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&catalog).expect("flyer text"),
            oracle_text
        );
    }
}
