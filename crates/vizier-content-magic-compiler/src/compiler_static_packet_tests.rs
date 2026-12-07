pub(super) fn assert_spell_target_reduction_lowers_to_typed_modifier() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000011d","name":"Any Target Spell Reduction","layout":"normal","type_line":"Creature","oracle_text":"Spells that target this creature cost {2} less to cast."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("target spell reduction");
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_cost_modifier(&compiled.abilities[0].program),
        Ok(crate::StaticCostModifier::SpellTargetReduction { generic: 2 })
    );
}

pub(super) fn assert_graveyard_activated_abilities_lower_to_typed_contribution() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000011e","name":"Any Graveyard Ability Copy","layout":"normal","type_line":"Creature","oracle_text":"As long as this creature is on the battlefield, it has all activated abilities of all creature cards in all graveyards."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("graveyard ability copy");
    assert_eq!(compiled.abilities.len(), 1);
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(crate::StaticOperation::GrantActivatedAbilitiesFromAllGraveyards)
    );
}

pub(super) fn assert_flying_and_intrinsic_combat_restrictions_compile_and_render_together() {
    use crate::{ReminderPolicy, RulesTextRenderer};
    use vizier_content_magic::{BasicLandType, StaticRestriction, decode_static_restriction};

    let ruleset = crate::default_ruleset().expect("ruleset");
    let cases = [
        (
            "Creature — Drake",
            "{1}{U}{B}",
            "2",
            "3",
            "This creature attacks each combat if able.",
            StaticRestriction::AttacksEachCombatIfAble,
        ),
        (
            "Creature — Goblin Scout",
            "{1}{R}",
            "1",
            "2",
            "This creature attacks each combat if able.",
            StaticRestriction::AttacksEachCombatIfAble,
        ),
        (
            "Creature — Elemental",
            "{3}{U}",
            "4",
            "3",
            "This creature can't attack unless defending player controls an Island.",
            StaticRestriction::CantAttackUnlessDefenderControlsBasicLand {
                land_type: BasicLandType::Island,
            },
        ),
        (
            "Artifact Creature — Bird Construct",
            "{3}",
            "2",
            "1",
            "This creature can't block.",
            StaticRestriction::CantBlock,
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
            decode_static_restriction(&compiled.abilities[0].program),
            Ok(restriction),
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

pub(super) fn global_land_animation_keeps_the_land_type() {
    use super::*;
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000612","name":"Generic Living Plane","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"World Enchantment","oracle_text":"All lands are 1/1 creatures that are still lands."}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let compiled = crate::compile_json_line(source, &ruleset).expect("global land animation");

    assert!(matches!(
        &compiled.abilities[0].ast,
        AbilityAst::StaticEffects {
            effects,
            ..
        } if matches!(
            effects.as_slice(),
            [EffectSpec::StaticAnimateBasicLand {
                power: 1,
                toughness: 1,
                selector,
                ..
            }] if selector.permanent_types == [PermanentType::Land]
                && selector.subtypes.is_empty()
                && selector.object_relation == crate::StaticObjectRelation::Any
        )
    ));
    assert_eq!(
        crate::decode_static_operation(&compiled.abilities[0].program),
        Ok(StaticOperation::AnimateBasicLand {
            power: 1,
            toughness: 1,
            color: None,
        })
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
        .expect("land animation ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked).expect("land animation catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert_eq!(
        report
            .plain_text(&catalog)
            .expect("land animation rules text"),
        "All lands are 1/1 creatures that are still lands."
    );
}
