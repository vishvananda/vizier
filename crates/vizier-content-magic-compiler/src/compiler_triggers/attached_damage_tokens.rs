//! Token creation from damage to or by an enchanted creature.
#[cfg(test)]
pub(crate) mod tests {
    use crate::{TriggerEventKind, TriggerSubject};

    pub(crate) fn damage_token_aura_oracles_compile_and_render() {
        let cards = [
            (
                "e71f4fe8-2ecd-450b-8c41-5e38d749f59d",
                "Druid's Call",
                "{1}{G}",
                "Enchant creature\nWhenever enchanted creature is dealt damage, its controller creates that many 1/1 green Squirrel creature tokens.",
                TriggerSubject::DamageRecipientAttachedObject,
                "Squirrel",
            ),
            (
                "582c8030-1d41-4c63-8ed6-06aad398a96c",
                "Pollenbright Wings",
                "{4}{G}{W}",
                "Enchant creature\nEnchanted creature has flying.\nWhenever enchanted creature deals combat damage to a player, create that many 1/1 green Saproling creature tokens.",
                TriggerSubject::AttachedObjectCombatDamage,
                "Saproling",
            ),
        ];
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (oracle_id, name, mana_cost, oracle_text, subject, subtype) in cards {
            let source = serde_json::json!({
                "oracle_id": oracle_id,
                "name": name,
                "layout": "normal",
                "mana_cost": mana_cost,
                "type_line": "Enchantment — Aura",
                "oracle_text": oracle_text,
                "keywords": ["Enchant"],
            })
            .to_string();
            let compiled = crate::compile_oracle_fixture(&source, &ruleset)
                .unwrap_or_else(|error| panic!("{name}: {error:#?}"));
            let ability = compiled
                .abilities
                .iter()
                .find(|ability| {
                    ability.spec.trigger.as_ref().is_some_and(|trigger| {
                        trigger.event == TriggerEventKind::Damage && trigger.subject == subject
                    })
                })
                .expect("attached damage trigger");
            assert_eq!(ability.tokens[0].subtypes, [subtype]);
            let evidence = crate::draft_evidence(&[compiled]).expect("draft evidence");
            let artifact = crate::compile_oracle_fixture_artifact(&source, &evidence)
                .unwrap_or_else(|error| panic!("{name} cardpack: {error:#?}"));
            let catalog = crate::load_cardpack(&artifact)
                .unwrap_or_else(|error| panic!("{name} decode: {error:#?}"))
                .catalog;
            let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{name}: {:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).expect("rendered text"),
                oracle_text,
                "{name}"
            );
        }
    }
}
