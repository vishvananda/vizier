//! Attached color-set choices use the runtime-owned, replayable program shape.
use crate::ability_spec::{ChosenValueUse, EffectRecipient, ValueChoiceSpec};
use vizier_rules::{Program, ScalarChoiceKind};

pub(crate) fn lower(choice: &ValueChoiceSpec) -> Option<Program> {
    (choice.domain == ScalarChoiceKind::Color
        && choice.chooser == EffectRecipient::AbilityController
        && matches!(
            choice.use_value,
            ChosenValueUse::RecordAndSetAttachedObjectColors
                | ChosenValueUse::RecordAndSetTargetColors
        )
        && !choice.optional)
        .then(vizier_content_magic::chosen_colors::resolution)
}
