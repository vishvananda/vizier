//! Verified command-zone templates and their typed creating-ability edges.

use std::collections::BTreeSet;
use vizier_core::CanonicalHasher;
use vizier_rules::{ActionKind, ObjectStateFact, Operation};

use crate::{
    AbilityDefinition, AbilityKind, AbilityOwner, AbilityZone, ActivationSourceDisposition,
    CardDefId, CardIdentity, DefinitionCatalog, FaceDefinition, Layout, LocalCardId,
    StaticControllerScope, StaticObjectFilter, StaticObjectRelation, StaticOperation,
    StaticPlayerReference, StaticRestriction, card_identity,
};

const TEMPLATE_NAMESPACE: &str = "80000000-0000-4000-8000-000000000002";

/// The logical identity of the Ring, the one emblem that no card prints
/// (rule 701.54c).
#[must_use]
pub fn ring_emblem_identity() -> LocalCardId {
    LocalCardId {
        namespace: TEMPLATE_NAMESPACE.to_owned(),
        card: "70154000-0000-8000-8000-000000000054".to_owned(),
        revision: 1,
    }
}

/// Whether the definition is the Ring emblem's template.
#[must_use]
pub fn is_ring_emblem(catalog: &DefinitionCatalog, definition: CardDefId) -> bool {
    catalog.card(definition).is_some_and(|card| {
        card.layout == Layout::Emblem
            && card.local_id.as_ref().is_some_and(|local| {
                local.namespace == TEMPLATE_NAMESPACE
                    && local.card == "70154000-0000-8000-8000-000000000054"
            })
    })
}

/// Derive the logical identity of an embedded command-zone template.
#[must_use]
pub fn embedded_emblem_identity(creator: CardIdentity<'_>, face: u32, ordinal: u32) -> LocalCardId {
    let mut key = CanonicalHasher::new(b"vizier-embedded-emblem-v1");
    match creator {
        CardIdentity::Oracle(id) => {
            key.tag(1);
            key.bytes(id.as_bytes());
        }
        CardIdentity::Local(id) => {
            key.tag(2);
            key.bytes(id.namespace.as_bytes());
            key.bytes(id.card.as_bytes());
            key.u32(id.revision);
        }
    }
    key.u32(face);
    key.u32(ordinal);
    let digest = key.finish();
    let mut prefix = [0; 16];
    prefix.copy_from_slice(&digest.0[..16]);
    let mut uuid = u128::from_be_bytes(prefix);
    uuid = (uuid & !(0xf << 76 | 0x3 << 62)) | (8 << 76) | (2 << 62);
    LocalCardId {
        namespace: TEMPLATE_NAMESPACE.to_owned(),
        card: format!(
            "{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
            uuid >> 96,
            (uuid >> 80) & 0xffff,
            (uuid >> 64) & 0xffff,
            (uuid >> 48) & 0xffff,
            uuid & 0xffff_ffff_ffff,
        ),
        revision: 1,
    }
}

/// Locate an emblem template's single nonphysical ability face.
#[must_use]
pub fn emblem_ability_face(
    catalog: &DefinitionCatalog,
    definition: CardDefId,
) -> Option<&FaceDefinition> {
    let card = catalog.card(definition)?;
    let face = catalog.face(card.default_face)?;
    (card.layout == Layout::Emblem
        && card.faces.as_slice() == [face.id]
        && face.card == definition
        && !face.abilities.is_empty())
    .then_some(face)
}

pub(crate) fn valid_template(catalog: &DefinitionCatalog, definition: CardDefId) -> bool {
    emblem_ability_face(catalog, definition).is_some_and(|face| {
        let granted = granted_ordinals(catalog, face);
        face.abilities.iter().all(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                // A granted ability is one of the permanent that has it,
                // not of the emblem (rule 113.3).
                if granted.contains(&ability.ordinal) {
                    return ability.owner == AbilityOwner::Face(face.id)
                        && ability.emblem_definition.is_none();
                }
                ability.owner == AbilityOwner::Face(face.id)
                    && ability.active_zones.zones.len() == 1
                    && ability.active_zones.zones.contains(&AbilityZone::Command)
                    && ability.emblem_definition.is_none()
                    && match ability.kind {
                        AbilityKind::Triggered => ability.trigger.is_some(),
                        AbilityKind::Static => {
                            valid_static(catalog, ability)
                                || valid_hand_size(catalog, ability)
                                || valid_untap_limit(catalog, ability)
                                || valid_permission(catalog, ability)
                                || valid_cost_modifier(catalog, ability)
                                || valid_player_rule(catalog, ability)
                                || valid_cost_offer(catalog, ability)
                        }
                        AbilityKind::Activated => valid_activation(ability),
                        AbilityKind::Spell => false,
                    }
            })
        })
    })
}

