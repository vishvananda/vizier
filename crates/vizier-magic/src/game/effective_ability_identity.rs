use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use crate::state::{CardSubstrate, Representation};
use vizier_content_magic::{AbilityDefId, AbilityDefinition, DefinitionCatalog};

#[cfg(test)]
#[path = "effective_ability_identity_tests.rs"]
mod tests;

#[derive(Default)]
pub(super) enum EffectiveAbilities<'catalog, 'ids> {
    #[default]
    Empty,
    Printed {
        catalog: &'catalog DefinitionCatalog,
        remaining: std::slice::Iter<'ids, AbilityDefId>,
        intrinsic: &'ids [AbilityDefId],
    },
    Assigned(std::vec::IntoIter<(u32, &'catalog AbilityDefinition)>),
}

impl<'catalog> EffectiveAbilities<'catalog, '_> {
    /// Keep Vec's in-place collection available when ordinal assignment already
    /// owns a buffer. Borrowed printed definitions allocate only the output.
    pub(super) fn filter_map_collect<T>(
        self,
        select: impl FnMut((u32, &'catalog AbilityDefinition)) -> Option<T>,
    ) -> Vec<T> {
        match self {
            Self::Empty => Vec::new(),
            printed @ Self::Printed { .. } => printed.filter_map(select).collect(),
            Self::Assigned(abilities) => abilities.filter_map(select).collect(),
        }
    }
}

impl<'catalog> Iterator for EffectiveAbilities<'catalog, '_> {
    type Item = (u32, &'catalog AbilityDefinition);

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::Printed {
                catalog,
                remaining,
                intrinsic,
            } => remaining
                .find_map(|id| catalog.ability(*id))
                .map(|ability| {
                    let ordinal = super::self_granted_ability_identity::printed_ordinal(
                        catalog, intrinsic, ability,
                    )
                    .unwrap_or(ability.ordinal);
                    (ordinal, ability)
                }),
            Self::Assigned(abilities) => abilities.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Empty => (0, Some(0)),
            // Missing definitions retain the existing filter_map behavior.
            Self::Printed { remaining, .. } => (0, Some(remaining.len())),
            Self::Assigned(abilities) => abilities.size_hint(),
        }
    }
}

pub(super) fn intrinsic_ability_ids<'a>(
    catalog: &'a DefinitionCatalog,
    representation: &'a Representation,
) -> Option<Cow<'a, [AbilityDefId]>> {
    let card = representation.card_like()?;
    if card.face.face_down.is_some() {
        return Some(Cow::Borrowed(&[]));
    }
    if let Some(copy) = &card.copy {
        return Some(Cow::Borrowed(&copy.copiable.abilities));
    }
    if let Some(definition) = card.card_definition().and_then(|id| catalog.card(id))
        && definition.layout == vizier_content_magic::Layout::Split
        && definition.faces.len() == 2
        && definition.faces.iter().all(|face| {
            catalog.face(*face).is_some_and(|face| {
                face.abilities
                    .iter()
                    .any(|id| vizier_content_magic::room_unlock_selection(catalog, *id).is_some())
            })
        })
    {
        return Some(Cow::Owned(
            definition
                .faces
                .iter()
                .filter_map(|id| catalog.face(*id))
                .flat_map(|face| face.abilities.iter().copied())
                .collect(),
        ));
    }
    let card = card.top_component();
    match &card.substrate {
        CardSubstrate::Opaque { .. } => None,
        CardSubstrate::Token { definition, .. } => catalog
            .token(*definition)
            .map(|token| Cow::Borrowed(token.abilities.as_slice())),
        CardSubstrate::Components { definition, .. }
        | CardSubstrate::Virtual { definition, .. } => catalog
            .face(card.face.face)
            .filter(|face| face.card == *definition)
            .map(|face| Cow::Borrowed(face.abilities.as_slice())),
    }
}

