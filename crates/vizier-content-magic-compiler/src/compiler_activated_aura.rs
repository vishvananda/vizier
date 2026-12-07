#[cfg(test)]
use crate::{EffectSpec, ZoneMoveDestination, ZoneMovePlacement};

#[path = "compiler_activated_aura_attached_return.rs"]
pub(super) mod attached_return;
#[path = "compiler_activated_aura/attached_type_pump.rs"]
pub(crate) mod attached_type_pump;
#[cfg(test)]
#[path = "compiler_activated_aura_pump.rs"]
mod pump;
#[cfg(test)]
#[path = "compiler_activated_aura_return.rs"]
mod return_effect;

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::compiles_attached_permanent_discard_untap_grant();
    tests::compiles_and_renders_attached_combat_prevention_and_distinct_power_activation();
    attached_return::tests::attached_creature_owner_hand_return_compiles_to_attached_move();
    pump::tests::compiles_and_renders_attached_creature_pump();
    return_effect::tests::compiles_and_renders_attached_creature_and_source_return();
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn compiles_attached_permanent_discard_untap_grant() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000901",
            "name": "Generic Permanent Lock",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "mana_cost": "{3}{U}",
            "oracle_text": "Enchant permanent\nWhen this Aura enters, tap enchanted permanent.\nEnchanted permanent doesn't untap during its controller's untap step.\nEnchanted permanent has \"Discard two artifact cards: Untap this permanent.\"",
            "keywords": ["Enchant"],
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled =
            crate::compile_json_line(&source, &ruleset).expect("complete permanent lock");
        assert!(compiled.abilities.iter().any(|ability| {
            ability.spec.additional_costs
                == [crate::AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::DiscardPermanentsOfType {
                        count: 2,
                        permanent_type: crate::PermanentType::Artifact,
                    },
                )]
        }));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }

    pub(super) fn compiles_and_renders_attached_combat_prevention_and_distinct_power_activation() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000903", "name": "Generic Coven Aura", "layout": "normal", "mana_cost": "{W}", "type_line": "Enchantment — Aura", "keywords": ["Enchant", "Coven"],
            "oracle_text": "Enchant creature\nEnchanted creature has defender.\nPrevent all combat damage that would be dealt by enchanted creature.\nCoven — {2}{W}, Sacrifice this Aura: Exile enchanted creature. Activate only if you control three or more creatures with different powers.",
        }).to_string();
        crate::compiler::assert_packet_artifact_round_trip(&source);
        let rules = crate::default_ruleset().unwrap();
        let compiled = crate::compile_json_line(&source, &rules).expect("compile");
        let exile = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == crate::AbilityKind::Activated)
            .expect("Coven exile");
        assert!(exile.spec.targets.is_empty());
        assert!(matches!(
            exile.spec.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::MoveAttachedObject {
                    policy: crate::MagicAttachedMovementPolicy {
                        tapped: false,
                        shuffle_library: false
                    },
                    destination: ZoneMoveDestination::SharedRegion {
                        region: vizier_rules::RegionKind::Exile,
                        placement: ZoneMovePlacement::Top,
                    },
                }
            )]
        ));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&compiled)).unwrap();
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
    }
}
