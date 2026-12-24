use super::{AbilityAst, EffectSpec, StaticPermanentEffect};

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
use crate::GrantedKeyword;

#[path = "attached_base_keyword_subtype.rs"]
pub(crate) mod base_keyword_subtype;

#[cfg(test)]
pub(super) mod tests {
    use crate::{CardTypeChangeMode, GrantedKeyword, ManaColor, PermanentType};
    use vizier_content_magic::{StaticOperation, decode_static_operations};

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
            match index {
                0..=3 => {
                    let operations: Vec<_> = compiled.abilities[1..]
                        .iter()
                        .flat_map(|ability| {
                            decode_static_operations(&ability.program).expect("static operations")
                        })
                        .collect();
                    let expected = match index {
                        0 => vec![
                            StaticOperation::ChangeSelectedCardTypes {
                                card_types: [
                                    Some(PermanentType::Artifact),
                                    Some(PermanentType::Creature),
                                    None,
                                    None,
                                ],
                                subtype: Some("Insect"),
                                type_change: CardTypeChangeMode::Replace,
                            },
                            StaticOperation::SetConstantBasePowerToughness {
                                power: 0,
                                toughness: 1,
                            },
                            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Indestructible),
                            StaticOperation::RemoveAllAbilities {
                                continues_until_end_of_turn_after_source_leaves: false,
                            },
                        ],
                        1 => vec![
                            StaticOperation::ChangeSelectedCardTypes {
                                card_types: [None; 4],
                                subtype: Some("Wall"),
                                type_change: CardTypeChangeMode::RetainExisting,
                            },
                            StaticOperation::SetConstantBasePowerToughness {
                                power: 0,
                                toughness: 4,
                            },
                            StaticOperation::GrantSelectedKeyword(GrantedKeyword::Defender),
                            StaticOperation::AddColorSet(ManaColor::Blue.runtime_bit()),
                            StaticOperation::RemoveAllAbilities {
                                continues_until_end_of_turn_after_source_leaves: false,
                            },
                        ],
                        2 => vec![
                            StaticOperation::ModifyPowerToughness {
                                power: -3,
                                toughness: 0,
                                keyword: None,
                            },
                            StaticOperation::RemoveAllAbilities {
                                continues_until_end_of_turn_after_source_leaves: false,
                            },
                        ],
                        3 => vec![StaticOperation::CanBlockAnyNumber],
                        _ => unreachable!(),
                    };
                    if index == 0 {
                        assert_eq!(operations.len(), expected.len());
                    }
                    for operation in expected {
                        assert!(
                            operations.contains(&operation),
                            "{operation:?} absent from {operations:?}"
                        );
                    }
                }
                7 => {
                    let grant = compiled.abilities.last().expect("keyword grant");
                    assert_eq!(grant.static_condition, Some(crate::EffectCondition::AttachedObjectHasOtherAura));
                    assert!(grant.static_selector.as_ref().is_some_and(crate::StaticPermanentSelector::attached_to_source));
                    assert!(grant.spec.effects.is_empty());
                    for keyword in [GrantedKeyword::FirstStrike, GrantedKeyword::Lifelink] {
                        assert!(grant.program.operations.windows(2).any(|pair| matches!(pair,
                            [vizier_rules::Operation::ConstInt { out, value },
                            vizier_rules::Operation::EmitContribution { kind: vizier_rules::ContributionKind::GrantKeyword, inputs }]
                            if *value == keyword.runtime_tag() && inputs == &[*out]
                        )));
                    }
                }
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
}
