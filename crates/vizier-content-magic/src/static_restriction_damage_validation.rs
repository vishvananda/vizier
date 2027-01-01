use crate::{
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
};

pub(super) fn allows(
    source: &StaticDamageSource,
    recipient: StaticDamageRecipient,
    condition: StaticDamageCondition,
    outcome: StaticDamageOutcome,
) -> bool {
    match outcome {
        StaticDamageOutcome::RedirectToSourceController => {
            matches!(source, StaticDamageSource::ChosenColorSpells(_))
                && recipient == StaticDamageRecipient::Controller
                && condition == StaticDamageCondition::Always
        }
        StaticDamageOutcome::RedirectToSource => matches!(
            recipient,
            StaticDamageRecipient::Controller | StaticDamageRecipient::ControllerAndOtherPermanents
        ),
        StaticDamageOutcome::AsInfect | StaticDamageOutcome::RedirectToAttachedObject => {
            source == &StaticDamageSource::Any
                && recipient == StaticDamageRecipient::Controller
                && condition == StaticDamageCondition::Always
        }
        StaticDamageOutcome::RedirectToAttachedObjectController => {
            source == &StaticDamageSource::Any
                && recipient == StaticDamageRecipient::AttachedObject
                && condition == StaticDamageCondition::Always
        }
        StaticDamageOutcome::ControllerLifeFloor { .. } => {
            matches!(
                source,
                StaticDamageSource::Any
                    | StaticDamageSource::ChosenColor
                    | StaticDamageSource::LastChosenColor
            ) && recipient == StaticDamageRecipient::Controller
                && condition == StaticDamageCondition::Always
        }
        StaticDamageOutcome::Prevent | StaticDamageOutcome::ColorlessSourceForColors { .. } => true,
    }
}

#[cfg(test)]
pub(crate) fn attached_redirection_requires_an_unfiltered_controller_damage_replacement() {
    assert!(allows(
        &StaticDamageSource::Any,
        StaticDamageRecipient::Controller,
        StaticDamageCondition::Always,
        StaticDamageOutcome::RedirectToAttachedObject,
    ));
    assert!(!allows(
        &StaticDamageSource::AttachedObject,
        StaticDamageRecipient::Controller,
        StaticDamageCondition::Always,
        StaticDamageOutcome::RedirectToAttachedObject,
    ));
    assert!(!allows(
        &StaticDamageSource::Any,
        StaticDamageRecipient::AttachedObject,
        StaticDamageCondition::Always,
        StaticDamageOutcome::RedirectToAttachedObject,
    ));
    assert!(allows(
        &StaticDamageSource::Any,
        StaticDamageRecipient::AttachedObject,
        StaticDamageCondition::Always,
        StaticDamageOutcome::RedirectToAttachedObjectController,
    ));
    assert!(!allows(
        &StaticDamageSource::Any,
        StaticDamageRecipient::Controller,
        StaticDamageCondition::Always,
        StaticDamageOutcome::RedirectToAttachedObjectController,
    ));
}
