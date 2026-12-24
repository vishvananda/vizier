//! The types and colors of a card outside the battlefield, as a recipient
//! derives them from the public static abilities and the face of the card
//! (rules 113.6 and 613.1). The native derivation and this one share the test
//! of the zone domain, the atoms that read types and colors, and the
//! functions that apply each change.
//!
//! Work: one pass over the contributions of the public sources for one card,
//! and one more pass for each change of types that another change enables.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    AbilityDefId, CharacteristicExpression, DefinitionCatalog, SelectionPredicateDefinition,
    StaticOperation, StaticSelectorDefinition, StaticTypeMatch, StaticZones, SubtypeId,
};
use vizier_core::{CheckedI64, PlayerId};

use super::static_contribution::{apply_selected_supertype, color};
use super::{
    CharacteristicRules, CurrentCharacteristics, effect_card_types, static_selector, type_change,
};

/// One public source of static abilities: a permanent, an emblem or the card
/// itself.
pub(crate) struct PublicSource<'a> {
    pub(crate) abilities: &'a [AbilityDefId],
    pub(crate) controller: PlayerId,
    /// The place of its abilities in timestamp order (rule 613.7).
    pub(crate) time: u64,
    /// The creature type that was chosen for it.
    pub(crate) chosen_creature_type: Option<SubtypeId>,
    /// The source is the card that is described.
    pub(crate) itself: bool,
}

/// Whether the predicate of a selector holds for the card with these values,
/// for a source that this player controls. `None` is a fact that the
/// recipient does not have.
pub(crate) type Holds<'a> =
    dyn Fn(&SelectionPredicateDefinition, &CurrentCharacteristics, PlayerId) -> Option<bool> + 'a;

struct Change<'a> {
    time: u64,
    selector: &'a StaticSelectorDefinition,
    operation: &'a StaticOperation,
    controller: PlayerId,
    chosen_creature_type: Option<SubtypeId>,
}

/// The layers that this derivation applies, in order (rule 613.1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Type,
    Color,
    Ability,
    Numbers,
}

/// The layer of a change to a card, `Some(None)` for a change that leaves its
/// values, and `None` for one that only the whole state can apply.
#[expect(
    clippy::option_option,
    reason = "no public answer, no layer, or one layer"
)]
fn layer(operation: &StaticOperation) -> Option<Option<Layer>> {
    if matches!(
        operation,
        StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::ChangeToSourceChosenSubtype { land: false, .. }
            | StaticOperation::GrantSelectedSupertype(_)
            | StaticOperation::RemoveSelectedSupertype(_)
    ) {
        Some(Some(Layer::Type))
    } else if matches!(
        operation,
        StaticOperation::SetColorSet(_) | StaticOperation::AddColorSet(_)
    ) {
        Some(Some(Layer::Color))
    } else if matches!(
        operation,
        StaticOperation::GrantSelectedKeyword(_) | StaticOperation::RemoveSelectedKeyword(_)
    ) {
        Some(Some(Layer::Ability))
    } else if matches!(operation, StaticOperation::GrantAbility { .. }) {
        // An ability that a card gains changes no value that a face shows.
        Some(None)
    } else if matches!(operation, StaticOperation::DefinePowerToughness { .. }) {
        Some(Some(Layer::Numbers))
    } else {
        None
    }
}

