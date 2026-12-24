#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        EffectCondition, GrantedKeyword, PermanentType, StaticDamageCondition, StaticDamageOutcome,
        StaticDamageRecipient, StaticDamageSource, StaticObjectRelation, StaticRestriction,
    };

    pub(crate) fn conditional_damage_prevention_compiles_and_renders() {
        for (keyword, granted) in [
            ("double strike", GrantedKeyword::DoubleStrike),
            ("flying", GrantedKeyword::Flying),
        ] {
            let oracle_text = format!(
                "Enchant creature\nEnchanted creature has {keyword} as long as it's an enchantment. Otherwise, prevent all damage that would be dealt by enchanted creature."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000993",
                "name": "Generic Conditional Armament Aura",
                "layout": "normal",
                "mana_cost": "{2}{W}",
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "keywords": ["Enchant"]
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let rules = crate::default_ruleset().expect("ruleset");
            let compiled = crate::compile_json_line(&source, &rules).unwrap_or_else(|failure| {
                panic!("Oracle compilation failed: {:#?}", failure.diagnostics)
            });
            let static_abilities = compiled
                .abilities
                .iter()
                .filter(|ability| ability.spec.kind == crate::AbilityKind::Static)
                .collect::<Vec<_>>();
            assert_eq!(static_abilities.len(), 2);
            let grant = static_abilities[0];
            assert_eq!(
                grant.static_condition,
                Some(EffectCondition::AttachedObjectHasPermanentType(
                    PermanentType::Enchantment
                ))
            );
            assert_eq!(
                grant.static_selector.as_ref().unwrap().object_relation,
                StaticObjectRelation::AttachedToSource
            );
            assert!(grant.keywords.contains(&granted));
            assert!(grant.program.operations.iter().any(|op| matches!(
                op,
                vizier_rules::Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::GrantKeyword,
                    ..
                }
            )));
            assert_eq!(
                crate::decode_static_restriction(&static_abilities[1].program),
                Ok(StaticRestriction::DamageInterception {
                    source: StaticDamageSource::AttachedObject,
                    recipient: StaticDamageRecipient::All,
                    condition: StaticDamageCondition::AttachedObjectNotEnchantment,
                    outcome: StaticDamageOutcome::Prevent,
                })
            );
            assert!(
                static_abilities
                    .iter()
                    .all(|ability| ability.uses_attached_object)
            );
            let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{:?}", rendered.errors);
            assert_eq!(
                rendered.plain_text(&catalog).expect("rendered text"),
                oracle_text
            );
        }
    }
}
