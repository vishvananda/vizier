//! Decode Earthbend from its typed action and delayed return definition.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TriggerEventKind,
    TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, Program};

fn integer(program: &Program, register: vizier_rules::Register) -> Result<i64, RulesTextErrorKind> {
    program
        .operations
        .iter()
        .rev()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if *out == register => Some(*value),
            _ => None,
        })
        .ok_or(RulesTextErrorKind::InvalidProgramShape("earthbend integer"))
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("earthbend program"))?;
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "earthbend mechanic",
        ))?
        .external_id
        .as_str();
    render_program(
        catalog,
        face,
        ability,
        program,
        mechanic.ends_with("reminder"),
        mechanic == "earthbend.sequence_reminder",
    )
}

pub(super) fn render_mode(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    reminder: bool,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    use vizier_rules::ValueType;
    let [
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ConstInt { out: amount, .. },
        Operation::ConstInt { out: ordinal, .. },
        Operation::ApplyAction {
            kind: ActionKind::Earthbend,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [bound, controller, binding] = program.parameters.as_slice() else {
        return None;
    };
    let [group] = ability.targets.as_slice() else {
        return None;
    };
    let land = catalog.registries.card_types.id_for("Land")?;
    if !program.captures.is_empty()
        || bound != target
        || controller.value_type != ValueType::Player
        || binding.value_type != ValueType::Ability
        || inputs.as_slice() != [*target, *amount, *binding, *ordinal]
        || group.minimum != 1
        || group.maximum != 1
        || group.maximum_source_counter.is_some()
        || group.chooser != crate::TargetChooser::AbilityController
        || group.predicate
            != (crate::TargetPredicate::PermanentCharacteristics {
                required_types: vec![land],
                controller: crate::TargetControllerRelation::SourceController,
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                owner: crate::TargetOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: Vec::new(),
            })
    {
        return None;
    }
    Some(render_program(
        catalog, face, ability, program, reminder, false,
    ))
}

fn render_program(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
    reminder: bool,
    sequence_reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    if let Some(trigger) = &ability.trigger {
        if trigger.event != TriggerEventKind::ZoneChange {
            return Err(RulesTextErrorKind::InvalidProgramShape("earthbend trigger"));
        }
        if trigger.subject == TriggerSubject::Source
            && trigger.to_zone == Some(AbilityZone::Graveyard)
        {
            output.text("When ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(" dies, ");
        } else if trigger.subject == TriggerSubject::Source
            && trigger.to_zone == Some(AbilityZone::Battlefield)
        {
            output.text("When ");
            output.extend(source_subject(catalog, face, ability, false));
            output.text(" enters, ");
        } else if trigger.exclude_source
            && trigger.to_zone == Some(AbilityZone::Battlefield)
            && trigger.subject == TriggerSubject::Any
            && trigger.controller_scope == crate::TriggerControllerScope::SourceController
            && trigger
                .object_filter
                .as_ref()
                .is_some_and(|predicate| match predicate {
                    crate::TargetPredicate::PermanentSubtypes(subtypes) => {
                        subtypes.len() == 1
                            && catalog.registries.subtypes.id_for("Ally") == Some(subtypes[0])
                    }
                    _ => false,
                })
        {
            output.text("Whenever another Ally you control enters, ");
        } else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "earthbend trigger shape",
            ));
        }
    }
    let mut amounts = Vec::new();
    let mut life = None;
    // Constants are local to each instruction: a later gain-life constant may
    // reuse the same register, so decode only the prefix reaching each action.
    for (index, operation) in program.operations.iter().enumerate() {
        let mut prefix = program.clone();
        prefix.operations.truncate(index);
        match operation {
            Operation::ApplyAction {
                kind: ActionKind::Earthbend,
                inputs,
                ..
            } => {
                let [_, amount, _, ordinal] = inputs.as_slice() else {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "earthbend operands",
                    ));
                };
                let ordinal = u32::try_from(integer(&prefix, *ordinal)?)
                    .map_err(|_| RulesTextErrorKind::InvalidProgramShape("earthbend ordinal"))?;
                let companion = catalog
                    .ability_on_owner(ability.owner, ordinal)
                    .and_then(|id| catalog.ability(id))
                    .ok_or(RulesTextErrorKind::InvalidProgramShape(
                        "earthbend return definition",
                    ))?;
                if companion.trigger.as_ref().is_none_or(|trigger| {
                    trigger.zone_change_reason != crate::ZoneChangeReasonFilter::DiesOrExiled
                        || !trigger
                            .captures
                            .contains(&crate::TriggerCapture::ZoneChangeSuccessor)
                }) || !returns_tapped(catalog, companion)
                {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "earthbend return trigger",
                    ));
                }
                amounts
                    .push(u16::try_from(integer(&prefix, *amount)?).map_err(|_| {
                        RulesTextErrorKind::InvalidProgramShape("earthbend amount")
                    })?);
            }
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::LifeChange,
                inputs,
            } => {
                life = inputs
                    .get(1)
                    .map(|amount| integer(&prefix, *amount))
                    .transpose()?;
            }
            _ => {}
        }
    }
    let Some(first) = amounts.first().copied() else {
        return Err(RulesTextErrorKind::InvalidProgramShape("earthbend action"));
    };
    output.text(if ability.trigger.is_some() {
        "earthbend "
    } else {
        "Earthbend "
    });
    output.text(first.to_string());
    for amount in amounts.iter().skip(1) {
        output.text(format!(", then earthbend {amount}"));
    }
    output.text(".");
    if let Some(life) = life {
        output.text(format!(" You gain {life} life."));
    }
    if reminder {
        if sequence_reminder {
            output.text(format!(" (To earthbend {first}, target land"));
        } else {
            output.text(" (Target land");
        }
        output.text(" you control becomes a 0/0 creature with haste that's still a land. Put ");
        if first == 1 {
            output.text("a +1/+1 counter");
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: crate::NumberExpr::Constant(i64::from(first)),
                style: NumberStyle::Word,
            }));
            output.text(" +1/+1 counters");
        }
        output.text(" on it. When it dies or is exiled, return it to the battlefield tapped.)");
    }
    Ok(output.finish())
}

fn returns_tapped(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ResolveRegion {
            out: region,
            kind: vizier_rules::RegionKind::Battlefield,
            owner: None,
        },
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::ZoneMoveWithTapState,
            inputs,
            ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [subject, controller] = program.parameters.as_slice() else {
        return false;
    };
    object == subject && inputs == &[*target, *region, *controller, *tapped]
}
