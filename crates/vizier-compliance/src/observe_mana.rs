use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};
use vizier_magic::MagicEngine;
use vizier_magic::state::{ManaExpiry, ManaKind, ManaRestrictionId, ManaRiderId, ManaUnit};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;

pub(super) fn pools(
    engine: &MagicEngine,
    labels: &BTreeMap<PlayerId, String>,
    aliases: &BTreeMap<String, ObjectId>,
) -> Result<Vec<proto::ManaPoolDescriptor>, ComplianceError> {
    engine
        .state()
        .active_instance()
        .players
        .iter()
        .map(|(player, state)| {
            Ok(proto::ManaPoolDescriptor {
                player: super::label(labels, *player)?.to_owned(),
                units: state
                    .mana
                    .iter()
                    .map(|mana| unit(engine, aliases, mana))
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

fn unit(
    engine: &MagicEngine,
    aliases: &BTreeMap<String, ObjectId>,
    mana: &ManaUnit,
) -> Result<proto::ManaUnit, ComplianceError> {
    Ok(proto::ManaUnit {
        kind: match mana.kind {
            ManaKind::White => proto::ManaKind::White,
            ManaKind::Blue => proto::ManaKind::Blue,
            ManaKind::Black => proto::ManaKind::Black,
            ManaKind::Red => proto::ManaKind::Red,
            ManaKind::Green => proto::ManaKind::Green,
            ManaKind::Colorless => proto::ManaKind::Colorless,
        }
        .into(),
        amount: mana.amount.get(),
        source: aliases.iter().find_map(|(alias, object)| {
            engine
                .object_reference_matches(&mana.source, *object)
                .then(|| alias.clone())
        }),
        snow: mana.snow,
        restrictions: mana
            .restrictions
            .iter()
            .map(|restriction| restriction_name(engine, *restriction))
            .collect::<Result<_, _>>()?,
        riders: mana
            .riders
            .iter()
            .map(|rider| match rider {
                ManaRiderId(1) => Ok("uncounterable_if_spent".to_owned()),
                _ => Err(ComplianceError::fault("mana rider has no portable name")),
            })
            .collect::<Result<_, _>>()?,
        expires: match mana.expires {
            ManaExpiry::Step => proto::ManaExpiry::Step,
            ManaExpiry::Phase => proto::ManaExpiry::Phase,
            ManaExpiry::Turn => proto::ManaExpiry::Turn,
            ManaExpiry::Never => proto::ManaExpiry::Never,
        }
        .into(),
    })
}

fn restriction_name(
    engine: &MagicEngine,
    restriction: ManaRestrictionId,
) -> Result<String, ComplianceError> {
    use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
    let catalog = engine.card_pack().catalog();
    match restriction.definition() {
        Some(Restriction::CastSpellWithCardTypeOrNonSpellCosts(card_type)) => catalog
            .registries
            .card_types
            .get(card_type)
            .map(|entry| {
                format!(
                    "cast_{}_spells_or_nonspell_costs",
                    entry.external_id.to_ascii_lowercase()
                )
            })
            .ok_or_else(|| ComplianceError::fault("mana restriction has no portable name")),
        Some(Restriction::CastEquipmentOrActivateEquip) => {
            Ok("cast_equipment_spell_or_activate_equip_ability".to_owned())
        }
        Some(Restriction::PayCumulativeUpkeep) => Ok("pay cumulative upkeep costs".to_owned()),
        Some(Restriction::ActivateAbility) => Ok("activate_abilities".to_owned()),
        Some(Restriction::NotForGenericCosts) => Ok("not_for_generic_costs".to_owned()),
        Some(Restriction::CastAnySpell) => Ok("cast_spells".to_owned()),
        Some(Restriction::CastSpellWithCardType(card_type)) => catalog
            .registries
            .card_types
            .get(card_type)
            .map(|entry| format!("cast_{}_spells", entry.external_id.to_ascii_lowercase()))
            .ok_or_else(|| ComplianceError::fault("mana restriction has no portable name")),
        Some(Restriction::ActivateAbilityOfCardType(card_type)) => catalog
            .registries
            .card_types
            .get(card_type)
            .map(|entry| {
                format!(
                    "activate_{}_permanent_abilities",
                    entry.external_id.to_ascii_lowercase()
                )
            })
            .ok_or_else(|| ComplianceError::fault("mana restriction has no portable name")),
        None => Err(ComplianceError::fault(
            "mana restriction has no portable name",
        )),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn child_observation_does_not_report_parent_mana() {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/foundation/subgames/child-opening.mtg"
        ));
        let result = crate::execute_source(source.as_bytes(), "child-opening.mtg");
        assert_eq!(result.code, 0, "{:?}", result.output);
        let facts = String::from_utf8(result.output).unwrap();
        assert!(!facts.contains(".mana["), "{facts}");
    }

    #[test]
    fn observation_reports_unspent_mana_and_its_sacrificed_source() {
        let source = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../compliance/cases/sets/2ED/black-lotus-pays-for-spell.mtg"
        ))
        .replace("colored red 3", "colored red 1");
        let result = crate::execute_source(source.as_bytes(), "remaining-mana.mtg");
        assert_eq!(result.code, 0, "{:?}", result.output);
        let facts = String::from_utf8(result.output).unwrap();
        for fact in [
            "A.mana[0].kind = red;",
            "A.mana[0].amount = 2;",
            "A.mana[0].source = $lotus;",
        ] {
            assert!(facts.contains(fact), "missing {fact}: {facts}");
        }
    }

    #[test]
    fn observation_does_not_retain_the_fixture_mana_after_payment() {
        crate::aura_packet_review_tests::leyline_requires_a_legendary_creature_and_cannot_pay_activation_costs();
        crate::aura_packet_review_tests::leyline_mixed_mana_pays_five_colors_and_ward_counters_without_payment();
        for (name, source) in [
            (
                "spent-mana.mtg",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../compliance/cases/foundation/01-life/bolt-damages-player.mtg"
                )),
            ),
            (
                "leshrac-s-sigil.mtg",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../compliance/cases/sets/ICE/leshrac-s-sigil.mtg"
                )),
            ),
            (
                "freyalise-s-charm.mtg",
                include_str!(concat!(
                    env!("CARGO_MANIFEST_DIR"),
                    "/../../compliance/cases/sets/ICE/freyalise-s-charm.mtg"
                )),
            ),
        ] {
            let result = crate::execute_source(source.as_bytes(), name);
            assert_eq!(result.code, 0, "{name}: {:?}", result.output);
            let facts = String::from_utf8(result.output).unwrap();
            assert!(!facts.contains("A.mana["), "{name}: {facts}");
        }
    }
}
