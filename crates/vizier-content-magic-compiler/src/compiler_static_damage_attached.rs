use crate::{
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
    StaticRestriction,
};

#[cfg(test)]
pub(super) fn assert_packet_contracts() {
    tests::identifies_attached_creature_as_combat_damage_source();
    tests::attached_prevention_compiles_renders_and_roundtrips();
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn attached_prevention_compiles_renders_and_roundtrips() {
        let rules = crate::default_ruleset().unwrap();
        for (direction, damage_source, recipient) in [
            (
                "by",
                StaticDamageSource::AttachedObject,
                StaticDamageRecipient::All,
            ),
            (
                "to",
                StaticDamageSource::Any,
                StaticDamageRecipient::AttachedObject,
            ),
            (
                "to and dealt by",
                StaticDamageSource::Any,
                StaticDamageRecipient::AttachedObjectAndSource,
            ),
        ] {
            let text = format!(
                "Enchant creature\nPrevent all damage that would be dealt {direction} enchanted creature."
            );
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-00000000f227",
                "name": "Generic Attached Prevention", "layout": "normal",
                "type_line": "Enchantment — Aura", "oracle_text": text,
            });
            let compiled = crate::compile_json_line(&source.to_string(), &rules).unwrap();
            let original = compiled.abilities[1].program.clone();
            assert_eq!(
                crate::decode_static_restriction(&original),
                Ok(StaticRestriction::DamageInterception {
                    source: damage_source,
                    recipient,
                    condition: StaticDamageCondition::Always,
                    outcome: StaticDamageOutcome::Prevent,
                })
            );
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source.to_string(), &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let rendered =
                crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                    .render_card(pack.catalog.cards[0].id)
                    .plain_text(&pack.catalog)
                    .unwrap();
            assert_eq!(rendered, text);
        }
    }

    pub(super) fn identifies_attached_creature_as_combat_damage_source() {
        let ability = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "Prevent all combat damage that would be dealt by enchanted creature.",
        );
        assert_eq!(
            crate::decode_static_restriction(&ability.program),
            Ok(StaticRestriction::DamageInterception {
                source: StaticDamageSource::AttachedObject,
                recipient: StaticDamageRecipient::All,
                condition: StaticDamageCondition::CombatOnly,
                outcome: StaticDamageOutcome::Prevent,
            })
        );
    }
}
