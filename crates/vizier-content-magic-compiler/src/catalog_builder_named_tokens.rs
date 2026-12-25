//! The definition of a token that only a name means (rule 111.11): the
//! characteristics and abilities of the card of that name. The compiler of the
//! creating card gives the name alone; the linker holds both cards.
//!
//! Work: one pass over the cards of the pack and one over the token
//! definitions that names mean.

use std::collections::BTreeMap;

use vizier_content_magic::{ColorSet, CostExprId, TokenDefId, TokenDefinition};

use super::{CatalogBuilder, numbers::parse_number, registered_type_line, registry_id};
use super::{colors_from_cost, parse_colors, parse_mana_cost, transform_faces};
use crate::token_key::TokenKey;
use crate::{CatalogError, CompiledCard, CompiledToken};

/// The card that a name means and the token definition with its abilities.
pub(super) struct Named<'a> {
    card: &'a CompiledCard,
    token: CompiledToken,
}

/// Find the card of each name among the definitions. It must be an ordinary
/// printed card with one face, which a permanent can have.
pub(super) fn find<'a>(
    cards: impl Iterator<Item = &'a CompiledCard>,
    tokens: &BTreeMap<TokenKey, &CompiledToken>,
) -> Result<BTreeMap<String, Named<'a>>, CatalogError> {
    let mut wanted = tokens
        .values()
        .filter(|token| token.spec.named_card)
        .map(|token| (token.spec.name.as_str(), &token.spec))
        .collect::<BTreeMap<_, _>>();
    let mut found = BTreeMap::new();
    if wanted.is_empty() {
        return Ok(found);
    }
    for card in cards {
        if card.card.layout != crate::Layout::Normal
            || card.card.local_id.is_some()
            || card.card.faces.len() != 1
        {
            continue;
        }
        let Some(spec) = wanted.remove(card.card.name.as_str()) else {
            continue;
        };
        let face = &card.card.faces[0];
        let permanent = face.type_line.card_types.iter().all(|kind| {
            matches!(
                kind.as_str(),
                "Artifact" | "Creature" | "Enchantment" | "Land" | "Planeswalker"
            )
        });
        // An emblem of an ability is bound to a face, and an Aura needs a host.
        if !permanent
            || !card.emblems.is_empty()
            || face.type_line.subtypes.iter().any(|kind| kind == "Aura")
        {
            return Err(CatalogError::InvalidReference);
        }
        found.insert(
            card.card.name.clone(),
            Named {
                card,
                token: CompiledToken {
                    spec: spec.clone(),
                    abilities: card.abilities.clone(),
                },
            },
        );
    }
    if wanted.is_empty() {
        Ok(found)
    } else {
        Err(CatalogError::InvalidReference)
    }
}

/// Put each found definition in the place of the name alone.
pub(super) fn bind<'a>(
    tokens: &mut BTreeMap<TokenKey, &'a CompiledToken>,
    named: &'a BTreeMap<String, Named<'_>>,
) {
    for definition in named.values() {
        tokens.insert(TokenKey::new(&definition.token.spec), &definition.token);
    }
}

impl CatalogBuilder {
    /// The token row of a named card: the card's own characteristics.
    pub(super) fn add_named_token(
        &mut self,
        id: TokenDefId,
        named: &Named<'_>,
    ) -> Result<(), CatalogError> {
        let compiled = named.card;
        let face = &compiled.card.faces[0];
        let cost: CostExprId = self.catalog.next_cost_id()?;
        let mana_cost = parse_mana_cost(&face.mana_symbols)?;
        let colors: ColorSet = face
            .colors
            .as_deref()
            .map(parse_colors)
            .transpose()?
            .unwrap_or_else(|| colors_from_cost(&mana_cost));
        self.catalog.push_cost(mana_cost);
        let abilities = self.add_abilities(
            named.token.abilities.iter(),
            vizier_content_magic::AbilityOwner::Token(id),
            &face.name,
            true,
        )?;
        let keywords = transform_faces::keywords(compiled, 0)
            .iter()
            .map(|keyword| registry_id(&self.catalog.registries().keywords, keyword))
            .collect::<Result<Vec<_>, _>>()?;
        self.catalog.push_token(TokenDefinition {
            transform_into: None,
            id,
            name: registry_id(&self.catalog.registries().card_names, &face.name)?,
            mana_cost: cost,
            colors,
            printed_colors: Vec::new(),
            type_line: registered_type_line(self.catalog.registries(), &face.type_line)?,
            power: parse_number(face.power.as_deref())?,
            toughness: parse_number(face.toughness.as_deref())?,
            loyalty: parse_number(face.loyalty.as_deref())?,
            abilities,
            keywords,
            abilities_as_sentence: false,
            self_reference_is_creature: false,
            copy_changes: Vec::new(),
        });
        Ok(())
    }
}
