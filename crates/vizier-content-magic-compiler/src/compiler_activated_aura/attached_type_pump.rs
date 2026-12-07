use crate::{EffectSpec, GrantedKeyword, NumberExpr, PermanentType};

pub(crate) fn effects(
    values: [NumberExpr; 2],
    keyword: Option<GrantedKeyword>,
) -> (Vec<EffectSpec>, &'static str, &'static str) {
    (
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes: crate::CharacteristicValues {
                    values,
                    keys: std::marker::PhantomData,
                },
                selection: crate::MagicCharacteristicSetSelection {
                    color: None,
                    attacking: false,
                    blocking: false,
                    exclude_source: false,
                    relation: crate::MagicCharacteristicSetRelation::AttachedCreatureAndSharedTypes,
                    selector: Some(crate::ObjectSetSelector {
                        color: None,
                        color_negated: false,
                        region: vizier_rules::RegionKind::Battlefield,
                        region_owner: None,
                        permanent_types: vec![PermanentType::Creature],
                        controller: None,
                        owner: None,
                        required_subtypes: Vec::new(),
                        excluded_subtypes: Vec::new(),
                        excluded_keywords: Vec::new(),
                        nontoken: false,
                        tapped: None,
                        tap_history: crate::ObjectSetTapHistory::Any,
                        original_expansion: None,
                        exclude_source: false,
                    }),
                },
                scale_by_count: false,
                rider: keyword,
            },
        )],
        "activated.attached_type_pump_until_end_of_turn",
        "continuous.object_set_power_toughness_until_end_of_turn",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn compiles_a_sacrificed_aura_with_a_shared_type_bonus() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000902",
            "name": "Generic Shared Type Aura",
            "layout": "normal",
            "mana_cost": "{1}{G}",
            "type_line": "Enchantment — Aura",
            "keywords": ["Enchant"],
            "oracle_text": "Enchant creature\nEnchanted creature gets +1/+1.\nSacrifice this Aura: Enchanted creature and other creatures that share a creature type with it get +1/+1 until end of turn."
        })
        .to_string();
        let rules = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_json_line(&source, &rules).expect("Crown Aura compiles");
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("activated Aura bonus");
        assert!(matches!(
            ability.spec.effects.as_slice(),
            [EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
                changes: crate::CharacteristicValues {
                    values: [NumberExpr::Constant(1), NumberExpr::Constant(1)], ..
                },
                selection,
                ..
            })] if selection.relation == crate::MagicCharacteristicSetRelation::AttachedCreatureAndSharedTypes
        ));
        let linked =
            crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).expect("linked");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }
}
