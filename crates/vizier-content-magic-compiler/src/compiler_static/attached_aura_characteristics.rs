use crate::{AbilityAst, EffectSpec, ManaColor, PermanentType, StaticPermanentEffect};

type ParsedClause = (AbilityAst, &'static str, &'static str);

pub(crate) fn attached_type_color_pump(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
    color: ManaColor,
    subtype: &str,
) -> Option<Vec<ParsedClause>> {
    crate::rules_text::characteristic_subtype_tag(subtype)?;
    Some(vec![
        (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                power,
                toughness,
                selector: selector.clone(),
                keyword: None,
            }),
            "static.attached_creature_characteristics",
            "continuous.attached_characteristics",
        ),
        selected_effect(selector.clone(), StaticPermanentEffect::AddColor(color)),
        selected_effect(
            selector,
            StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![PermanentType::Creature],
                subtype: Some(subtype.to_owned()),
                type_change: crate::CardTypeChangeMode::RetainExisting,
            },
        ),
    ])
}

fn selected_effect(
    selector: crate::StaticPermanentSelector,
    effect: StaticPermanentEffect,
) -> ParsedClause {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![effect],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
pub(super) mod tests {
    pub(crate) fn assert_contract() {
        attached_protection_from_multicolored_compiles();
        compiles_ghoulflesh_oracle_to_its_typed_aura_effect();
        compiles_grounded_as_attachment_scoped_flying_removal();
    }
    use crate::{
        AbilityAst, CardTypeChangeMode, EffectSpec, ManaColor, PermanentType, StaticPermanentEffect,
    };

    pub(crate) fn attached_protection_from_multicolored_compiles() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "Enchanted creature has protection from multicolored.",
        );
        assert!(matches!(
            &compiled.ast,
            AbilityAst::StaticEffects { effects, .. }
                if effects == &[EffectSpec::StaticSelectedPermanentEffects {
                    selector: crate::compiler_static::attached_creature_selector(Vec::new()),
                    effects: vec![StaticPermanentEffect::ProtectionFromMulticolored {
                        source_attachment_exempt: false,
                    }],
                }]
        ));
    }

    pub(crate) fn compiles_ghoulflesh_oracle_to_its_typed_aura_effect() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let row = serde_json::json!({
            "oracle_id": "640c0424-b862-438f-a527-ff606151040a",
            "name": "Ghoulflesh",
            "layout": "normal",
            "set": "AVR",
            "collector_number": "103",
            "keywords": ["Enchant"],
            "mana_cost": "{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types.",
            "power": null,
            "toughness": null
        });
        let card = crate::compile_json_line(&row.to_string(), &ruleset)
            .unwrap_or_else(|error| panic!("Ghoulflesh Oracle compilation failed: {error:?}"));
        assert_eq!(card.card.name, "Ghoulflesh");
        let selector = crate::compiler_static::attached_creature_selector(Vec::new());
        assert!(card.abilities.iter().any(|ability| {
            ability.spec.effects
                == [EffectSpec::StaticPowerToughness {
                    power: -1,
                    toughness: -1,
                    selector: selector.clone(),
                    keyword: None,
                }]
        }));
        for change in [
            StaticPermanentEffect::AddColor(ManaColor::Black),
            StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![PermanentType::Creature],
                subtype: Some("Zombie".to_owned()),
                type_change: CardTypeChangeMode::RetainExisting,
            },
        ] {
            assert!(card.abilities.iter().any(|ability| matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
                    if selector.attached_to_source() && effects.contains(&change)
            )));
        }
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked Ghoulflesh ruleset");
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&card)).expect("Ghoulflesh evidence");
        let bytes = crate::compile_cardpack_artifact(&row.to_string(), &evidence)
            .expect("encoded Ghoulflesh cardpack");
        let loaded = crate::load_cardpack(&bytes).expect("decoded Ghoulflesh cardpack");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Ghoulflesh catalog");
        assert_eq!(
            crate::encode_cardpack(&loaded).expect("reencoded cardpack"),
            bytes
        );
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rendered Ghoulflesh"),
            "Enchant creature\nEnchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types."
        );
    }

    pub(crate) fn compiles_grounded_as_attachment_scoped_flying_removal() {
        use vizier_content_magic::{GrantedKeyword, decode_static_global_keyword_removal};

        let ruleset = crate::default_ruleset().expect("default ruleset");
        let row = serde_json::json!({
            "oracle_id": "cca3557c-c911-494e-95e7-cebec3442d63",
            "name": "Grounded",
            "layout": "normal",
            "set": "AVR",
            "collector_number": "181",
            "keywords": ["Enchant"],
            "mana_cost": "{1}{G}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature loses flying.",
            "power": null,
            "toughness": null
        });
        let card = crate::compile_json_line(&row.to_string(), &ruleset)
            .unwrap_or_else(|error| panic!("Grounded Oracle compilation failed: {error:?}"));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card))
            .expect("linked Grounded ruleset");
        let catalog = crate::build_catalog(vec![card], &linked).expect("Grounded catalog");
        let face = catalog
            .face(catalog.cards[0].default_face)
            .expect("Grounded face");
        let abilities = face
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
            .collect::<Vec<_>>();
        let continuous_programs = abilities
            .iter()
            .flat_map(|ability| &ability.programs.continuous)
            .filter_map(|id| catalog.program(*id))
            .collect::<Vec<_>>();
        assert!(
            continuous_programs
                .iter()
                .any(|program| decode_static_global_keyword_removal(program)
                    == Some(GrantedKeyword::Flying))
        );
        let removals = abilities
            .iter()
            .flat_map(|ability| &ability.static_contributions)
            .filter(|contribution| {
                catalog
                    .program(contribution.program)
                    .and_then(decode_static_global_keyword_removal)
                    == Some(GrantedKeyword::Flying)
            })
            .collect::<Vec<_>>();
        assert_eq!(removals.len(), 1);
        assert_eq!(
            removals[0].selector.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        );
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).unwrap(),
            "Enchant creature\nEnchanted creature loses flying."
        );
    }
}
