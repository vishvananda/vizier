use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, SourceTapCondition,
    TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::token::{RulesTextErrorKind, RulesTextToken};
use vizier_rules::{ActionKind, Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

pub(super) fn render_source_counter_target_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target_group] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one source-counter damage target",
        ));
    };
    if target_group.predicate != TargetPredicate::Any {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "any source-counter damage target",
        ));
    }
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-counter damage activation",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source-counter damage resolution program",
        ))?;
    let [target, source] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter damage parameters",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || source.value_type != ValueType::Object
        || target.value_type != ValueType::Target
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed source-counter damage parameters",
        ));
    }
    let [
        Operation::ValidateTarget {
            target: validated_target,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: counter_register,
            value,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter damage operations",
        ));
    };
    let counter = CounterKind::from_runtime_tag(*value).ok_or(
        RulesTextErrorKind::InvalidProgramShape("source-counter damage kind"),
    )?;
    if validated_target != target
        || inputs.as_slice() != [*source, *counter_register]
        || damage_inputs.as_slice() != [*target, *amount]
        || activation
            .variable_mana_cost_counter
            .is_some_and(|value| value != counter)
        || !activation.taps_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter damage operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.extend(object_subject(catalog, face, true));
    output.text(" deals damage equal to the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on it to ");
    output.extend(target_phrase(catalog, target_group)?);
    output.text(".");
    if activation.variable_mana_cost_counter.is_some() {
        output.text(" X is the number of ");
        output.token(RulesTextToken::Counter(counter));
        output.text("s on ");
        output.extend(object_subject(catalog, face, false));
        output.text(".");
    }
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_end_step_source_destroy_and_counter_damage(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::End)
        || trigger.source_tap_condition != SourceTapCondition::Untapped
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step trigger shape",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step resolution program",
        ))?;
    let [source, controller] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step parameters",
        ));
    };
    if program.kind != ProgramKind::TriggerResolution
        || source.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "typed source counter end-step parameters",
        ));
    }
    let [
        Operation::AsTarget {
            out: target,
            input: targeted_source,
        },
        Operation::ConstInt {
            out: counter_register,
            value,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs,
        },
        Operation::ConstBool {
            out: regeneration,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: destroy_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step operations",
        ));
    };
    let counter = CounterKind::from_runtime_tag(*value).ok_or(
        RulesTextErrorKind::InvalidProgramShape("source counter end-step kind"),
    )?;
    if targeted_source != source
        || inputs.as_slice() != [*source, *counter_register]
        || destroy_inputs.as_slice() != [*target, *regeneration]
        || damage_inputs.as_slice() != [*controller, *amount]
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter end-step operands",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, if ");
    output.extend(object_subject(catalog, face, false));
    output.text(" is untapped, destroy ");
    output.extend(object_subject(catalog, face, false));
    output.text(" and it deals damage to you equal to the number of ");
    output.token(RulesTextToken::Counter(counter));
    output.text("s on it.");
    Ok(output.finish())
}

pub(super) fn render_chosen_counter_move(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("chosen counter transfer");
    let [donor, recipient] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if !single_counter_move_target(donor)
        || !single_counter_move_target(recipient)
        || *program != crate::move_chosen_counter_program()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Move a counter from target ");
    output.extend(target_phrase(catalog, donor)?);
    output.text(" onto a second target ");
    match &recipient.predicate {
        TargetPredicate::PermanentOtherThanTarget { target_group: 1 } => output.text("permanent"),
        TargetPredicate::PermanentTypesOtherThanTarget {
            target_group: 1,
            card_types,
        } => {
            super::fragments::append_card_type_list(&mut output, card_types, "or");
        }
        _ => return Err(invalid()),
    }
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn single_counter_move_target(group: &crate::TargetGroupDefinition) -> bool {
    group.minimum == 1
        && group.maximum == 1
        && group.maximum_source_counter.is_none()
        && group.chooser == crate::TargetChooser::AbilityController
}

pub(super) fn render_source_death_counter_copy(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one counter recipient",
        ));
    };
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("death trigger"))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "counter placement program",
        ))?;
    let optional_target = match (target.minimum, target.maximum) {
        (1, 1)
            if crate::duplicate_departed_counters_source(program).is_some()
                && trigger.captures.is_empty() =>
        {
            false
        }
        (0, 1)
            if *program == crate::duplicate_departed_counters_target_group_program()
                && trigger.captures == [crate::TriggerCapture::ZoneChangePredecessor] =>
        {
            true
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one counter placement target",
            ));
        }
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || !matches!(
            trigger.subject,
            TriggerSubject::Source | TriggerSubject::SourceOrMatching
        )
        || trigger.from_zone != Some(crate::AbilityZone::Battlefield)
        || trigger.to_zone != Some(crate::AbilityZone::Graveyard)
        || trigger.intervening_condition.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-death counter placement",
        ));
    }
    let matched_creature = trigger.subject == TriggerSubject::SourceOrMatching;
    let subject_filter_valid = if matched_creature {
        optional_target
            && trigger.controller_scope == TriggerControllerScope::SourceController
            && matches!(&trigger.object_filter, Some(TargetPredicate::PermanentTypes(types))
                if matches!(types.as_slice(), [creature] if Some(*creature) == catalog.registries.card_types.id_for("Creature")))
    } else {
        trigger.controller_scope == TriggerControllerScope::Any && trigger.object_filter.is_none()
    };
    if !subject_filter_valid || trigger.exclude_source || !trigger.additional_events.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "departed creature filter",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(if matched_creature {
        "Whenever "
    } else {
        "When "
    });
    output.extend(object_subject(catalog, face, false));
    if matched_creature {
        let creature = catalog.registries.card_types.id_for("Creature");
        if !optional_target
            || trigger.controller_scope != TriggerControllerScope::SourceController
            || !matches!(&trigger.object_filter, Some(TargetPredicate::PermanentTypes(types))
            if matches!(types.as_slice(), [kind] if Some(*kind) == creature))
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "observed creature donor",
            ));
        }
        output.text(" or another creature you control");
    }
    output.text(" dies, ");
    if let Some(condition) = trigger.condition_program {
        if !catalog
            .program(condition)
            .is_some_and(crate::is_departed_counter_condition)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "departed counter condition",
            ));
        }
        output.text(if matched_creature {
            "if it had counters on it, put its counters on "
        } else {
            "if it had counters on it, put those counters on "
        });
    } else if optional_target {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "missing departed counter guard",
        ));
    } else {
        output.text("put its counters on ");
    }
    output.text(if optional_target {
        "up to one target "
    } else {
        "target "
    });
    output.extend(target_phrase(catalog, target)?);
    output.text(".");
    Ok(output.finish())
}
