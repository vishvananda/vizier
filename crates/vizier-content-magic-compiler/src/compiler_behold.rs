//! Behold's printed cost belongs to the shared additional-cost owner (CR 701.4).
#[cfg(test)]
use crate::AdditionalCostSpec;

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn assert_foundation() {
        behold_oracle_costs_render_and_round_trip();
    }

    pub(crate) fn behold_oracle_costs_render_and_round_trip() {
        let ruleset = crate::default_ruleset().unwrap();
        for (name, types, text) in [
            (
                "Generic Behold Spell",
                "Instant",
                "As an additional cost to cast this spell, behold a Dragon or pay {1}.\nTarget creature gets -3/-3 until end of turn.",
            ),
            (
                "Generic Behold Flash",
                "Sorcery",
                "You may cast this spell as though it had flash if you behold a Dragon as an additional cost to cast it.\nGeneric Behold Flash deals 4 damage to target creature or planeswalker.",
            ),
            (
                "Generic Behold Permanent",
                "Creature — Merfolk",
                "As an additional cost to cast this spell, behold a Merfolk or pay {2}.\nWhen this creature enters, create a 1/1 white and blue Merfolk creature token.",
            ),
            (
                "Generic Behold Mana",
                "Creature — Elf",
                "As an additional cost to cast this spell, behold an Elf or pay {2}.\n{T}: Add {G}{G}. Activate only if there is an Elf card in your graveyard.",
            ),
            (
                "Generic Behold Multiple Abilities",
                "Creature — Elf",
                "As an additional cost to cast this spell, behold an Elf or pay {2}.\n{T}: Add {G}{G}. Activate only if there is an Elf card in your graveyard.\n{T}: Add {G}.",
            ),
        ] {
            let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000be40", "name":name, "layout":"normal", "mana_cost":"{1}{U}", "type_line":types, "power":"2", "toughness":"3", "oracle_text":text, "keywords":["Behold"]}).to_string();
            let compiled = crate::compile_json_line(&source, &ruleset).unwrap();
            assert_eq!(
                compiled.coverage.status,
                crate::CoverageStatus::Parsed,
                "{text}: {:?}",
                compiled.coverage
            );
            assert!(compiled.abilities.iter().any(|ability| matches!(
                ability.spec.additional_costs.as_slice(),
                [AdditionalCostSpec::Extension(
                    crate::AdditionalCostExtension::Behold { .. }
                )]
            )));
            assert_eq!(
                compiled
                    .abilities
                    .iter()
                    .map(|ability| ability.ordinal)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len(),
                compiled.abilities.len()
            );
            let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
            let bytes = crate::compile_cardpack_artifact(&source, &evidence).unwrap();
            let loaded = crate::load_cardpack(&bytes).unwrap();
            assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
            let report = vizier_content_magic::RulesTextRenderer::new(
                &loaded.catalog,
                vizier_content_magic::ReminderPolicy::None,
            )
            .render_card(loaded.catalog.cards[0].id);
            assert!(report.is_complete(), "{text}: {report:?}");
            assert_eq!(report.plain_text(&loaded.catalog).unwrap(), text);
        }
    }
}
