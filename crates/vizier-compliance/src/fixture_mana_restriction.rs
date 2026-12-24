//! Reads the portable name of a spending restriction (CR 106.6) back into the
//! IDs that a unit of a starting pool carries.
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    ManaColor, ManaPayments, ManaSpendAlternative, ManaSpendAtom, ManaSpendFact, ManaSpendLiteral,
    ManaSpendQuality, ManaSpendRestrictionDefinition, ManaSpendSubjectFact, SemanticRegistries,
    mana_spend_name, mana_spend_terms,
};
use vizier_magic::state::ManaRestrictionId;

use crate::ComplianceError;

type Alternative = ManaSpendAlternative<ManaSpendQuality>;
type Literal = ManaSpendLiteral<ManaSpendQuality>;

pub(super) fn parse(
    registries: &SemanticRegistries,
    key: &str,
) -> Result<Vec<ManaRestrictionId>, ComplianceError> {
    let unknown = || ComplianceError::invalid(format!("unknown mana restriction {key}"));
    let definitions = if key == "not_for_generic_costs" {
        vec![ManaSpendRestrictionDefinition::NotForGenericCosts]
    } else {
        let alternatives = alternatives(registries, key).ok_or_else(unknown)?;
        let terms = mana_spend_terms(alternatives, ManaSpendQuality::Any).ok_or_else(unknown)?;
        // A restriction has one name, so any other spelling is refused.
        if mana_spend_name(&terms, registries).as_deref() != Some(key) {
            return Err(unknown());
        }
        terms
            .into_iter()
            .map(ManaSpendRestrictionDefinition::Term)
            .collect()
    };
    definitions
        .into_iter()
        .map(|definition| {
            ManaRestrictionId::from_definition(definition)
                .ok_or_else(|| ComplianceError::invalid("mana restriction exceeds state bounds"))
        })
        .collect()
}

fn positive(atom: ManaSpendAtom<ManaSpendQuality>) -> Literal {
    Literal {
        atom,
        negated: false,
    }
}

fn alternative(payments: u8, literals: Vec<Literal>) -> Alternative {
    Alternative { payments, literals }
}

/// The card type with this lowercase name, as a literal.
fn card_type(registries: &SemanticRegistries, name: &str) -> Option<Literal> {
    let found = registries
        .card_types
        .entries()
        .iter()
        .find(|entry| entry.external_id.to_ascii_lowercase() == name)?;
    let id = registries.card_types.id_for(&found.external_id)?;
    Some(positive(ManaSpendAtom::Quality(
        ManaSpendQuality::CardType(id),
    )))
}

fn alternatives(registries: &SemanticRegistries, key: &str) -> Option<Vec<Alternative>> {
    let cast = |literal| alternative(ManaPayments::CAST, vec![literal]);
    let not_cast = || alternative(ManaPayments::NOT_CAST, Vec::new());
    if key == "pay_costs_other_than_casting_spells" {
        return Some(vec![not_cast()]);
    }
    if key == "cast_an_equipment_spell_or_activate_an_equip_ability" {
        let equipment = registries.subtypes.id_for("Equipment")?;
        return Some(vec![
            cast(positive(ManaSpendAtom::Quality(ManaSpendQuality::Subtype(
                equipment,
            )))),
            alternative(
                ManaPayments::ACTIVATE,
                vec![positive(ManaSpendAtom::Subject(
                    ManaSpendSubjectFact::Equip,
                ))],
            ),
        ]);
    }
    if let Some(name) = key
        .strip_prefix("cast_")
        .and_then(|rest| rest.strip_suffix("_spells_or_pay_nonspell_costs"))
    {
        return Some(vec![cast(card_type(registries, name)?), not_cast()]);
    }
    if let Some((first, second)) = key
        .strip_prefix("cast_")
        .and_then(|rest| rest.strip_suffix("_spells"))
        .and_then(|rest| rest.split_once("_or_"))
        && let Some(first) = card_type(registries, first)
        && let Some(second) = card_type(registries, second)
    {
        return Some(vec![cast(first), cast(second)]);
    }
    clauses(key)
        .into_iter()
        .map(|part| clause(registries, part))
        .collect()
}

/// The clauses that "or" joins. Only a verb starts a clause, so the "or" of
/// "4 or greater" does not.
fn clauses(key: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut start = 0;
    for (index, separator) in key.match_indices("_or_") {
        let next = &key[index + separator.len()..];
        if ["cast_", "activate_", "pay_"]
            .into_iter()
            .any(|verb| next.starts_with(verb))
        {
            found.push(&key[start..index]);
            start = index + separator.len();
        }
    }
    found.push(&key[start..]);
    found
}

fn clause(registries: &SemanticRegistries, part: &str) -> Option<Alternative> {
    if part == "pay_cumulative_upkeep_costs" {
        Some(alternative(ManaPayments::CUMULATIVE_UPKEEP, Vec::new()))
    } else if part == "activate_abilities" {
        Some(alternative(ManaPayments::ACTIVATE, Vec::new()))
    } else if let Some(rest) = part.strip_prefix("activate_abilities_of_") {
        if let Some(literals) = phrase(registries, rest, "permanents") {
            Some(alternative(ManaPayments::ACTIVATE_PERMANENT, literals))
        } else {
            Some(alternative(
                ManaPayments::ACTIVATE,
                phrase(registries, rest, "sources")?,
            ))
        }
    } else {
        Some(alternative(
            ManaPayments::CAST,
            phrase(registries, part.strip_prefix("cast_")?, "spells")?,
        ))
    }
}

