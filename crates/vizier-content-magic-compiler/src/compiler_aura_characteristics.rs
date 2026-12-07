use crate::{AbilityAst, EffectSpec, GrantedKeyword, PermanentType, StaticPermanentEffect};

#[cfg(test)]
#[path = "compiler_aura_enchanted_land.rs"]
pub(crate) mod enchanted_land;
#[path = "compiler_aura_named_activated.rs"]
pub(crate) mod named_activated;

type CompiledPart = (AbilityAst, &'static str, &'static str);

#[path = "compiler_aura_characteristics/activated_grant.rs"]
pub(crate) mod activated_grant;
#[cfg(test)]
#[path = "compiler_aura_characteristics/attached_animation.rs"]
pub(crate) mod attached_animation;
#[path = "compiler_aura_characteristics/attached_compound_effect.rs"]
pub(crate) mod attached_compound_effect;
#[path = "compiler_aura_characteristics/attached_creature_subtypes.rs"]
pub(crate) mod attached_creature_subtypes;
#[cfg(test)]
#[path = "compiler_aura_characteristics/attached_land_animation.rs"]
mod attached_land_animation;
#[path = "compiler_aura_characteristics/attached_pump_attack_draw.rs"]
pub(crate) mod attached_pump_attack_draw;
#[path = "compiler_aura_characteristics/attached_pump_first_strike_trigger.rs"]
#[cfg(test)]
mod attached_pump_first_strike_trigger;
#[cfg(test)]
#[path = "compiler_aura_characteristics/attached_toxic.rs"]
pub(crate) mod attached_toxic;
#[cfg(test)]
#[path = "compiler_aura_land_characteristics.rs"]
pub(crate) mod land_characteristics;
pub(crate) fn base_stats_and_keyword(
    power: i64,
    toughness: i64,
    keyword: GrantedKeyword,
) -> CompiledPart {
    selected_effects(
        vec![
            StaticPermanentEffect::SetBasePowerToughness { power, toughness },
            StaticPermanentEffect::GrantKeyword(keyword),
        ],
        if keyword == GrantedKeyword::Defender {
            "static.attached_base_characteristics_and_defender"
        } else {
            "static.attached_base_characteristics_and_keyword"
        },
        "continuous.attached_characteristics",
    )
}

pub(crate) fn named_creature(
    power: i64,
    toughness: i64,
    subtype: &str,
    mut colors: Vec<crate::ManaColor>,
    name: &str,
) -> CompiledPart {
    colors.sort_by_key(|color| color.runtime_bit());
    selected_effects(
        vec![
            StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![PermanentType::Creature],
                subtype: Some(subtype.to_owned()),
                type_change: crate::CardTypeChangeMode::Replace,
            },
            StaticPermanentEffect::SetColors(colors),
            StaticPermanentEffect::SetBasePowerToughness { power, toughness },
            StaticPermanentEffect::SetCardName(name.to_owned()),
        ],
        "static.attached_named_creature_characteristics",
        "continuous.attached_characteristics",
    )
}

pub(crate) fn base_stats_with_creature_subtype(
    power: i64,
    toughness: i64,
    subtype: &str,
) -> CompiledPart {
    selected_effects(
        vec![
            StaticPermanentEffect::ChangeCardTypes {
                card_types: vec![PermanentType::Creature],
                subtype: Some(subtype.to_owned()),
                type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
            },
            StaticPermanentEffect::SetBasePowerToughness { power, toughness },
        ],
        "static.attached_base_characteristics",
        "continuous.attached_characteristics",
    )
}

pub(crate) fn grant_defender() -> CompiledPart {
    selected_effects(
        vec![StaticPermanentEffect::GrantKeyword(
            GrantedKeyword::Defender,
        )],
        "static.attached_grant_defender",
        "continuous.attached_keyword",
    )
}

pub(crate) fn remove_attached_abilities() -> CompiledPart {
    let selector = crate::compiler_static::attached_creature_selector(Vec::new());
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticRemoveAllAbilities {
            selector,
            continues_until_end_of_turn_after_source_leaves: false,
        }),
        "static.attached_remove_all_abilities",
        "continuous.remove_all_abilities",
    )
}

fn selected_effects(
    effects: Vec<StaticPermanentEffect>,
    syntax: &'static str,
    mechanic: &'static str,
) -> CompiledPart {
    let selector = crate::compiler_static::attached_creature_selector(Vec::new());
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        syntax,
        mechanic,
    )
}

