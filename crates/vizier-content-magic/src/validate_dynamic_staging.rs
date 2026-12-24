//! Existing single-object and payment staging contracts.
use super::{AbilityDefinition, AbilityKind, expression_object_indices_below};
pub(crate) fn valid_dynamic_resolution_staging(ability: &AbilityDefinition) -> bool {
    let dynamic = ability
        .resolution_payment
        .as_ref()
        .and_then(|payment| match &payment.cost {
            crate::ResolutionPaymentCost::DynamicGeneric(expression) => Some((payment, expression)),
            _ => None,
        });
    let Some((payment, expression)) = dynamic else {
        let Some(choice) = ability.resolution_object_choice.as_ref() else {
            return true;
        };
        let valid_choice_players = matches!(
            (ability.kind, choice.source_player, choice.chooser),
            (
                AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered,
                crate::TriggerPlayer::AbilityController,
                crate::TriggerPlayer::AbilityController
            ) | (
                AbilityKind::Triggered,
                crate::TriggerPlayer::SubjectController,
                crate::TriggerPlayer::SubjectController
            )
        ) || (ability.kind == AbilityKind::Triggered
            && choice.source_player == crate::TriggerPlayer::EventActor
            && choice.chooser == crate::TriggerPlayer::EventActor
            && ability.trigger.as_ref().is_some_and(|trigger| {
                trigger.captures == [crate::TriggerCapture::BattlefieldEntryActor]
            }));
        let valid_choice_bound = match ability.kind {
            AbilityKind::Spell | AbilityKind::Activated => choice.maximum == 1,
            AbilityKind::Triggered => {
                choice.maximum > 0 && choice.maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
            }
            AbilityKind::Static => false,
        };
        return valid_choice_players
            && valid_choice_bound
            && ability.resolution_payment.is_none()
            && ability.resolution_sacrifice.is_none()
            && choice.minimum <= choice.maximum
            && matches!(
                choice.predicate,
                crate::TargetPredicate::SourceControllerLibraryCardWithSourceManaValue
                    | crate::TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue
                    | crate::TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
                    | crate::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
                    | crate::TargetPredicate::ZoneCards { .. }
                    | crate::TargetPredicate::SourceControllerZoneCards { .. }
                    | crate::TargetPredicate::PermanentCharacteristics { .. }
                    | crate::TargetPredicate::PermanentTypes(_)
                    | crate::TargetPredicate::PermanentSubtypes(_)
                    | crate::TargetPredicate::PermanentTypesOrSubtypes { .. }
                    | crate::TargetPredicate::SourceControllerPermanentTypes(_)
            );
    };
    if ability.kind == AbilityKind::Triggered {
        return ability.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::SpellCast
                && trigger.additional_events.is_empty()
                && trigger.captures == [crate::TriggerCapture::SpellCaster]
        }) && matches!(expression, crate::ResolutionNumberExpression::SourcePower)
            && payment.payer == crate::TriggerPlayer::SubjectController
            && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
            && payment.preparation_program.is_none()
            && payment.alternate_program.is_none()
            && ability.resolution_sacrifice.is_none()
            && ability.resolution_object_choice.is_none()
            && ability.resolution_number_choice.is_none()
            && ability.mode_choice.is_none()
            && ability.targets.is_empty();
    }
    if ability.kind == AbilityKind::Activated {
        return payment.payer == crate::TriggerPlayer::ActivePlayer
            && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
            && payment.preparation_program.is_none()
            && payment.alternate_program.is_none()
            && ability.resolution_sacrifice.is_none()
            && ability.resolution_object_choice.is_none()
            && ability.resolution_number_choice.is_none()
            && ability.mode_choice.is_none()
            && ability.resolution_objects.as_slice()
                == [crate::ResolutionObjectDefinition::TargetGroup(1)]
            && ability.targets.len() == 1
            && expression_object_indices_below(expression, 1, 0);
    }
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return false;
    };
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return false;
    };
    let supported_player = |player| {
        matches!(
            player,
            crate::TriggerPlayer::AbilityController | crate::TriggerPlayer::ActivePlayer
        )
    };
    let choice_bound = 1_u16.checked_add(choice.maximum);
    ability.kind == AbilityKind::Spell
        && payment.effect_on == crate::ResolutionPaymentOutcome::Paid
        && payment.preparation_program.is_none()
        && supported_player(payment.payer)
        && sacrifice.chooser == crate::ResolutionSacrificeChooser::Controller
        && sacrifice.effect_on == crate::ResolutionSacrificeOutcome::Sacrificed
        && supported_player(sacrifice.controller)
        && choice.maximum == 1
        && supported_player(choice.source_player)
        && supported_player(choice.chooser)
        && choice_bound.is_some_and(|bound| expression_object_indices_below(expression, bound, 0))
}
