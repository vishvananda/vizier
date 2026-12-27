//! Target-group selection and resolution legality shared by stack abilities.

use vizier_content_magic::{AbilityDefinition, TargetGroupDefinition};

use super::super::query::{AbilityTargetQueries, RulesQuery};
use super::{
    MagicCommandMeta, MagicEngine, MagicOutcome, OptionalDestructionChoice, ResolutionContext,
};
use crate::state::{StackAbilityState, StackChoices};

pub(super) fn unannounced_modal_outcome(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: vizier_core::ObjectId,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Option<MagicOutcome> {
    let subject = super::super::in_flight::InFlightSubject::ResolutionAbility(object);
    if definition.mode_choice.is_some()
        && !ability.choices.modes_announced()
        && !super::super::command::trigger_modes::offers_no_mode(engine, subject)
        && (definition.chooses_modes_on_resolution()
            || engine.modal_ability_has_completion(subject))
    {
        if super::super::command::trigger_modes::draws(engine, ability.definition) {
            return Some(super::super::command::trigger_modes::draw(
                engine, meta, object,
            ));
        }
        Some(engine.suspend_subject_for_modes(meta, subject))
    } else {
        None
    }
}

pub(super) fn all_illegal_targets_outcome(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: vizier_core::ObjectId,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> Option<MagicOutcome> {
    super::super::resolution_evaluation::all_modal_targets_illegal(engine.rules_query(), object)
        .unwrap_or_else(|| all_selected_targets_illegal(engine.rules_query(), ability, definition))
        .then(|| {
            engine.resolve_stack_ability_effects(
                meta,
                object,
                ability,
                definition,
                ResolutionContext {
                    applies: false,
                    program: None,
                    finalize: true,
                    choices: StackChoices::default(),
                    optional_destruction_choice: OptionalDestructionChoice::NoDecision,
                    source_plan: super::super::payment::ManaSourcePaymentPlan::default(),
                    payment_change: Vec::new(),
                    progress_change: None,
                    zone_change_requests: Vec::new(),
                    payment_zone_changes: Vec::new(),
                },
            )
        })
}

pub(in crate::game) fn selected_mode_targets<'a>(
    definition: &'a AbilityDefinition,
    choices: &StackChoices,
) -> Option<&'a [TargetGroupDefinition]> {
    let selected = choices.modes.first()?;
    definition
        .mode_choice
        .as_ref()?
        .modes
        .iter()
        .find(|mode| mode.ordinal == selected.0)
        .map(|mode| mode.targets.as_slice())
}

pub(in crate::game) fn all_selected_targets_illegal<'a>(
    engine: impl Into<RulesQuery<'a>>,
    ability: &StackAbilityState,
    definition: &AbilityDefinition,
) -> bool {
    let groups = selected_mode_targets(definition, &ability.choices).unwrap_or(&definition.targets);
    let query: RulesQuery<'a> = engine.into();
    let queries = AbilityTargetQueries {
        observation: crate::game::query::TargetObservation::for_ability(
            definition,
            &ability.captured,
            query.active_flow().combat.as_ref(),
        ),
        query,
        ability: definition.id,
        groups,
        choices: &ability.choices,
        source_controller: ability.controller,
        source: ability.source.clone(),
        variables: Some(&ability.choices.variables),
    };
    queries.all_selected_targets_illegal()
}
