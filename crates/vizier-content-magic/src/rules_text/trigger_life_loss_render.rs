use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, ResolutionSacrificeChooser, ResolutionSacrificeOutcome,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerPlayer,
};

use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = super::trigger(ability)?;
    let payment =
        ability
            .resolution_payment
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "life-loss discard payment",
            ))?;
    let sacrifice =
        ability
            .resolution_sacrifice
            .as_ref()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "life-loss sacrifice alternative",
            ))?;
    let expected_types = crate::PermanentType::ALL
        .into_iter()
        .filter_map(|value| catalog.registries.card_types.id_for(value.oracle_name()))
        .collect::<Vec<_>>();
    let TargetPredicate::PermanentTypes(types) = &sacrifice.predicate else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "all permanent sacrifice predicate",
        ));
    };
    if trigger.event != TriggerEventKind::LifeChange
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.exclude_source
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.captures.as_slice() != [crate::TriggerCapture::LifeLost]
        || trigger.observation_condition.is_some()
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Declined
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || !matches!(
            payment.cost,
            ResolutionPaymentCost::DiscardCards { count: 1 }
        )
        || types.len() != expected_types.len()
        || expected_types.iter().any(|value| !types.contains(value))
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || !sacrifice.exclude_source
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "life-loss sacrifice-unless-discard contract",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(
        "Whenever you lose life, for each 1 life you lost, sacrifice a permanent other than ",
    );
    output.extend(object_subject(catalog, face, false));
    output.text(" unless you discard a card.");
    Ok(output.finish())
}