pub(super) fn with_effective_ordinals<'a, 'ids>(
    catalog: &'a DefinitionCatalog,
    ability_ids: &'ids [AbilityDefId],
    intrinsic_ability_ids: &'ids [AbilityDefId],
) -> Option<EffectiveAbilities<'a, 'ids>> {
    // Printed abilities normally already have unique ordinals. Preserve the
    // general multiset assignment for grants, duplicates and collisions.
    if ability_ids.len() <= 8
        && ability_ids == intrinsic_ability_ids
        && distinct_printed_ordinals(catalog, ability_ids)
    {
        return Some(EffectiveAbilities::Printed {
            catalog,
            remaining: ability_ids.iter(),
            intrinsic: intrinsic_ability_ids,
        });
    }
    let definitions = ability_ids
        .iter()
        .filter_map(|id| catalog.ability(*id).map(|ability| (*id, ability)))
        .collect::<Vec<_>>();
    let mut intrinsic_remaining = BTreeMap::<AbilityDefId, usize>::new();
    for id in intrinsic_ability_ids {
        *intrinsic_remaining.entry(*id).or_default() += 1;
    }
    let identities = definitions
        .iter()
        .map(|(id, ability)| {
            let intrinsic = intrinsic_remaining.get_mut(id).is_some_and(|remaining| {
                if *remaining == 0 {
                    return false;
                }
                *remaining -= 1;
                true
            });
            (intrinsic, ability.ordinal)
        })
        .collect::<Vec<_>>();
    let ordinals = assign_effective_ordinals(&identities)?;
    Some(EffectiveAbilities::Assigned(
        definitions
            .into_iter()
            .zip(ordinals)
            .map(|((_, ability), ordinal)| {
                let ordinal = super::self_granted_ability_identity::printed_ordinal(
                    catalog,
                    intrinsic_ability_ids,
                    ability,
                )
                .unwrap_or(ordinal);
                (ordinal, ability)
            })
            .collect::<Vec<_>>()
            .into_iter(),
    ))
}

fn distinct_printed_ordinals(catalog: &DefinitionCatalog, ids: &[AbilityDefId]) -> bool {
    debug_assert!(ids.len() <= 8);
    let mut ordinals = [0; 8];
    for (index, ability) in ids.iter().filter_map(|id| catalog.ability(*id)).enumerate() {
        if ordinals[..index].contains(&ability.ordinal) {
            return false;
        }
        ordinals[index] = ability.ordinal;
    }
    true
}

fn assign_effective_ordinals(identities: &[(bool, u32)]) -> Option<Vec<u32>> {
    let mut claimed = identities
        .iter()
        .filter_map(|(intrinsic, ordinal)| intrinsic.then_some(*ordinal))
        .collect::<BTreeSet<_>>();
    let mut next_granted = 0;
    let mut assigned_intrinsic = BTreeSet::new();
    let mut effective = Vec::with_capacity(identities.len());
    for (intrinsic, ordinal) in identities {
        let ordinal = if *intrinsic && assigned_intrinsic.insert(*ordinal) {
            *ordinal
        } else {
            next_unclaimed_ordinal(&mut claimed, &mut next_granted)?
        };
        effective.push(ordinal);
    }
    Some(effective)
}

fn next_unclaimed_ordinal(claimed: &mut BTreeSet<u32>, next: &mut u32) -> Option<u32> {
    while claimed.contains(next) {
        *next = next.checked_add(1)?;
    }
    let ordinal = *next;
    claimed.insert(ordinal);
    *next = next.checked_add(1).unwrap_or(*next);
    Some(ordinal)
}

#[cfg(test)]
pub(super) fn assert_granted_abilities_get_distinct_ordinals() {
    assert_eq!(
        assign_effective_ordinals(&[(true, 0), (true, 0), (true, 2)]),
        Some(vec![0, 1, 2])
    );
    assert_eq!(
        assign_effective_ordinals(&[(false, 0), (true, 0), (false, 0)]),
        Some(vec![1, 0, 2]),
    );
}