/// Applies to `current`, the printed values of a card in `zone`, each change
/// that the public sources make to it. `None` is a change that the public
/// facts do not settle.
pub(crate) fn apply(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    zone: StaticZones,
    current: &mut CurrentCharacteristics,
    sources: &[PublicSource<'_>],
    holds: &Holds<'_>,
) -> Option<()> {
    let mut changes = Vec::new();
    for source in sources {
        for ability in source
            .abilities
            .iter()
            .filter_map(|id| catalog.ability(*id))
        {
            for contribution in &ability.static_contributions {
                let selector = &contribution.selector;
                let Some(domain) = selector.object_relation.zone_domain() else {
                    continue;
                };
                if !domain.admits(zone, true, source.itself) {
                    continue;
                }
                if ability.programs.condition.is_some()
                    || contribution.condition.is_some()
                    || contribution.value.is_some()
                {
                    return None;
                }
                for operation in catalog.static_operations(contribution.program).ok()? {
                    let Some(layer) = layer(operation)? else {
                        continue;
                    };
                    changes.push((
                        layer,
                        Change {
                            time: source.time,
                            selector,
                            operation,
                            controller: source.controller,
                            chosen_creature_type: source.chosen_creature_type,
                        },
                    ));
                }
            }
        }
    }
    changes.sort_by_key(|(_, change)| change.time);
    for wanted in [Layer::Type, Layer::Color, Layer::Ability, Layer::Numbers] {
        let mut waiting = changes
            .iter()
            .filter_map(|(layer, change)| (*layer == wanted).then_some(change))
            .collect::<Vec<_>>();
        // A change that another one of its layer enables waits for it (rule
        // 613.8).
        loop {
            let mut applied = false;
            let mut rest = Vec::new();
            for change in waiting {
                if describes(change, current, holds)? {
                    perform(catalog, rules, change, current)?;
                    applied = true;
                } else {
                    rest.push(change);
                }
            }
            waiting = rest;
            if !applied || waiting.is_empty() {
                break;
            }
        }
    }
    Some(())
}

fn describes(
    change: &Change<'_>,
    current: &CurrentCharacteristics,
    holds: &Holds<'_>,
) -> Option<bool> {
    let selector = change.selector;
    // A card has no controller (rule 109.4) and no state of a permanent.
    if selector.controller != vizier_content_magic::StaticControllerScope::Any
        || selector.tapped.is_some()
        || selector.attacking
        || selector.blocking
    {
        return Some(false);
    }
    if selector.object_filter.is_some()
        || selector.source_tapped.is_some()
        || selector.type_match != StaticTypeMatch::Any && selector.permanent_types.is_empty()
    {
        return None;
    }
    let types = selector.permanent_types.is_empty()
        || selector.matches_permanent_types(&current.type_line.card_types);
    if !types || !static_selector::settled_atoms_match(selector, &current.type_line, current.colors)
    {
        return Some(false);
    }
    match selector.predicate.as_deref() {
        None => Some(true),
        Some(predicate) => holds(predicate, current, change.controller),
    }
}

fn perform(
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    change: &Change<'_>,
    current: &mut CurrentCharacteristics,
) -> Option<()> {
    #[expect(
        clippy::wildcard_enum_match_arm,
        reason = "the public facts settle no other change"
    )]
    match change.operation {
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype,
            type_change,
        } => {
            effect_card_types::apply_selected_card_types(
                catalog,
                rules,
                current,
                *card_types,
                *subtype,
                *type_change,
            )
            .ok()?;
        }
        StaticOperation::ChangeToSourceChosenSubtype {
            land: false,
            type_change: mode,
        } => {
            if let Some(subtype) = change.chosen_creature_type {
                type_change::apply_card_type_change(catalog, current, 0, *mode, Some(subtype))
                    .ok()?;
            }
        }
        StaticOperation::GrantSelectedSupertype(supertype) => {
            apply_selected_supertype(catalog, current, *supertype, true).ok()?;
        }
        StaticOperation::RemoveSelectedSupertype(supertype) => {
            apply_selected_supertype(catalog, current, *supertype, false).ok()?;
        }
        StaticOperation::SetColorSet(mask) => {
            color::apply(current, *mask, false).ok()?;
        }
        StaticOperation::AddColorSet(mask) => {
            color::apply(current, *mask, true).ok()?;
        }
        StaticOperation::GrantSelectedKeyword(keyword) => {
            let id = catalog.registries.keywords.id_for(keyword.oracle_name())?;
            if let Err(index) = current.keywords.binary_search(&id) {
                current.keywords.insert(index, id);
            }
        }
        StaticOperation::RemoveSelectedKeyword(keyword) => {
            let id = catalog.registries.keywords.id_for(keyword.oracle_name())?;
            current.keywords.retain(|held| *held != id);
        }
        StaticOperation::DefinePowerToughness { power, toughness } => {
            for (defined, value) in [
                (power, &mut current.power),
                (toughness, &mut current.toughness),
            ] {
                match defined {
                    None => {}
                    Some(CharacteristicExpression::Constant(number)) => {
                        *value = Some(CheckedI64::new(*number));
                    }
                    Some(_) => return None,
                }
            }
        }
        _ => return None,
    }
    Some(())
}