/// An activated ability that an emblem can have: the emblem is no permanent,
/// so the cost taps, moves and counts nothing of it (rule 114.4).
fn valid_activation(ability: &AbilityDefinition) -> bool {
    ability.trigger.is_none()
        && ability.activation.as_ref().is_some_and(|activation| {
            !activation.is_mana_ability
                && !activation.taps_source
                && !activation.untaps_source
                && activation.source_disposition == ActivationSourceDisposition::None
                && activation.source_counter_cost.is_none()
                && activation.variable_mana_cost_counter.is_none()
                && activation.loyalty_cost.is_none()
        })
}

/// The ordinals of the companions that the face's static abilities grant.
/// Work is linear in their programs.
fn granted_ordinals(catalog: &DefinitionCatalog, face: &FaceDefinition) -> BTreeSet<u32> {
    face.abilities
        .iter()
        .filter_map(|id| catalog.ability(*id))
        .flat_map(|ability| &ability.static_contributions)
        .filter_map(|contribution| catalog.static_operations(contribution.program).ok())
        .flatten()
        .filter_map(|operation| {
            if let StaticOperation::GrantAbility {
                ordinal,
                independent: false,
                only_if_no_rampage: false,
            } = operation
            {
                Some(*ordinal)
            } else {
                None
            }
        })
        .collect()
}

/// A maximum hand size of the players an emblem's controller names
/// (rule 402.2), which the cleanup step reads from the command zone.
fn valid_hand_size(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|id| {
            catalog.program(*id).is_some_and(|program| {
                matches!(
                    crate::decode_static_restriction(program),
                    Ok(StaticRestriction::MaximumHandSize {
                        player: StaticPlayerReference::SourceController
                            | StaticPlayerReference::Opponents
                            | StaticPlayerReference::EachPlayer,
                        ..
                    })
                )
            })
        })
}

/// An untap limit, which the untap step reads from the command zone
/// (rule 502.3).
fn valid_untap_limit(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|id| {
            catalog.program(*id).is_some_and(|program| {
                matches!(
                    crate::decode_static_restriction(program),
                    Ok(StaticRestriction::UntapMaximum {
                        source_tap_condition: crate::SourceTapCondition::Any,
                        ..
                    })
                )
            })
        })
}

/// Whether a static cost-modifier program reads only facts that an emblem
/// has (no source card characteristics, chosen values, or exiled cards).
#[must_use]
pub fn emblem_cost_modifier_supported(program: &vizier_rules::Program) -> bool {
    use crate::StaticCostModifier as M;
    use vizier_rules::ObjectPredicate as P;
    let Ok(modifier) = crate::decode_static_cost_modifier(program) else {
        return false;
    };
    match modifier {
        M::Spell { .. }
        | M::InstantSorcerySpellReduction { .. }
        | M::SpellReduction { .. }
        | M::FilteredSpellIncrease { .. }
        | M::FilteredSpellReduction { .. }
        | M::SpellSubtypeReduction { .. } => true,
        M::FilteredSpellAdjustment {
            predicate,
            count: None,
            ..
        } => predicate.is_none_or(|predicate| {
            let mut source_free = true;
            predicate.visit(&mut |node| {
                source_free &= !matches!(
                    node,
                    P::ChosenBySource { .. }
                        | P::SameObject(_)
                        | P::Shares { .. }
                        | P::SharesWithExiled { .. }
                );
            });
            source_free
        }),
        M::FilteredSpellAdjustment { count: Some(_), .. }
        | M::MorphCostIncrease { .. }
        | M::SpellChosenCardTypeReduction { .. }
        | M::SpellChosenColorReduction { .. }
        | M::SpellGraveyardNameReduction { .. }
        | M::ActivationAdjustment { .. }
        | M::SelfSpellReductionIfControlsSubtype { .. }
        | M::SelfSpellReductionIfOpponentCounters { .. }
        | M::SelfSpellReductionByCount { .. }
        | M::SelfSpellReductionIfBargained { .. }
        | M::SelfSpellReductionIfControllerAttacked { .. }
        | M::SelfSpellReductionIfTargetsTappedCreature { .. }
        | M::SpellTargetReduction { .. }
        | M::SelfSpellReductionIfCondition { .. }
        | M::SelfSpellReductionIfTargetMatches { .. }
        | M::SelfSpellIncreaseIfTargetMatches { .. }
        | M::SpellColored { .. }
        | M::ActivatedAbility { .. }
        | M::ControllerNonmanaActivationReduction { .. }
        | M::SpellSacrificeSwampPerBlackManaSymbol
        | M::CommanderSpellReductionPerCast
        | M::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => false,
    }
}

