//! The one sentence that says what restricted mana can be spent on (CR 106.6).
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::{
    fragments::TokenBuilder,
    token::{RulesTextToken, TermCase},
};
use crate::{DefinitionCatalog, ManaSpendQuality, ManaSpendTerm, ManaWord};

pub(super) fn append(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    terms: &[ManaSpendTerm<ManaSpendQuality>],
) {
    let Some(words) = crate::mana_spend_sentence(terms, &catalog.registries) else {
        output.text(" Spend this mana only to unsupported.");
        return;
    };
    for word in words {
        match word {
            ManaWord::Text(value) => output.text(value),
            ManaWord::CardType(id) => {
                output.token(RulesTextToken::CardType(id, TermCase::Lowercase));
            }
            ManaWord::Subtype(id) => {
                output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
            }
            ManaWord::Color(color) => {
                output.token(RulesTextToken::Color(color, TermCase::Lowercase));
            }
            ManaWord::VariableSymbol => output.text("{X}"),
            ManaWord::ColorlessSymbol => output.text("{C}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::append_mana_spend_restrictions;
    use super::*;
    use crate::{
        ManaPayments, ManaSpendAlternative, ManaSpendAtom, ManaSpendLiteral,
        ManaSpendRestrictionDefinition, ManaSpendSubjectFact,
    };

    fn catalog() -> DefinitionCatalog {
        crate::test_packs::supported().catalog
    }

    type Alternative = (u8, Vec<ManaSpendAtom<ManaSpendQuality>>);

    fn render(catalog: &DefinitionCatalog, alternatives: &[Alternative]) -> String {
        let alternatives = alternatives
            .iter()
            .map(|(payments, atoms)| ManaSpendAlternative {
                payments: *payments,
                literals: atoms
                    .iter()
                    .map(|atom| ManaSpendLiteral {
                        atom: *atom,
                        negated: false,
                    })
                    .collect(),
            })
            .collect();
        let restrictions = crate::mana_spend_terms(alternatives, ManaSpendQuality::Any)
            .expect("distinct alternatives")
            .into_iter()
            .map(ManaSpendRestrictionDefinition::Term)
            .collect::<Vec<_>>();
        let mut output = TokenBuilder::default();
        append_mana_spend_restrictions(&mut output, catalog, &restrictions);
        output
            .finish()
            .iter()
            .map(|token| token.plain_text(catalog).expect("registered token"))
            .collect()
    }

    fn quality(quality: ManaSpendQuality) -> ManaSpendAtom<ManaSpendQuality> {
        ManaSpendAtom::Quality(quality)
    }

    #[test]
    fn a_single_alternative_is_one_sentence() {
        let catalog = catalog();
        let elf = catalog.registries.subtypes.id_for("Elf").expect("Elf");
        let creature = catalog
            .registries
            .card_types
            .id_for("Creature")
            .expect("Creature");
        assert_eq!(
            render(
                &catalog,
                &[(
                    ManaPayments::CAST,
                    vec![
                        quality(ManaSpendQuality::CardType(creature)),
                        quality(ManaSpendQuality::Subtype(elf)),
                    ]
                )]
            ),
            " Spend this mana only to cast Elf creature spells."
        );
        assert_eq!(
            render(
                &catalog,
                &[(
                    ManaPayments::ACTIVATE_PERMANENT,
                    vec![quality(ManaSpendQuality::CardType(creature))]
                )]
            ),
            " Spend this mana only to activate abilities of creatures."
        );
    }

    #[test]
    fn a_union_of_alternatives_is_one_sentence_joined_with_or() {
        let catalog = catalog();
        let elf = catalog.registries.subtypes.id_for("Elf").expect("Elf");
        let elf = quality(ManaSpendQuality::Subtype(elf));
        assert_eq!(
            render(
                &catalog,
                &[
                    (ManaPayments::CAST, vec![elf]),
                    (ManaPayments::ACTIVATE, vec![elf]),
                ]
            ),
            " Spend this mana only to cast Elf spells or activate abilities of Elf sources."
        );
        assert_eq!(
            render(
                &catalog,
                &[
                    (
                        ManaPayments::CAST,
                        vec![quality(ManaSpendQuality::Colorless)]
                    ),
                    (ManaPayments::ACTIVATE, Vec::new()),
                ]
            ),
            " Spend this mana only to cast colorless spells or activate abilities."
        );
    }

    #[test]
    fn printed_forms_keep_their_wording() {
        let catalog = catalog();
        let card_type = |name| {
            quality(ManaSpendQuality::CardType(
                catalog.registries.card_types.id_for(name).expect("type"),
            ))
        };
        assert_eq!(
            render(
                &catalog,
                &[
                    (ManaPayments::NOT_CAST, Vec::new()),
                    (ManaPayments::CAST, vec![card_type("Artifact")]),
                ]
            ),
            " This mana can't be spent to cast nonartifact spells."
        );
        assert_eq!(
            render(&catalog, &[(ManaPayments::NOT_CAST, Vec::new())]),
            " This mana can't be spent to cast spells."
        );
        assert_eq!(
            render(&catalog, &[(ManaPayments::CUMULATIVE_UPKEEP, Vec::new())]),
            " Spend this mana only to pay cumulative upkeep costs."
        );
        assert_eq!(
            render(&catalog, &[(ManaPayments::CAST, Vec::new())]),
            " Spend this mana only to cast spells."
        );
        let equipment = catalog
            .registries
            .subtypes
            .id_for("Equipment")
            .expect("Equipment");
        assert_eq!(
            render(
                &catalog,
                &[
                    (
                        ManaPayments::CAST,
                        vec![quality(ManaSpendQuality::Subtype(equipment))]
                    ),
                    (
                        ManaPayments::ACTIVATE,
                        vec![ManaSpendAtom::Subject(ManaSpendSubjectFact::Equip)]
                    ),
                ]
            ),
            " Spend this mana only to cast an Equipment spell or activate an equip ability."
        );
    }
}