/// Quality words, the noun, then the qualities that follow it.
fn phrase(registries: &SemanticRegistries, text: &str, noun: &str) -> Option<Vec<Literal>> {
    let words = prefixes(registries);
    let mut literals = Vec::new();
    let mut rest = text;
    let mut after = loop {
        if let Some(after) = rest.strip_prefix(noun) {
            break after;
        }
        // The longest name wins, so that one name can begin another.
        let (literal, remaining) = words
            .iter()
            .filter_map(|(word, literal)| {
                let remaining = rest.strip_prefix(word.as_str())?.strip_prefix('_')?;
                Some((*literal, remaining))
            })
            .min_by_key(|(_, remaining)| remaining.len())?;
        literals.push(literal);
        rest = remaining;
    };
    while !after.is_empty() {
        let (fact, remaining) = suffix(after)?;
        literals.push(positive(ManaSpendAtom::Quality(ManaSpendQuality::Fact(
            fact,
        ))));
        after = remaining;
    }
    Some(literals)
}

fn suffix(text: &str) -> Option<(ManaSpendFact, &str)> {
    for (words, fact) in [
        ("_with_x_in_their_mana_costs", ManaSpendFact::VariableCost),
        ("_with_no_abilities", ManaSpendFact::NoAbilities),
        ("_of_the_chosen_type", ManaSpendFact::ChosenCreatureType),
    ] {
        if let Some(remaining) = text.strip_prefix(words) {
            return Some((fact, remaining));
        }
    }
    let (value, remaining) = text
        .strip_prefix("_with_mana_value_")?
        .split_once("_or_greater")?;
    Some((
        ManaSpendFact::ManaValueAtLeast(value.parse().ok()?),
        remaining,
    ))
}

/// Every word that can come before the noun. Bounded by the registries.
fn prefixes(registries: &SemanticRegistries) -> Vec<(String, Literal)> {
    let quality = |quality| positive(ManaSpendAtom::Quality(quality));
    let mut words = vec![
        (
            "commander".to_owned(),
            quality(ManaSpendQuality::Fact(ManaSpendFact::Commander)),
        ),
        ("colorless".to_owned(), quality(ManaSpendQuality::Colorless)),
        (
            "multicolored".to_owned(),
            quality(ManaSpendQuality::Multicolored),
        ),
    ];
    for (name, color) in [
        ("white", ManaColor::White),
        ("blue", ManaColor::Blue),
        ("black", ManaColor::Black),
        ("red", ManaColor::Red),
        ("green", ManaColor::Green),
    ] {
        words.push((name.to_owned(), quality(ManaSpendQuality::Color(color))));
    }
    let lower = |name: &str| name.to_ascii_lowercase().replace(' ', "_");
    for entry in registries.supertypes.entries() {
        if let Some(id) = registries.supertypes.id_for(&entry.external_id) {
            words.push((
                lower(&entry.external_id),
                quality(ManaSpendQuality::Supertype(id)),
            ));
        }
    }
    for entry in registries.subtypes.entries() {
        if let Some(id) = registries.subtypes.id_for(&entry.external_id) {
            words.push((
                lower(&entry.external_id),
                quality(ManaSpendQuality::Subtype(id)),
            ));
        }
    }
    for entry in registries.card_types.entries() {
        if let Some(id) = registries.card_types.id_for(&entry.external_id) {
            let found = quality(ManaSpendQuality::CardType(id));
            let name = lower(&entry.external_id);
            words.push((
                format!("non{name}"),
                Literal {
                    negated: true,
                    ..found
                },
            ));
            words.push((name, found));
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn a_pool_states_each_restriction_by_its_one_name() {
        use vizier_content_magic::content_parts::{load_pack_cards, supported_playtest_pack};
        // The registries are shared rows, so no card is named.
        let content =
            load_pack_cards(&supported_playtest_pack(), &[]).expect("supported playtest cardpack");
        let catalog = content.catalog();
        for name in [
            "cast_creature_spells",
            "cast_elf_creature_spells",
            "cast_noncreature_spells",
            "cast_creature_spells_with_mana_value_4_or_greater_or_cast_creature_spells_with_x_in_their_mana_costs",
            "cast_spells",
            "cast_elf_spells_or_activate_abilities_of_elf_sources",
            "cast_artifact_spells_or_activate_abilities_of_artifact_permanents",
            "cast_instant_or_sorcery_spells",
            "cast_artifact_spells_or_pay_nonspell_costs",
            "cast_an_equipment_spell_or_activate_an_equip_ability",
            "pay_cumulative_upkeep_costs",
            "pay_costs_other_than_casting_spells",
            "activate_abilities",
            "activate_abilities_of_artifact_permanents",
            "not_for_generic_costs",
        ] {
            assert!(parse(&catalog.registries, name).is_ok(), "{name}");
        }
        for name in [
            "cast_creature",
            "cast_creature_spells_or_cast_creature_spells",
        ] {
            assert!(parse(&catalog.registries, name).is_err(), "{name}");
        }
    }
}
