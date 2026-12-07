#[cfg(test)]
#[path = "protection_quality_tests.rs"]
pub(super) mod tests;

use vizier_content_magic::ColorSet;
use vizier_core::ObjectId;

use super::{EngineFault, query::RulesQuery};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DamageEvent, DamageRecipient, MagicState, ObjectReference, ObjectRole,
    Representation, derive_characteristics_shared,
};

pub(super) fn protected_from_source(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    protection_matches_source(state, pack, rules, target, source, None)
}

#[derive(Clone, Copy, Default)]
pub(super) struct ProtectionSourceTypes {
    pub artifact: bool,
    pub instant: bool,
}

pub(super) fn protected_from_qualities(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    colors: ColorSet,
    source_types: ProtectionSourceTypes,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    let grants = crate::state::protection_grants(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(protection_matches_typed(
        &grants,
        colors,
        source_types,
        None,
    ))
}

pub(super) fn protection_prevents_attachment(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    aura: ObjectId,
) -> Result<bool, EngineFault> {
    protection_matches_source(
        state,
        pack,
        rules,
        target,
        &ObjectReference::Live(aura),
        Some(aura),
    )
}

/// Whether `target` is protected from `source` as a source of damage.
fn protected_from_damage_source(
    query: RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    let grants = crate::state::protection_grants(
        state,
        query.pack.catalog(),
        query.characteristic_rules,
        target,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if grants.is_empty() {
        return Ok(false);
    }
    Ok(protection_matches_typed(
        &grants,
        query.damage_source_colors(source)?,
        reference_protection_types(state, query.pack, query.characteristic_rules, source)?,
        None,
    ))
}

fn protection_matches_source(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
    attachment_source: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    let source_colors = reference_colors(state, pack, rules, source)?;
    let grants = crate::state::protection_grants(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(protection_matches_typed(
        &grants,
        source_colors,
        reference_protection_types(state, pack, rules, source)?,
        attachment_source,
    ))
}

/// Whether any of `grants` protects from a source of `source_colors`, an
/// attachment from `attachment_source` exempted where the grant says so.
pub(super) fn protection_matches(
    grants: &[crate::state::ProtectionGrant],
    source_colors: ColorSet,
    source_is_artifact: bool,
    attachment_source: Option<ObjectId>,
) -> bool {
    // The combat-blocking source is a permanent, not an instant. This
    // wrapper also preserves the existing artifact and color unit checks.
    protection_matches_typed(
        grants,
        source_colors,
        ProtectionSourceTypes {
            artifact: source_is_artifact,
            instant: false,
        },
        attachment_source,
    )
}

fn protection_matches_typed(
    grants: &[crate::state::ProtectionGrant],
    source_colors: ColorSet,
    source_types: ProtectionSourceTypes,
    attachment_source: Option<ObjectId>,
) -> bool {
    grants.iter().any(|grant| {
        (match grant.quality {
            crate::state::ProtectionQuality::Color(color) => source_colors.contains(color),
            crate::state::ProtectionQuality::Multicolored => source_colors.bits().count_ones() >= 2,
            crate::state::ProtectionQuality::Artifacts => source_types.artifact,
            crate::state::ProtectionQuality::Instants => source_types.instant,
        }) && !(grant.source_attachment_exempt && grant.source == attachment_source)
    })
}

/// Use actual source characteristics, even when the source is an ability's
/// source object or no longer exists and must be read from last-known state.
pub(super) fn reference_protection_types(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<ProtectionSourceTypes, EngineFault> {
    let from_current = |current: &crate::state::CurrentCharacteristics| {
        let includes = |name| {
            pack.catalog()
                .registries
                .card_types
                .id_for(name)
                .is_some_and(|id| current.type_line.card_types.contains(&id))
        };
        ProtectionSourceTypes {
            artifact: includes("Artifact"),
            instant: includes("Instant"),
        }
    };
    match source {
        ObjectReference::LastKnown(id) => state
            .last_known
            .get(*id)
            .map(|known| from_current(&known.characteristics))
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(id) => {
            let object = state
                .objects()
                .get(*id)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object.representation {
                return reference_protection_types(state, pack, rules, source);
            }
            derive_characteristics_shared(state, pack.catalog(), rules, *id)
                .map(|current| from_current(&current))
                .map_err(|_| EngineFault::Characteristics)
        }
    }
}

/// Artifact is a card type, independent of colors, including on an ability's
/// source and on last-known characteristics after that source leaves play.
pub(super) fn reference_is_artifact(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    super::targeting_restriction::reference_has_permanent_types(
        state,
        pack,
        rules,
        source,
        &[vizier_content_magic::PermanentType::Artifact],
    )
}

pub(super) fn prevent_damage(
    query: RulesQuery<'_>,
    state: &MagicState,
    mut damage: DamageEvent,
) -> Result<Option<DamageEvent>, EngineFault> {
    for assignment in &mut damage.assignments {
        let restricted = !assignment.combat
            && super::damage_interception_policy::forbids_creature_interception(
                &query,
                &assignment.source,
            );
        let mut recipients = Vec::with_capacity(assignment.recipients.len());
        for recipient in assignment.recipients.iter().copied() {
            let prevented = match recipient {
                DamageRecipient::Object { object, .. } => {
                    (!restricted
                        || !super::damage_interception_policy::is_creature(&query, object)?)
                        && protected_from_damage_source(query, state, object, &assignment.source)?
                }
                DamageRecipient::Player { game, player, .. } => {
                    game == query.address().game
                        && super::rule_query_effect::player_has_rule(
                            query,
                            player,
                            super::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
                        )
                }
            };
            if prevented {
                let (amount, by) = match recipient {
                    DamageRecipient::Object { object, amount } => {
                        (amount, Some(ObjectReference::Live(object)))
                    }
                    DamageRecipient::Player { amount, .. } => (amount, None),
                };
                if amount > crate::state::GameInt::ZERO {
                    damage
                        .prevention
                        .push(crate::state::DamagePrevention::Receipt(Box::new(
                            crate::state::PreventedDamageReceipt {
                                source: assignment.source.clone(),
                                recipient,
                                by,
                            },
                        )));
                }
            } else {
                recipients.push(recipient);
            }
        }
        assignment.recipients = recipients;
    }
    damage
        .assignments
        .retain(|assignment| !assignment.recipients.is_empty());
    Ok((!damage.assignments.is_empty() || !damage.prevention.is_empty()).then_some(damage))
}

pub(super) fn reference_colors(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<ColorSet, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| known.characteristics.colors)
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_colors(state, pack, rules, source);
            }
            derive_characteristics_shared(state, pack.catalog(), rules, *object)
                .map(|current| current.colors)
                .map_err(|_| EngineFault::Characteristics)
        }
    }
}
