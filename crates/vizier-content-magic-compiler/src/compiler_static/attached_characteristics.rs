use super::{
    AbilityAst, EffectSpec, PermanentType, StaticPermanentEffect, attached_creature_selector,
};

#[path = "attached_characteristics/attached_combat_damage_toughness.rs"]
pub(crate) mod attached_combat_damage_toughness;
#[path = "attached_characteristics/canonical_buff.rs"]
pub(crate) mod canonical_buff;
#[path = "attached_characteristics/granted_activated.rs"]
pub(crate) mod granted_activated;

pub(crate) fn fixed_characteristics(
    selector: crate::StaticPermanentSelector,
    stats: Option<(i64, i64)>,
    keywords: Vec<GrantedKeyword>,
    trailing_effect: Option<StaticPermanentEffect>,
) -> ParsedClause {
    if let Some((power, toughness)) = stats {
        if trailing_effect.is_some() || keywords.len() > 1 {
            let mut effects =
                vec![StaticPermanentEffect::ModifyPowerToughness { power, toughness }];
            effects.extend(
                keywords
                    .into_iter()
                    .map(StaticPermanentEffect::GrantKeyword),
            );
            effects.extend(trailing_effect);
            return (
                crate::ability_spec::static_effect_ast(
                    EffectSpec::StaticSelectedPermanentEffects { selector, effects },
                ),
                "static.attached_creature_characteristics",
                "continuous.attached_characteristics",
            );
        }
        return (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                power,
                toughness,
                selector,
                keyword: keywords.into_iter().next(),
            }),
            "static.attached_creature_characteristics",
            "continuous.attached_characteristics",
        );
    }
    if keywords.len() == 1 {
        return (
            crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
                power: 0,
                toughness: 0,
                selector,
                keyword: keywords.into_iter().next(),
            }),
            "static.attached_creature_characteristics",
            "continuous.attached_characteristics",
        );
    }
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: keywords
                .into_iter()
                .map(StaticPermanentEffect::GrantKeyword)
                .collect(),
        }),
        "static.attached_creature_keywords",
        "continuous.attached_keywords",
    )
}

type ParsedClause = (AbilityAst, &'static str, &'static str);
use crate::{CardTypeChangeMode, GrantedKeyword, ManaColor};

#[path = "attached_base_keyword_subtype.rs"]
pub(crate) mod base_keyword_subtype;

pub(crate) fn replace_with_artifact_creature(
    subtype: String,
    power: i64,
    toughness: i64,
    keyword: GrantedKeyword,
) -> Vec<ParsedClause> {
    let selector = attached_creature_selector(Vec::new());
    vec![
        change_types(
            selector.clone(),
            vec![PermanentType::Artifact, PermanentType::Creature],
            Some(subtype),
            CardTypeChangeMode::Replace,
        ),
        remove_all_abilities(selector.clone()),
        selected_characteristics(
            selector.clone(),
            vec![StaticPermanentEffect::SetBasePowerToughness { power, toughness }],
        ),
        selected_characteristics(selector, vec![StaticPermanentEffect::GrantKeyword(keyword)]),
    ]
}

pub(crate) fn base_defender_wall(power: i64, toughness: i64) -> Vec<ParsedClause> {
    let selector = attached_creature_selector(Vec::new());
    vec![
        change_types(
            selector.clone(),
            vec![PermanentType::Creature],
            Some("Wall".to_owned()),
            CardTypeChangeMode::RetainExisting,
        ),
        remove_all_abilities(selector.clone()),
        selected_characteristics(
            selector.clone(),
            vec![StaticPermanentEffect::SetBasePowerToughness { power, toughness }],
        ),
        selected_characteristics(
            selector.clone(),
            vec![StaticPermanentEffect::GrantKeyword(
                GrantedKeyword::Defender,
            )],
        ),
        selected_characteristics(
            selector,
            vec![StaticPermanentEffect::AddColor(ManaColor::Blue)],
        ),
    ]
}

pub(crate) fn attached_pump_without_abilities(power: i64, toughness: i64) -> Vec<ParsedClause> {
    let selector = attached_creature_selector(Vec::new());
    vec![
        remove_all_abilities(selector.clone()),
        fixed_characteristics(selector, Some((power, toughness)), Vec::new(), None),
    ]
}

fn change_types(
    selector: crate::StaticPermanentSelector,
    card_types: Vec<PermanentType>,
    subtype: Option<String>,
    type_change: CardTypeChangeMode,
) -> ParsedClause {
    selected_characteristics(
        selector,
        vec![StaticPermanentEffect::ChangeCardTypes {
            card_types,
            subtype,
            type_change,
        }],
    )
}

fn remove_all_abilities(selector: crate::StaticPermanentSelector) -> ParsedClause {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticRemoveAllAbilities {
            selector,
            continues_until_end_of_turn_after_source_leaves: false,
        }),
        "static.remove_all_abilities",
        "continuous.remove_all_abilities",
    )
}