/// A static spell-cost modifier that the cost reader takes from the command
/// zone: programs without a condition or source-card reads.
fn valid_cost_modifier(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|program| {
            catalog
                .program(*program)
                .is_some_and(emblem_cost_modifier_supported)
        })
}

/// An offered cost of the spells of the emblem's controller (rule 118.9),
/// which the cast reader takes from the command zone.
fn valid_cost_offer(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|program| {
            catalog
                .program(*program)
                .and_then(crate::decode_spell_cost_offer)
                .is_some()
        })
}

/// A permission to play cards that the permission reader takes from the
/// command zone: programs of permissions without a condition.
fn valid_permission(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|program| {
            catalog
                .program(*program)
                .and_then(crate::decode_static_play_permissions)
                .is_some()
        })
}

/// A guard on a rule read from the command zone. It can inspect the game
/// for the emblem's controller, but cannot take a source object, a target or
/// a capture. Only admit restrictions whose consumers ask the live rules.
#[must_use]
pub fn guarded_emblem_rule_supported(
    guard: &vizier_rules::Program,
    rule: &vizier_rules::Program,
) -> bool {
    guard.parameters.len() == 1
        && crate::guards_static_ability(guard)
        && matches!(
            crate::decode_static_restriction(rule),
            Ok(StaticRestriction::DamageInterception { .. }
                | StaticRestriction::Prohibition { .. })
        )
        && crate::is_fixed_player_restriction(rule)
}

/// A rule about players that the reader of live restrictions takes from the
/// command zone, with the emblem's owner as "you".
fn valid_player_rule(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    if let Some(id) = ability.programs.condition {
        return restriction_programs_only(ability)
            && ability.programs.event_body.is_none()
            && catalog.program(id).is_some_and(|guard| {
                ability.programs.continuous.iter().all(|id| {
                    catalog
                        .program(*id)
                        .is_some_and(|rule| guarded_emblem_rule_supported(guard, rule))
                })
            });
    }
    restricts_only(ability)
        && ability.programs.continuous.iter().all(|program| {
            catalog.program(*program).is_some_and(|program| {
                crate::is_fixed_player_restriction(program)
                    || matches!(
                        crate::decode_static_restriction(program),
                        Ok(crate::StaticRestriction::DamageRule(_))
                    )
            })
        })
}

/// A static ability of continuous programs alone, with no condition.
fn restricts_only(ability: &AbilityDefinition) -> bool {
    ability.programs.condition.is_none() && restriction_programs_only(ability)
}

fn restriction_programs_only(ability: &AbilityDefinition) -> bool {
    ability.trigger.is_none()
        && ability.activation.is_none()
        && ability.programs.replacement.is_none()
        && ability.static_contributions.is_empty()
        && !ability.programs.continuous.is_empty()
}

