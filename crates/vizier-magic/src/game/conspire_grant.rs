//! Static conspire supplies instances to the existing casting election owner.
//! Identical grants share an ability ID; the elected count locks their multiplicity.
use super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{ObjectRole, ObjectState, ZoneKind};
use vizier_content_magic::{
    AbilityDefId, AbilityZone, DefinitionCatalog, StaticOperation, TriggerCapture,
};

pub(super) fn is_conspire(catalog: &DefinitionCatalog, id: AbilityDefId) -> bool {
    catalog
        .ability(id)
        .and_then(|a| a.trigger.as_ref())
        .is_some_and(|t| t.captures == [TriggerCapture::ConspirePaid])
}

pub(super) fn grants(engine: &MagicEngine, subject: InFlightSubject) -> Vec<AbilityDefId> {
    let Some(face) = super::replicate::face(engine, subject) else {
        return Vec::new();
    };
    let Some(player) = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.meta.player)
        .or_else(|| engine.priority_holder())
    else {
        return Vec::new();
    };
    let from_exile = match subject {
        InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
            let query = engine.rules_query();
            let exile = query.location(ZoneKind::Exile, None);
            query.object(object).is_some_and(|state| match &state.role {
                ObjectRole::Spell(spell) => spell.cast_from == exile,
                ObjectRole::ZoneCard => state.location == exile,
                ObjectRole::Permanent(_)
                | ObjectRole::StackAbility(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => false,
            })
        }
        InFlightSubject::PlayLand(_)
        | InFlightSubject::ActivatedAbility(_)
        | InFlightSubject::ResolutionAbility(_)
        | InFlightSubject::ResolutionSpell(_)
        | InFlightSubject::ReturnEntry(_)
        | InFlightSubject::SpecialAction(_)
        | InFlightSubject::TurnUntap(_)
        | InFlightSubject::CombatDamage
        | InFlightSubject::CombatDamageAssignment
        | InFlightSubject::CombatDeclaration
        | InFlightSubject::TurnBoundary
        | InFlightSubject::TriggerPlacement(_)
        | InFlightSubject::OpeningHand => false,
    };
    let candidates = engine.static_ability_source_candidates(|ability| {
        ability
            .static_contributions
            .iter()
            .any(|c| c.selector.spell_grant_filter().is_some())
    });
    let catalog = engine.pack.catalog();
    let mut grants = Vec::new();
    for source in candidates.sources {
        let Ok(current) = engine.current_characteristics(source) else {
            continue;
        };
        if current.controller != Some(player) {
            continue;
        }
        for id in current.abilities {
            let Some(ability) = catalog.ability(id) else {
                continue;
            };
            if !ability
                .active_zones
                .zones
                .contains(&AbilityZone::Battlefield)
            {
                continue;
            }
            for contribution in &ability.static_contributions {
                let Some(filter) = contribution.selector.spell_grant_filter() else {
                    continue;
                };
                if contribution.condition.is_some()
                    || !filter.matches_cast(catalog, &face.type_line, face.colors, from_exile)
                {
                    continue;
                }
                let Ok(
                    [
                        StaticOperation::GrantAbility {
                            ordinal,
                            independent: false,
                            only_if_no_rampage: false,
                        },
                    ],
                ) = catalog.static_operations(contribution.program)
                else {
                    continue;
                };
                if let Some(granted) = catalog.ability_on_owner(ability.owner, *ordinal)
                    && is_conspire(catalog, granted)
                {
                    grants.push(granted);
                }
            }
        }
    }
    grants
}

pub(super) fn limit(engine: &MagicEngine, subject: InFlightSubject, id: AbilityDefId) -> u32 {
    if !is_conspire(engine.pack.catalog(), id) {
        return 0;
    }
    let printed =
        super::replicate::face(engine, subject).is_some_and(|face| face.abilities.contains(&id));
    u32::try_from(
        grants(engine, subject)
            .iter()
            .filter(|granted| **granted == id)
            .count(),
    )
    .unwrap_or(u32::MAX)
    .saturating_add(u32::from(printed))
    .min(u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
}

/// Paid instances belong to the spell, even after their granting source leaves.
pub(super) fn stack_abilities(
    catalog: &DefinitionCatalog,
    object: &ObjectState,
    mut printed: Vec<AbilityDefId>,
) -> Vec<AbilityDefId> {
    printed.retain(|id| !is_conspire(catalog, *id));
    if let ObjectRole::Spell(spell) = &object.role {
        for (id, count) in spell.choices.replicate_payments() {
            if is_conspire(catalog, *id) {
                printed.extend(std::iter::repeat_n(
                    *id,
                    usize::try_from(*count).unwrap_or(0),
                ));
            }
        }
    }
    printed
}

#[cfg(test)]
#[path = "conspire_grant_tests.rs"]
pub(crate) mod tests;
