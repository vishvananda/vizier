//! Lower player changes captured by triggered abilities.
use crate::{TriggerEffect, TriggerPlayer};
use vizier_rules::{Program, ProgramKind};

pub(super) fn lower(effect: &TriggerEffect) -> Option<Program> {
    Some(match effect {
        TriggerEffect::GainLife { player, amount } => {
            crate::compiler_effects::player_effect_trigger(
                *amount,
                matches!(player, TriggerPlayer::SubjectController),
                vizier_rules::ProposalKind::LifeChange,
            )
        }
        TriggerEffect::LoseLife { player, amount } => {
            crate::compiler_effects::player_effect_trigger(
                -*amount,
                matches!(player, TriggerPlayer::SubjectController),
                vizier_rules::ProposalKind::LifeChange,
            )
        }
        TriggerEffect::DamagedPlayerLosesLifeFraction { divisor, rounding } => {
            crate::life_fraction::captured_player_loss(*divisor, *rounding)?
        }
        TriggerEffect::LoseLifeEqualToGraveyardCardTypeCount { player, card_type } => {
            return crate::compiler_triggers::graveyard_damage::lower(*player, *card_type);
        }
        TriggerEffect::GainLifeEqualToCapturedDamage { player } => {
            crate::compiler_damage_controller_life::program(*player)
        }
        TriggerEffect::CreateTokenEqualToCapturedDamage { player, .. } => {
            crate::compiler_damage_token_creation::program(*player)?
        }
        TriggerEffect::DealDamageEqualToCapturedDamage { .. }
        | TriggerEffect::DealDamageEqualToUntappedLandsAtTurnStart { .. } => {
            crate::compiler_effects::captured_player_amount_effect_trigger(
                vizier_rules::ProposalKind::Damage,
            )
        }
        TriggerEffect::DealDamageEqualToReceivedDamageToAttachedController => {
            crate::compiler_damage_trigger_attached::program(
                crate::compiler_damage_trigger_attached::Recipient::SourceToSubjectController,
            )
        }
        TriggerEffect::DealDamageEqualToCapturedDamageToAttachedObject => {
            crate::compiler_damage_trigger_attached::program(
                crate::compiler_damage_trigger_attached::Recipient::AttachedObject,
            )
        }
        TriggerEffect::DealDamageEqualToCapturedDamageToSubjectController => {
            crate::compiler_damage_trigger_attached::program(
                crate::compiler_damage_trigger_attached::Recipient::SubjectController,
            )
        }
        TriggerEffect::DealDamage { player, amount } => {
            crate::compiler_effects::player_effect_trigger(
                *amount,
                matches!(player, TriggerPlayer::SubjectController),
                vizier_rules::ProposalKind::Damage,
            )
        }
        TriggerEffect::DealDamageUnlessSourceAcquiredThisTurn { amount } => {
            vizier_content_magic::source_control_damage_program(*amount)
        }
        TriggerEffect::AttachedObjectDealsDamageToOwner { amount } => {
            crate::compiler_triggers::attached_upkeep_damage_owner::lower(*amount)
        }
        TriggerEffect::DealDamageToHistoricalRecipients { amount } => {
            super::historical_damage_recipient_trigger(*amount)
        }
        TriggerEffect::AddMana {
            player: TriggerPlayer::ActivePlayer | TriggerPlayer::AbilityController,
            color,
            amount,
        } => crate::compiler_effects::resource_action_program(
            Some(*color as i64),
            i64::from(*amount),
            ProgramKind::TriggerResolution,
        ),
        TriggerEffect::AddManaOfProducedKind {
            player: TriggerPlayer::ActivePlayer,
            amount,
        } => crate::compiler_effects::resource_action_program(
            None,
            i64::from(*amount),
            ProgramKind::TriggerResolution,
        ),
        TriggerEffect::AddManaOfSourceChosenColor {
            player: TriggerPlayer::ActivePlayer,
            amount,
        } => crate::compiler_triggers::mana_chosen_color::lower(*amount),
        TriggerEffect::AddManaChoosingColorUntilEndOfTurn {
            player: TriggerPlayer::AbilityController,
            amount,
        } => crate::compiler_turn_mana::lower_choosing_color(*amount),
        TriggerEffect::AddManaOfSourceChosenColor { .. }
        | TriggerEffect::MayGainLife { .. }
        | TriggerEffect::AddMana { .. }
        | TriggerEffect::AddManaOfProducedKind { .. }
        | TriggerEffect::AddManaChoosingColorUntilEndOfTurn { .. }
        | TriggerEffect::AddManaUntilEndOfTurn { .. }
        | TriggerEffect::AddManaUntilEndOfPhase { .. } => return None,
        TriggerEffect::MayAddManaForSnowLand { .. }
        | TriggerEffect::DealDamageEqualToControlledSnowLands { .. } => {
            crate::compiler_triggers::snow_lowering::lower_trigger_player_change(effect)
        }
        TriggerEffect::DealDamageEqualToControlledBasicLands { land_type, .. } => {
            super::controlled_basic_land_damage_program(*land_type)
        }
        TriggerEffect::DealDamageEqualToActivePlayerCharacteristicCount { .. }
        | TriggerEffect::PlayerChangeByHandSize { .. }
        | TriggerEffect::DoubleSubjectControllerLife
        | TriggerEffect::DamageSubjectControllerEqualToToughness
        | TriggerEffect::GainLifeAndDrawEqualToSubjectToughness
        | TriggerEffect::PutPlusOneCounterOnSource
        | TriggerEffect::PutCounterOnSubject { .. }
        | TriggerEffect::PutCounterOnPlayer { .. } => {
            crate::compiler_triggers::trigger_change_lowering::lower(effect)
        }
    })
}