/// The static abilities of an emblem that the characteristic pass reads from
/// the command zone: an unconditional change of the power, toughness and
/// keywords of the objects that its selector names without its source. A
/// scaled change counts for the emblem's controller.
fn valid_static(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability.trigger.is_none()
        && ability.activation.is_none()
        && ability.programs.replacement.is_none()
        && ability.programs.event_body.is_none()
        && !ability.static_contributions.is_empty()
        && ability.programs.continuous.iter().all(|program| {
            ability
                .static_contributions
                .iter()
                .any(|contribution| contribution.program == *program)
        })
        && ability.static_contributions.iter().all(|contribution| {
            let selector = &contribution.selector;
            contribution.condition.is_none()
                && selector.source_tapped.is_none()
                && matches!(
                    selector.object_filter,
                    None | Some(StaticObjectFilter::State(ObjectStateFact::RingBearer))
                )
                && (matches!(
                    selector.object_relation,
                    StaticObjectRelation::Any
                        | StaticObjectRelation::Token
                        | StaticObjectRelation::Nontoken
                ) || selector.object_relation.zone_domain().is_some()
                    && !selector.object_relation.describes_source_alone()
                    || selector.spell_grant_filter().is_some())
                && matches!(
                    selector.controller,
                    StaticControllerScope::Any
                        | StaticControllerScope::SourceController
                        | StaticControllerScope::OpponentOfSourceController
                )
                && catalog
                    .static_operations(contribution.program)
                    .is_ok_and(|operations| {
                        operations.iter().all(|operation| {
                            matches!(
                                operation,
                                StaticOperation::ModifyPowerToughness { .. }
                                    | StaticOperation::ModifyPowerToughnessByValue { .. }
                                    | StaticOperation::GrantSelectedKeyword(_)
                                    | StaticOperation::GrantSelectedSupertype(_)
                                    | StaticOperation::CantBeBlockedByGreaterPower
                                    | StaticOperation::GrantAbility {
                                        independent: false,
                                        only_if_no_rampage: false,
                                        ..
                                    }
                            )
                        })
                    })
        })
}

fn is_derived_binding(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    definition: CardDefId,
) -> bool {
    let AbilityOwner::Face(owner_id) = ability.owner else {
        return false;
    };
    let Some(owner) = catalog
        .face(owner_id)
        .and_then(|face| catalog.card(face.card))
    else {
        return false;
    };
    let Some(creator) = card_identity(&owner.oracle_id, owner.local_id.as_ref()) else {
        return false;
    };
    let Some(face) = owner.faces.iter().position(|id| *id == owner_id) else {
        return false;
    };
    let Some(template) = catalog
        .card(definition)
        .and_then(|card| card.local_id.as_ref())
    else {
        return false;
    };
    u32::try_from(face)
        .is_ok_and(|face| *template == embedded_emblem_identity(creator, face, ability.ordinal))
}

pub(crate) fn valid_binding(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let creates_emblem = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| {
            // A step of a sequence or of a loop over players creates too.
            crate::any_operation(&program.operations, &|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::EmblemCreation,
                        ..
                    }
                )
            })
        });
    match ability.emblem_definition {
        Some(id) => {
            creates_emblem
                && valid_template(catalog, id)
                && is_derived_binding(catalog, ability, id)
        }
        None => !creates_emblem,
    }
}

/// The only local definitions eligible to travel in the printed release are
/// verified nonphysical templates linked by their official creator.
#[must_use]
pub fn contains_only_official_and_embedded_definitions(catalog: &DefinitionCatalog) -> bool {
    let mut internal = BTreeSet::new();
    for ability in &catalog.abilities {
        if let Some(definition) = ability.emblem_definition {
            let AbilityOwner::Face(owner) = ability.owner else {
                return false;
            };
            if catalog
                .face(owner)
                .and_then(|face| catalog.card(face.card))
                .is_none_or(|card| card.local_id.is_some())
                || !valid_binding(catalog, ability)
            {
                return false;
            }
            internal.insert(definition);
        }
    }
    catalog.cards.iter().all(|card| {
        (card.local_id.is_none() && card.layout != Layout::Emblem)
            || internal.contains(&card.id)
            || (is_ring_emblem(catalog, card.id) && valid_template(catalog, card.id))
    })
}
