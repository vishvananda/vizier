//! Which granted static abilities the engine asks their recipient for.
//!
//! A reader of a static rule asks the abilities that an object has now, so a
//! granted rule applies as a printed one does (rule 613.1f). Contributions
//! are matched for each instance from layer 6, where the ability begins;
//! the content states which changes that is. The granting ability is read
//! without grants of its own. Cost modifiers and restrictions are read from
//! the current abilities, once for each instance where the reader counts.
use vizier_content_magic::{
    MaximumHandSize, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource, StaticLibraryTopPermission, StaticOperation, StaticPlayerReference,
    StaticRestriction, applies_from_a_grant, decode_static_cost_modifier,
    decode_static_library_top_permission, decode_static_operations, decode_static_restriction,
};

use super::static_ability::NodeStatic;
use crate::EffectSpec;

/// Whether the engine asks the recipient of `node` for all that it does. A
/// static ability that grants in turn would name its companion with the
/// ordinal of the first grant, so it is refused.
pub(super) fn is_read(node: &NodeStatic) -> bool {
    if node.grant.is_some() || !node.additional_costs.is_empty() || node.event_body.is_some() {
        return false;
    }
    if let Some(zones) = node.zones.as_deref() {
        // A spell is asked for split second, and a graveyard card for its
        // dredge as its owner would draw.
        return node.contribution.is_none()
            && node.effects.is_empty()
            && decode_static_restriction(&node.program).is_ok_and(|rule| {
                zones == [crate::AbilityZone::Stack] && rule == StaticRestriction::SplitSecond
                    || zones == [crate::AbilityZone::Graveyard]
                        && matches!(rule, StaticRestriction::Dredge { .. })
            });
    }
    // Changes of a described set are contributions, as the catalog builds
    // them from the node or from its effects.
    let contributes = node.contribution.is_some()
        || !node.effects.is_empty()
            && node
                .effects
                .iter()
                .all(|effect| matches!(effect, EffectSpec::StaticSelectedPermanentEffects { .. }));
    if contributes {
        return node
            .contribution
            .as_ref()
            .is_none_or(|contribution| contribution.material.is_none())
            && decode_static_operations(&node.program).is_ok_and(|operations| {
                !operations.is_empty()
                    && applies_from_a_grant(&operations)
                    && operations.iter().all(grants_no_static_ability)
            });
    }
    node.effects
        .iter()
        .all(|effect| matches!(effect, EffectSpec::StaticEffectDiscardMayTopdeck(_)))
        && (decode_static_cost_modifier(&node.program).is_ok()
            // The reader of looks asks the current abilities, and a second
            // look shows nothing more (rule 401.5).
            || matches!(
                decode_static_library_top_permission(&node.program),
                Ok(StaticLibraryTopPermission::Look)
            )
            || decode_static_restriction(&node.program).is_ok_and(|rule| read_where_held(&rule)))
}

/// A granted ability is no companion of another static ability.
fn grants_no_static_ability(operation: &StaticOperation) -> bool {
    !matches!(
        operation,
        StaticOperation::GrantAbility {
            independent: true,
            ..
        } | StaticOperation::GrantAbility {
            only_if_no_rampage: true,
            ..
        }
    )
}

/// A rule that the engine reads from the current abilities of its holder.
/// Each is the same when one definition is held twice, or its reader counts
/// each instance, as the combat and crew readers do.
fn read_where_held(rule: &StaticRestriction) -> bool {
    // Prevention of all damage to the holder is the same however often it is
    // held, and the engine reads it from the holder's current abilities.
    if matches!(
        rule,
        StaticRestriction::DamageInterception {
            source: StaticDamageSource::Any,
            recipient: StaticDamageRecipient::Source,
            condition: StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::Prevent,
        }
    ) {
        return true;
    }
    matches!(
        rule,
        // The trigger rules are read from the current abilities, once for
        // each instance.
        StaticRestriction::TriggerRule
            | StaticRestriction::CantAttack
            | StaticRestriction::CantBlock
            | StaticRestriction::CantBeBlocked
            | StaticRestriction::CantBeBlockedByMoreThanOne
            | StaticRestriction::CanBlockOnlyFlying
            | StaticRestriction::MayAssignCombatDamageAsUnblocked
            | StaticRestriction::CanBlockAnyNumber
            | StaticRestriction::AssignCombatDamageUsingToughness
            | StaticRestriction::CantActivateAbilities
            | StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
            | StaticRestriction::CantBeBlockedByLowerPower
            | StaticRestriction::CantBeBlockedExceptByThreeOrMore
            | StaticRestriction::CantBeBlockedByGreaterPower
            | StaticRestriction::CountRule(_)
            | StaticRestriction::CantBeBlockedByWalls
            | StaticRestriction::BlockableOnlyByWallsOrFlying
            | StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
            | StaticRestriction::CantBeBlockedByPermanentTypes { .. }
            | StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { .. }
            | StaticRestriction::CantBeBlockedByBlockerPowerAtMost { .. }
            | StaticRestriction::CantBeBlockedByColors { .. }
            | StaticRestriction::CantBeBlockedByKeyword { .. }
            | StaticRestriction::CantBlockAttackerPowerAtLeast { .. }
            | StaticRestriction::CantBlockAttackerColorPowerAtLeast { .. }
            | StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
            | StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { .. }
            | StaticRestriction::CantAttackOwner
            | StaticRestriction::CantAttackOwnerOrPlaneswalkers
            | StaticRestriction::CantAttackPlayerItAttacked
            | StaticRestriction::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast { .. }
            | StaticRestriction::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticRestriction::DescribedBlock { .. }
            | StaticRestriction::ByPlayer { .. }
            | StaticRestriction::AdditionalBlockCapacity { .. }
            | StaticRestriction::TapPowerBonus { .. }
            | StaticRestriction::AttacksEachCombatIfAble
            | StaticRestriction::ControllerDamageKeepsLife
            | StaticRestriction::ControllerGainsLifeFromRadiation
            | StaticRestriction::ControllerHasHexproof
            | StaticRestriction::PlayersHaveHexproof
            | StaticRestriction::ControllerIgnoresOpponentsHexproof
            | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
            | StaticRestriction::CantLoseForLifeTotal
            | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
            | StaticRestriction::PlayWithHandRevealed
            | StaticRestriction::SplitSecond
            | StaticRestriction::Prohibition { .. }
            | StaticRestriction::MaximumHandSize {
                player: StaticPlayerReference::SourceController,
                maximum: MaximumHandSize::Unlimited | MaximumHandSize::Fixed(_),
            }
    )
}
