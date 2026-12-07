//! Reconstruct suspect from typed actions, operands and trigger conditions.
use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ManaSymbol, TriggerEventKind,
};
use vizier_rules::{ActionKind, Operation, ProposalKind, QueryKind};
fn flatten<'a>(operations: &'a [Operation], output: &mut Vec<&'a Operation>) {
    for operation in operations {
        output.push(operation);
        match operation {
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => {
                flatten(then_operations, output);
                flatten(else_operations, output);
            }
            Operation::ForEach { operations, .. } => flatten(operations, output),
            _ => {}
        }
    }
}
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("suspect action");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let mut operations = Vec::new();
    flatten(&program.operations, &mut operations);
    if !operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SuspectObject
                    | ActionKind::RemoveSuspectedObject
                    | ActionKind::ReanimateSuspectedObject,
                ..
            }
        )
    }) {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if ability.kind == AbilityKind::Activated {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    if operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RemoveSuspectedObject,
                ..
            }
        )
    }) {
        output.text("Target creature is no longer suspected.");
    } else if operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ReanimateSuspectedObject,
                ..
            }
        )
    }) {
        output.text(
            "Return target creature card from your graveyard to the battlefield. Suspect it.",
        );
    } else if let Some(trigger) = &ability.trigger {
        if trigger.event != TriggerEventKind::AttackersDeclared || !ability.targets.is_empty() {
            return Err(invalid());
        }
        let condition = ability
            .programs
            .condition
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        if !condition.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::Query {
                    kind: QueryKind::ObjectIsSuspected,
                    ..
                }
            )
        }) {
            return Err(invalid());
        }
        output.text("Whenever this creature attacks, if it's not suspected, you may suspect it.");
    } else if let Some(inputs) = operations.iter().find_map(|operation| match operation {
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } => Some(inputs),
        _ => None,
    }) {
        let [_, _, amount] = inputs.as_slice() else {
            return Err(invalid());
        };
        let count = operations
            .iter()
            .find_map(|operation| match operation {
                Operation::ConstInt { out, value } if out == amount => Some(*value),
                _ => None,
            })
            .ok_or_else(invalid)?;
        output.text("If this creature is suspected, put ");
        output.text(if count == 1 {
            "a".to_owned()
        } else {
            count.to_string()
        });
        output.text(if count == 1 {
            " +1/+1 counter on it. Otherwise, suspect it."
        } else {
            " +1/+1 counters on it. Otherwise, suspect it."
        });
    } else {
        if let Some(inputs) = operations.iter().find_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs,
                ..
            } => Some(inputs),
            _ => None,
        }) {
            let [_, amount, _, _] = inputs.as_slice() else {
                return Err(invalid());
            };
            let count = operations
                .iter()
                .find_map(|operation| match operation {
                    Operation::ConstInt { out, value } if out == amount => {
                        u32::try_from(*value).ok()
                    }
                    _ => None,
                })
                .ok_or_else(invalid)?;
            output.text("Counter target spell unless its controller pays ");
            output.token(RulesTextToken::ManaSymbol(ManaSymbol::Generic(count)));
            output.text(".\n");
        }
        let target = ability.targets.last();
        if let Some(target) = target {
            if target.minimum == 0 {
                output.text("Suspect up to one target creature.");
            } else {
                output.text("Suspect target creature.");
            }
        } else if ability.kind == AbilityKind::Activated {
            output.text("Suspect this creature.");
        } else {
            return Err(invalid());
        }
    }
    Ok(output.finish())
}

fn ordinary_source_zone_trigger(
    ability: &AbilityDefinition,
    from: Option<crate::AbilityZone>,
    destination: crate::AbilityZone,
) -> Result<(), RulesTextErrorKind> {
    use crate::{
        SourceTapCondition, TriggerControllerScope, TriggerSubject, ZoneChangeReasonFilter,
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source suspect trigger");
    let t = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.announcement_mode_choice().is_some()
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || t.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || t.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || t.event != TriggerEventKind::ZoneChange
        || !t.additional_events.is_empty()
        || t.subject != TriggerSubject::Source
        || t.controller_scope != TriggerControllerScope::Any
        || t.source_tap_condition != SourceTapCondition::Any
        || t.exclude_source
        || t.step.is_some()
        || t.zone_change_reason != ZoneChangeReasonFilter::Any
        || t.from_zone != from
        || t.to_zone != Some(destination)
        || t.object_filter.is_some()
        || t.condition_program.is_some()
        || t.intervening_condition.is_some()
        || t.observation_condition.is_some()
        || !t.captures.is_empty()
    {
        return Err(invalid());
    }
    Ok(())
}

pub(super) fn render_entry_clearance(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ordinary_source_zone_trigger(ability, None, crate::AbilityZone::Battlefield)?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("untargeted Suspect clearance");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if !ability.targets.is_empty()
        || *program != crate::suspect_program::clear_battlefield_creatures()
    {
        return Err(invalid());
    }
    let mut out = TokenBuilder::default();
    out.text("When ");
    out.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    out.text(" enters, all suspected creatures are no longer suspected.");
    Ok(out.finish())
}

pub(super) fn render_death(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_death_verb(catalog, face, ability, false)
}

pub(super) fn render_death_with_reminder(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_death_verb(catalog, face, ability, true)
}

fn render_death_verb(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    printed_reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    ordinary_source_zone_trigger(
        ability,
        Some(crate::AbilityZone::Battlefield),
        crate::AbilityZone::Graveyard,
    )?;
    let invalid = || RulesTextErrorKind::InvalidProgramShape("life gain and optional Suspect");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let Some(Operation::ConstInt { value: amount, .. }) = program.operations.first() else {
        return Err(invalid());
    };
    if target.minimum != 0
        || target.maximum != 1
        || target.maximum_source_counter.is_some()
        || target.chooser != crate::TargetChooser::AbilityController
        || target.predicate != crate::TargetPredicate::OpponentPermanentTypes(vec![creature])
        || crate::suspect_program::gain_life_then_suspect(*amount).as_ref() != Some(program)
    {
        return Err(invalid());
    }
    let mut out = TokenBuilder::default();
    out.text("When ");
    out.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    out.text(format!(
        " dies, you gain {amount} life and suspect up to one target creature an opponent controls."
    ));
    if printed_reminder {
        out.text(" (A suspected creature has menace and can't block.)");
    }
    Ok(out.finish())
}
