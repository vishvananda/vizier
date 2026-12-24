//! Specialized damage subjects retain their own batch matching procedures.
use super::{EngineFault, attached_damage_triggers};
use crate::game::token_damage_trigger::{self, Input};
use vizier_content_magic::TriggerSubject;

#[path = "damage_triggers_matching.rs"]
pub(super) mod matching;

pub(super) fn collect(input: Input<'_, '_>) -> Result<bool, EngineFault> {
    let trigger = input
        .ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?;
    if let TriggerSubject::MatchingDamage(watch) = trigger.subject {
        matching::collect(input, watch)?;
        return Ok(true);
    }
    if trigger.subject == TriggerSubject::ControlledCreatureCombatDamage {
        super::super::controlled_combat_player_hits::collect_creatures(input, None)?;
        return Ok(true);
    }
    if let TriggerSubject::ControlledCreatureSubtypeCombatDamage(subtype) = trigger.subject {
        super::super::controlled_combat_player_hits::collect_creatures(input, Some(subtype))?;
        return Ok(true);
    }
    if trigger.subject == TriggerSubject::ControlledEnchantedCreatureCombatDamage {
        super::super::enchanted_damage_trigger::collect(input)?;
        return Ok(true);
    }
    if trigger.subject == TriggerSubject::ControlledCreatureTokensCombatDamage {
        token_damage_trigger::collect(input)?;
        return Ok(true);
    }
    if matches!(
        trigger.subject,
        TriggerSubject::AttachedObject
            | TriggerSubject::AttachedCreatureCombatDamage
            | TriggerSubject::AttachedCreatureDamage
            | TriggerSubject::EnchantedCreatureCombatDamage
            | TriggerSubject::AttachedDamageRecipientObject
            | TriggerSubject::AttachedCombatDamageRecipient
            | TriggerSubject::DamagedAttachedObject
            | TriggerSubject::DamageRecipientAttachedObject
            | TriggerSubject::AttachedObjectCombatDamage
    ) {
        attached_damage_triggers::collect(attached_damage_triggers::Input {
            query: input.query,
            damage: input.damage,
            caused_by: input.caused_by,
            output: input.output,
            source: input.source,
            controller: input.controller,
            ability: input.ability,
            trigger,
        })?;
        return Ok(true);
    }
    Ok(false)
}