fn selected_characteristics(
    selector: crate::StaticPermanentSelector,
    effects: Vec<StaticPermanentEffect>,
) -> ParsedClause {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects,
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
pub(super) mod tests {
    use crate::{
        CardTypeChangeMode, EffectSpec, GrantedKeyword, ManaColor, PermanentType,
        StaticPermanentEffect,
    };

    pub(crate) fn attached_characteristics_compile_and_round_trip() {
        super::super::attached_aura_characteristics::tests::assert_contract();
        super::canonical_buff::tests::compiles_roundtrips_and_renders_an_additive_subtype_grant();
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (index, text) in [
            "Enchanted creature is an Insect artifact creature with base power and toughness 0/1 and has indestructible, and it loses all other abilities, card types, and creature types.",
            "Enchanted creature has base power and toughness 0/4, has defender, loses all other abilities, and is a blue Wall in addition to its other colors and types.",
            "You control enchanted creature.\nEnchanted creature gets -3/-0 and loses all abilities.",
            "Enchanted creature can block any number of creatures.",
            "Enchanted creature gets -1/-1 and is a black Zombie in addition to its other colors and types.",
            "Enchanted creature loses flying.",
            "Enchanted creature has protection from multicolored.",
            "Enchanted creature gets +2/+2.\nAs long as another Aura is attached to enchanted creature, it has first strike and lifelink.",
        ].into_iter().enumerate() {
            let row = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000000719", "name": "Generic Characteristic Aura", "layout": "normal", "mana_cost": "{1}{U}", "type_line": "Enchantment — Aura", "oracle_text": format!("Enchant creature\n{text}")});
            let compiled = crate::compile_json_line(&row.to_string(), &ruleset)
                .expect("full Aura compilation");
            let effects = compiled.abilities.iter()
                .flat_map(|ability| &ability.spec.effects)
                .collect::<Vec<_>>();
            match index {
                0 => assert_darksteel_mutation(&effects),
                1 => assert_deep_freeze(&effects),
                2 => assert_duskmourn_domination(&effects),
                3 => assert_entangler(&effects),
                7 => assert_face_of_divinity(&effects),
                _ => {}
            }
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled))
                .unwrap_or_else(|error| panic!("artifact evidence for {text}: {error:?}"));
            let bytes = crate::compile_cardpack_artifact(&row.to_string(), &evidence)
                .expect("encoded Aura");
            let loaded = crate::load_cardpack(&bytes).expect("decoded Aura");
            assert_eq!(
                crate::encode_cardpack(&loaded).expect("reencoded Aura"),
                bytes
            );
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("Aura catalog");
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            let rendered = report.plain_text(&catalog).expect("Aura rules text");
            assert_eq!(rendered, format!("Enchant creature\n{text}"));
        }
    }

    fn assert_darksteel_mutation(effects: &[&EffectSpec]) {
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Artifact, PermanentType::Creature],
                    subtype: Some("Insect".to_owned()),
                    type_change: CardTypeChangeMode::Replace,
                })
        )));
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::SetBasePowerToughness {
                    power: 0,
                    toughness: 1,
                })
        )));
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::GrantKeyword(GrantedKeyword::Indestructible))
        )));
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::StaticRemoveAllAbilities { .. }))
        );
    }

    fn assert_deep_freeze(effects: &[&EffectSpec]) {
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::ChangeCardTypes {
                    card_types: vec![PermanentType::Creature],
                    subtype: Some("Wall".to_owned()),
                    type_change: CardTypeChangeMode::RetainExisting,
                })
        )));
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::SetBasePowerToughness {
                    power: 0,
                    toughness: 4,
                })
        )));
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::GrantKeyword(GrantedKeyword::Defender))
        )));
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::AddColor(ManaColor::Blue))
        )));
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::StaticRemoveAllAbilities { .. }))
        );
    }

    fn assert_duskmourn_domination(effects: &[&EffectSpec]) {
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticPowerToughness {
                power: -3,
                toughness: 0,
                ..
            }
        )));
        assert!(
            effects
                .iter()
                .any(|effect| matches!(effect, EffectSpec::StaticRemoveAllAbilities { .. }))
        );
    }

    fn assert_face_of_divinity(effects: &[&EffectSpec]) {
        for keyword in [GrantedKeyword::FirstStrike, GrantedKeyword::Lifelink] {
            assert!(effects.iter().any(|effect| matches!(
                effect,
                EffectSpec::Conditional {
                    condition: crate::EffectCondition::AttachedObjectHasOtherAura,
                    effect,
                    otherwise: None,
                } if matches!(effect.as_ref(),
                    EffectSpec::StaticSelectedPermanentEffects { selector, effects }
                        if selector.attached_to_source()
                            && effects.contains(&StaticPermanentEffect::GrantKeyword(keyword))
                )
            )));
        }
    }

    fn assert_entangler(effects: &[&EffectSpec]) {
        assert!(effects.iter().any(|effect| matches!(
            effect,
            EffectSpec::StaticSelectedPermanentEffects { effects, .. }
                if effects.contains(&StaticPermanentEffect::CanBlockAnyNumber)
        )));
    }
}
