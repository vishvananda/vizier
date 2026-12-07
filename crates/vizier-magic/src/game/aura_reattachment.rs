//! Reattaching a targeted Aura selects a legal host without targeting it.
use super::{MagicEngine, query::RulesQuery};
use crate::state::{ObjectReference, ObjectRole, StackChoices, TargetRef, ZoneKind};
use vizier_content_magic::{AbilityDefinition, aura_reattachment::host_policy};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn candidates(
    query: RulesQuery<'_>,
    ability: &AbilityDefinition,
    controller: PlayerId,
    source: &ObjectReference,
    choices: &StackChoices,
) -> Option<Vec<ObjectId>> {
    let policy = host_policy(query.pack.catalog(), ability)?;
    let mut targets = choices.targets();
    let aura = match (targets.next(), targets.next()) {
        (Some(TargetRef::Object(aura)), None) => *aura,
        _ => return Some(Vec::new()),
    };
    if !super::query::target_matches_with_context(
        query,
        &ability.targets[0].predicate,
        controller,
        source,
        Some(&choices.variables),
        &TargetRef::Object(aura),
        crate::game::query::TargetingContext::default(),
    ) {
        return Some(Vec::new());
    }
    let old_host = query.attached_object(aura)?;
    let previous = query.current_characteristics_shared(old_host).ok()?;
    let eligible = policy
        .types
        .iter()
        .copied()
        .filter(|kind| !policy.shares_original_type || previous.type_line.card_types.contains(kind))
        .collect::<Vec<_>>();
    let mut offered = query
        .objects_in(query.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|candidate| {
            super::query::permanent_types_other_than_attached(
                query,
                &eligible,
                Some(old_host),
                *candidate,
            ) && query.can_attach_aura(aura, *candidate)
        })
        .collect::<Vec<_>>();
    offered.sort_unstable();
    Some(offered)
}

pub(in crate::game) fn current_choice(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<(PlayerId, Vec<ObjectId>)> {
    let query = engine.rules_query();
    match &query.object(object)?.role {
        ObjectRole::Spell(spell) => Some((
            spell.controller,
            candidates(
                query,
                query.spell_ability(object)?,
                spell.controller,
                &ObjectReference::Live(object),
                &spell.choices,
            )?,
        )),
        ObjectRole::StackAbility(ability) => Some((
            ability.controller,
            candidates(
                query,
                query.pack.catalog().ability(ability.definition)?,
                ability.controller,
                &ability.source,
                &ability.choices,
            )?,
        )),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    }
}
