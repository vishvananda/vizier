//! Lower the payload selected for a delayed linked ability.
use super::{
    Program, ScheduledAction, ScheduledLink, ZoneMoveDestination, ZoneMovePlacement,
    capture_free_payload, linked_captured_object_move_program, linked_destroy_program,
    linked_destroy_source_and_target_program, linked_object_set_destroy_program,
    linked_sacrifice_both_program, linked_sacrifice_program, move_program,
    prevention_counter_program, schedule_rules,
};

pub(super) fn linked_program(scheduled: &ScheduledLink) -> Option<Program> {
    Some(match &scheduled.action {
        ScheduledAction::DestroyTarget { condition } => {
            linked_destroy_program(condition.as_ref(), true)
        }
        ScheduledAction::DestroyTargetNoRegeneration => linked_destroy_program(None, false),
        ScheduledAction::DestroyObjectSet {
            selector,
            conditions,
            regeneration_allowed,
        } => linked_object_set_destroy_program(
            selector,
            conditions,
            *regeneration_allowed,
            &scheduled.timing,
        )?,
        ScheduledAction::DestroyRelatedObjectSet {
            selector,
            regeneration_allowed,
        } => crate::compiler_triggers::lowering::destroy_related_objects_program(
            selector,
            *regeneration_allowed,
        )?,
        ScheduledAction::SacrificeCapturedObjectSet => {
            vizier_content_magic::mobilize_program::sacrifice_program()
        }
        ScheduledAction::SacrificeSource
            if matches!(scheduled.timing, super::DelayedTiming::ZoneChange { .. }) =>
        {
            super::linked_controlled_sacrifice_program()
        }
        ScheduledAction::SacrificeSource | ScheduledAction::SacrificeTarget => {
            linked_sacrifice_program()
        }
        ScheduledAction::SacrificeControlledObject => super::linked_controlled_sacrifice_program(),
        ScheduledAction::SacrificeSourceAndTarget => linked_sacrifice_both_program(),
        ScheduledAction::RandomTargetSacrifice => {
            crate::compiler_activated_random_sacrifice::lower_delayed_random_target_sacrifice()
        }
        ScheduledAction::DestroySourceAndTarget => linked_destroy_source_and_target_program(),
        ScheduledAction::DestroySource => linked_destroy_program(None, true),
        ScheduledAction::MoveSource(destination) => {
            move_program::linked_source_move_program(*destination)
        }
        ScheduledAction::MoveCapturedObjectSet(ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        }) => vizier_content_magic::captured_set_exile_program(),
        ScheduledAction::MoveCapturedObjectSet(_) => return None,
        ScheduledAction::ReturnCapturedExileSetToControllerBattlefield => {
            vizier_content_magic::captured_exile_set_return_to_battlefield_program()
        }
        ScheduledAction::ReturnGraveyardSuccessorToBattlefield => {
            vizier_content_magic::zone_change_return::scheduled_battlefield_with_control_loss()
        }
        ScheduledAction::MoveCapturedObject(destination) => {
            linked_captured_object_move_program(*destination, true)
        }
        ScheduledAction::MoveLockedObject(destination) => {
            linked_captured_object_move_program(*destination, false)
        }
        ScheduledAction::MoveCapturedExileSuccessorToHand => {
            vizier_content_magic::scheduled_exile_return::program()
        }
        ScheduledAction::PreventionCounter { counter, per } => {
            prevention_counter_program(*counter, *per)
        }
        ScheduledAction::Effect(crate::EffectSpec::CopyTargetSpell(
            crate::SpellCopySpec::SourceOnce,
        )) if matches!(scheduled.timing, super::DelayedTiming::SpellCast { .. }) => {
            vizier_content_magic::casualty::copy_program()
        }
        ScheduledAction::Effect(effect) => schedule_rules::linked_rule_effect_program(effect)
            .or_else(|| crate::compiler_linked_exile::delayed_payload(effect))
            .or_else(|| capture_free_payload(std::slice::from_ref(effect)))?,
        ScheduledAction::Effects(effects) => capture_free_payload(effects)?,
        ScheduledAction::DestroyTargetAndArmCounter => {
            vizier_content_magic::combat_destruction_followup::destroy_and_arm()
        }
    })
}