#[cfg(test)]
pub(crate) fn assert_aura_packet_contract() {
    enchanted_land::assert_packet_contract();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn assert_characteristics_roundtrips() {
        crate::compiler_aura_graveyard_count::tests::enchanted_creature_loses_power_per_card_in_its_aura_controllers_graveyard();
        crate::compiler_detach_attached_object::tests::attached_detach_is_a_trigger_resolution_action();
        crate::compiler_triggers::assert_attached_aura_trigger_contracts();
        super::attached_pump_first_strike_trigger::tests::combined_granted_trigger_compiles_from_canonical_oracle();
        super::land_characteristics::tests::coalition_flag_compiles_and_renders_its_flagbearer_target_requirement();
        super::land_characteristics::roundtrip_tests::attached_land_and_monarch_cards_compile_and_roundtrip();
        crate::compiler_static_replacement::flagbearer::tests::coalition_flag_installs_a_typed_flagbearer_target_choice_rule();
        crate::compiler_static_replacement::flagbearer::tests::flagbearer_rule_registers_its_subtype_without_a_printed_flagbearer();
        crate::compiler_triggers::attached_land_death_return::tests::attached_land_dies_and_returns_the_captured_card();
        crate::compiler_corpus_cap_tests::assert_aura_contracts();
        super::attached_animation::tests::assert_enchanted_land_animation_retains_land_and_grants_keywords();
        super::attached_animation::tests::assert_enchanted_artifact_animation_keeps_other_types_and_base_stats();
        super::attached_animation::tests::assert_enchanted_land_animation_sets_color_and_stats();
        super::attached_toxic::tests::assert_enchanted_creature_toxic_is_a_granted_typed_ability();
        crate::compiler_activated::aura::attached_type_pump::tests::compiles_a_sacrificed_aura_with_a_shared_type_bonus();
        crate::compiler_activated::additional_cost::self_keyword::tests::parses_temporary_self_keyword_grant_with_a_permanent_sacrifice_cost();
        super::activated_grant::tests::compiles_attached_stats_with_a_granted_activated_keyword_ability();
        super::activated_grant::tests::rejects_an_attached_activated_ability_with_unsupported_text(
        );

        let ruleset = crate::default_ruleset().unwrap();
        for (text, expected) in [
            (
                "Enchant creature\nEnchanted creature is a Treefolk with base power and toughness 0/4 and loses all abilities.",
                base_stats_with_creature_subtype(0, 4, "Treefolk").0,
            ),
            (
                "Enchant creature\nEnchanted creature has base power and toughness 0/2, has defender, and loses all other abilities.",
                base_stats_and_keyword(0, 2, GrantedKeyword::Defender).0,
            ),
        ] {
            let source = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000000c01",
                "name": "Generic Characteristic Aura", "layout": "normal", "type_line": "Enchantment — Aura",
                "oracle_text": text, "keywords": ["Enchant"]});
            let compiled = crate::compile_json_line(&source.to_string(), &ruleset).unwrap();
            assert!(
                compiled
                    .abilities
                    .iter()
                    .any(|ability| ability.ast == expected),
                "typed characteristics for {text}"
            );
            assert!(compiled.abilities.iter().any(|ability| matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticRemoveAllAbilities { selector, .. }]
                    if selector.attached_to_source()
            )));
            let linked =
                crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
            let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
            let text = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .unwrap();
            assert_eq!(
                text,
                source["oracle_text"].as_str().unwrap(),
                "canonical Oracle composition"
            );
        }
    }

    pub(crate) fn kindred_aura_oracle_compiles_as_typed_characteristics() {
        let source = r#"{"oracle_id":"63625b26-3a19-4c3c-b18a-91247bb2a40c","name":"Lignify","layout":"normal","mana_cost":"{1}{G}","type_line":"Kindred Enchantment — Treefolk Aura","oracle_text":"Enchant creature\nEnchanted creature is a Treefolk with base power and toughness 0/4 and loses all abilities."}"#;
        let ruleset = crate::default_ruleset().expect("base ruleset");
        let card = crate::compile_json_line(source, &ruleset)
            .unwrap_or_else(|coverage| panic!("{:#?}", coverage.diagnostics));
        assert!(card.all_abilities().any(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
                    if effects.contains(&StaticPermanentEffect::SetBasePowerToughness {
                        power: 0,
                        toughness: 4,
                    })
            )
        }));
        crate::compile_catalog(
            &ruleset,
            vec![card],
            None,
            crate::CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap_or_else(|failure| panic!("{failure:#?}"));
    }

    pub(crate) fn spider_man_aura_oracle_compiles_as_citizen_characteristics() {
        super::attached_creature_subtypes::assert_contract();
        super::attached_land_animation::assert_contract();

        let source = r#"{"oracle_id":"163f1fce-70c8-44e3-a679-f97d52cd1e9a","name":"Spider-Man No More","layout":"normal","mana_cost":"{1}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature is a Citizen with base power and toughness 1/1. It has defender and loses all other abilities. (It also loses all other creature types.)"}"#;
        let ruleset = crate::default_ruleset().expect("base ruleset");
        let card = crate::compile_json_line(source, &ruleset)
            .unwrap_or_else(|coverage| panic!("{:#?}", coverage.diagnostics));
        assert!(card.all_abilities().any(|ability| {
            matches!(
                ability.spec.effects.as_slice(),
                [EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
                    if effects.contains(&StaticPermanentEffect::ChangeCardTypes {
                        card_types: vec![PermanentType::Creature],
                        subtype: Some("Citizen".to_owned()),
                        type_change: crate::CardTypeChangeMode::RetainCardTypesReplaceCreatureSubtypes,
                    }) && effects.contains(&StaticPermanentEffect::SetBasePowerToughness {
                        power: 1,
                        toughness: 1,
                    })
            )
        }));
    }
}
