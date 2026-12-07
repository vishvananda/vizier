use crate::{
    AbilityAst, EffectSpec, ResolutionPaymentCostSpec, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPaymentSpec, TriggerControllerScope, TriggerPlayer,
};

pub(crate) fn sacrifice_unless_mill(
    count: u16,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        .contains(&count)
        .then_some(())?;
    Some((
        super::step_trigger_with_resolution_ast(
            TriggerControllerScope::SourceController,
            Some(ResolutionPaymentSpec {
                cost: ResolutionPaymentCostSpec::MillCards { count },
                payer: TriggerPlayer::AbilityController,
                effect_on: ResolutionPaymentOutcome::Declined,
                repetition: ResolutionPaymentRepetition::Once,
                preparation_effects: Vec::new(),
                alternate_effects: Vec::new(),
            }),
            None,
            EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice,
        ),
        "trigger.upkeep_sacrifice_source_unless_mill",
        "trigger.resolution_mill_or_sacrifice_source",
    ))
}
