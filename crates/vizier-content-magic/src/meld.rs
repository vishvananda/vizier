//! Frozen, typed relationships between the two physical meld cards and their result.
//!
//! Source component names are resolved at catalog construction, never by the
//! engine. A partial catalog can describe a meld card, but cannot supply a pair
//! until all three definitions and their reciprocal relationships are present.

use crate::{CardDefId, CardNameId, CatalogError, ComponentKind, DefinitionCatalog, Layout};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MeldPair {
    pub parts: [CardDefId; 2],
    pub result: CardDefId,
}

impl MeldPair {
    #[must_use]
    pub fn partner(self, part: CardDefId) -> Option<CardDefId> {
        match self.parts {
            [first, second] if part == first => Some(second),
            [first, second] if part == second => Some(first),
            [_, _] => None,
        }
    }
}

impl DefinitionCatalog {
    /// Printed typed component names remain available in a partial catalog.
    #[must_use]
    pub fn meld_component_names(&self, card: CardDefId) -> Option<([CardNameId; 2], CardNameId)> {
        let relation = relation(self, card).ok()?;
        Some((relation.parts, relation.result))
    }

    /// Returns the linked physical pair for a part or the combined result.
    #[must_use]
    pub fn meld_pair(&self, card: CardDefId) -> Option<MeldPair> {
        self.meld_pairs.get(&card).copied()
    }
}

pub(crate) fn index(
    catalog: &DefinitionCatalog,
) -> Result<BTreeMap<CardDefId, MeldPair>, CatalogError> {
    let mut pairs = BTreeMap::new();
    for card in catalog
        .cards
        .iter()
        .filter(|card| card.layout == Layout::Meld)
    {
        let relation = relation(catalog, card.id)?;
        let Some(first) = catalog.definition_for_name(relation.parts[0]) else {
            continue;
        };
        let Some(second) = catalog.definition_for_name(relation.parts[1]) else {
            continue;
        };
        let Some(result) = catalog.definition_for_name(relation.result) else {
            continue;
        };
        let mut parts = [first, second];
        parts.sort();
        let pair = MeldPair { parts, result };
        for member in [first, second, result] {
            if relation != self::relation(catalog, member)? {
                return Err(CatalogError::InvalidReference);
            }
            if pairs
                .insert(member, pair)
                .is_some_and(|previous| previous != pair)
            {
                return Err(CatalogError::InvalidReference);
            }
        }
    }
    for ability in &catalog.abilities {
        if ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .is_some_and(|program| has_meld(&program.operations))
        {
            let crate::AbilityOwner::Face(face) = ability.owner else {
                return Err(CatalogError::InvalidReference);
            };
            let card = catalog
                .face(face)
                .ok_or(CatalogError::InvalidReference)?
                .card;
            let names = self::relation(catalog, card)?;
            let source = catalog.card(card).ok_or(CatalogError::InvalidReference)?;
            if !names.parts.contains(&source.name) {
                return Err(CatalogError::InvalidReference);
            }
        }
    }
    Ok(pairs)
}

fn has_meld(operations: &[vizier_rules::Operation]) -> bool {
    operations.iter().any(|operation| match operation {
        vizier_rules::Operation::ApplyAction {
            kind: vizier_rules::ActionKind::MeldObjects,
            ..
        } => true,
        vizier_rules::Operation::ForEach { operations, .. }
        | vizier_rules::Operation::Simultaneous { operations, .. }
        | vizier_rules::Operation::ProposeZoneMoveThen { operations, .. } => has_meld(operations),
        vizier_rules::Operation::If {
            then_operations,
            else_operations,
            ..
        } => has_meld(then_operations) || has_meld(else_operations),
        _ => false,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Relation {
    parts: [CardNameId; 2],
    result: CardNameId,
}

fn relation(catalog: &DefinitionCatalog, card: CardDefId) -> Result<Relation, CatalogError> {
    let definition = catalog.card(card).ok_or(CatalogError::InvalidReference)?;
    if definition.layout != Layout::Meld || definition.faces.len() != 1 {
        return Err(CatalogError::InvalidReference);
    }
    let mut parts = Vec::new();
    let mut results = Vec::new();
    let mut names = BTreeSet::new();
    let mut external_ids = BTreeSet::new();
    for id in &definition.components {
        let component = catalog
            .component(*id)
            .ok_or(CatalogError::InvalidReference)?;
        if component.card != card
            || !names.insert(component.name)
            || !external_ids.insert(&component.external_id)
        {
            return Err(CatalogError::InvalidReference);
        }
        match component.kind {
            ComponentKind::MeldPart => parts.push(component.name),
            ComponentKind::MeldResult => results.push(component.name),
            ComponentKind::ComboPiece | ComponentKind::Token => {}
        }
    }
    parts.sort();
    let ([first, second], [result]) = (parts.as_slice(), results.as_slice()) else {
        return Err(CatalogError::InvalidReference);
    };
    if !names.contains(&definition.name) {
        return Err(CatalogError::InvalidReference);
    }
    Ok(Relation {
        parts: [*first, *second],
        result: *result,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{CatalogAssembler, ComponentDefId, ComponentDefinition};

    fn catalog() -> (DefinitionCatalog, [CardDefId; 3]) {
        let base = crate::load_cardpack(include_bytes!(
            "../../../fixtures/cardpacks/supported-playtest.vzc"
        ))
        .expect("base catalog")
        .catalog;
        // Keep the relationship fixture independent of later promotions. In
        // particular, a partial fixture must not retain unrelated meld abilities
        // whose owning definitions it deliberately omits.
        let mut builder = CatalogAssembler::new(base.registries.clone());
        for cost in &base.costs {
            builder.push_cost(cost.clone());
        }
        for source in base
            .cards
            .iter()
            .filter(|card| card.faces.len() == 1 && card.components.is_empty())
            .take(3)
        {
            let mut card = source.clone();
            card.id = CardDefId::from_index(u32::try_from(builder.card_count()).unwrap());
            let mut face = base.face(source.default_face).unwrap().clone();
            face.id = crate::FaceDefId::from_index(u32::try_from(builder.face_count()).unwrap());
            face.card = card.id;
            face.abilities.clear();
            card.faces = vec![face.id];
            card.default_face = face.id;
            builder.push_face(face);
            builder.push_card(card);
        }
        let mut catalog = builder.finish().expect("isolated relationship fixture");
        let members: Vec<_> = catalog
            .cards
            .iter()
            .filter(|card| card.faces.len() == 1 && card.components.is_empty())
            .take(3)
            .map(|card| (card.id, card.name))
            .collect();
        let ids = [members[0].0, members[1].0, members[2].0];
        for (card, _) in &members {
            let mut components = Vec::new();
            for (ordinal, (_, name)) in members.iter().enumerate() {
                let id =
                    ComponentDefId::from_index(u32::try_from(catalog.components.len()).unwrap());
                catalog.components.push(ComponentDefinition {
                    id,
                    card: *card,
                    external_id: format!("00000000-0000-4000-8000-{ordinal:012}"),
                    kind: if ordinal == 2 {
                        ComponentKind::MeldResult
                    } else {
                        ComponentKind::MeldPart
                    },
                    name: *name,
                    type_line: "Creature".to_owned(),
                    source_uri: None,
                });
                components.push(id);
            }
            let definition = &mut catalog.cards[card.index() as usize];
            definition.layout = Layout::Meld;
            definition.components = components;
        }
        (catalog, ids)
    }

    pub(crate) fn reciprocal_pair_is_linked_to_typed_definitions_once() {
        let (mut catalog, [first, second, result]) = catalog();
        catalog.cards[first.index() as usize].components.reverse();
        let finished = CatalogAssembler::from_catalog(catalog)
            .finish()
            .expect("pair");
        let pair = MeldPair {
            parts: [first, second],
            result,
        };
        for member in [first, second, result] {
            assert_eq!(finished.meld_pair(member), Some(pair));
        }
        assert_eq!(pair.partner(first), Some(second));
        assert_eq!(pair.partner(second), Some(first));
        assert_eq!(pair.partner(result), None);
        finished.validate_indexes().expect("derived index agrees");
        let reopened = CatalogAssembler::from_catalog(finished.clone())
            .finish()
            .unwrap();
        assert_eq!(reopened, finished);
    }

    pub(crate) fn malformed_and_nonreciprocal_relations_are_refused() {
        let (original, [first, second, _]) = catalog();
        let component = original.cards[first.index() as usize].components[0];
        let other = original.cards[second.index() as usize].components[0];
        for mutant in 0..6 {
            let mut changed = original.clone();
            match mutant {
                0 => changed.components[component.index() as usize].kind = ComponentKind::Token,
                1 => changed.components[component.index() as usize].card = second,
                2 => changed.cards[first.index() as usize]
                    .components
                    .push(component),
                3 => changed.cards[second.index() as usize].layout = Layout::Normal,
                4 => changed.components[other.index() as usize].kind = ComponentKind::MeldResult,
                5 => changed.cards[first.index() as usize].faces.clear(),
                _ => unreachable!(),
            }
            assert_eq!(
                index(&changed),
                Err(CatalogError::InvalidReference),
                "mutant {mutant}"
            );
        }
    }

    pub(crate) fn partial_catalog_has_no_executable_pair() {
        let (mut catalog, [first, _, result]) = catalog();
        catalog.cards.truncate(result.index() as usize);
        catalog.indexes = std::sync::Arc::new(
            crate::catalog_indexes::CatalogIndexes::from_cards(&catalog.cards).unwrap(),
        );
        assert!(index(&catalog).expect("incomplete relationship").is_empty());
        assert_eq!(catalog.meld_pair(first), None);
    }

    pub(crate) fn stale_derived_pair_is_refused() {
        let (catalog, [first, second, result]) = catalog();
        let mut catalog = CatalogAssembler::from_catalog(catalog).finish().unwrap();
        catalog.meld_pairs.insert(
            first,
            MeldPair {
                parts: [first, result],
                result: second,
            },
        );
        assert_eq!(
            catalog.validate_indexes(),
            Err(CatalogError::InvalidReference)
        );
    }
}

pub(crate) mod attack_program {
    //! Canonical typed graph for the attack count and its ordered life changes.
    use vizier_rules::{
        IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, RegionKind,
        Register, SelectorKind, ValueType,
    };

    #[must_use]
    pub fn meld_attack_life_prefix(controller: Register) -> Vec<Operation> {
        let player = controller;
        let region = Register::new(8, ValueType::Region);
        let creatures = Register::new(9, ValueType::ObjectSet);
        let creature_type = Register::new(10, ValueType::Int);
        let attackers = Register::new(11, ValueType::ObjectSet);
        let selected_attackers = Register::new(12, ValueType::ObjectSet);
        let count = Register::new(13, ValueType::Int);
        let zero = Register::new(14, ValueType::Int);
        let loss = Register::new(15, ValueType::Int);
        let players = Register::new(16, ValueType::PlayerSet);
        let opponent = Register::new(17, ValueType::Player);
        let opposing = Register::new(18, ValueType::Bool);
        let prefix = vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: creature_type,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::Select {
                out: creatures,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![region, creature_type],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: attackers,
                selector: SelectorKind::ObjectsInSetAttacking,
                inputs: vec![creatures],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: selected_attackers,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: vec![attackers, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![selected_attackers],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtract {
                out: loss,
                left: zero,
                right: count,
            },
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: players,
                item: opponent,
                maximum: MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::Query {
                        out: opposing,
                        kind: QueryKind::PlayersAreOpponents,
                        inputs: vec![player, opponent],
                    },
                    Operation::If {
                        condition: opposing,
                        then_operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::LifeChange,
                            inputs: vec![opponent, loss],
                        }],
                        else_operations: Vec::new(),
                    },
                ],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, count],
            },
        ];
        prefix
    }
}
