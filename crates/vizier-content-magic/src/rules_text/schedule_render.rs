//! Render immediate operations, capture binding, delayed payload, and timing
//! from their typed contracts, independently of the cold mechanic alias.

use vizier_rules::{
    ActionKind, CaptureKind, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, ScheduleBoundaryKind, ValueType,
};

use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, TargetPredicate};

pub(super) fn render_source_schedule(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("source schedule resolution"))?;
    let (immediate, target, boundary) = source_schedule(program)?;
    let [target_spec] = ability.targets.as_slice() else {
        return Err(invalid("one scheduled-effect target"));
    };
    if target_spec.predicate != TargetPredicate::Any
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || target_spec.chooser != crate::TargetChooser::AbilityController
    {
        return Err(invalid("any-target immediate effects"));
    }
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .and_then(|definition| definition.programs.resolution)
        .and_then(|id| catalog.program(id))
        .ok_or(invalid("linked delayed payload"))?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    append_target_effects(&mut output, catalog, face, immediate, target)?;
    append_source_payload(&mut output, catalog, face, linked)?;
    append_boundary(&mut output, boundary);
    output.extend(activation_suffix(
        catalog,
        face,
        ability
            .activation
            .as_ref()
            .ok_or(invalid("scheduled-effect activation"))?,
    ));
    Ok(output.finish())
}

fn source_schedule(
    program: &Program,
) -> Result<(&[Operation], Register, ScheduleBoundaryKind), RulesTextErrorKind> {
    ProgramDecoder::new(program)?;
    let [target, source, ability] = program.parameters.as_slice() else {
        return Err(invalid("target, source and linked ability parameters"));
    };
    let [capture] = program.captures.as_slice() else {
        return Err(invalid("one source capture"));
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        immediate @ ..,
        Operation::AsTarget {
            out: source_target,
            input,
        },
        Operation::Capture {
            capture_tag,
            value: captured,
        },
        Operation::ConstScheduleBoundary {
            out: boundary,
            value,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid(
            "immediate effects followed by a source-bound schedule",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || target.value_type != ValueType::Target
        || source.value_type != ValueType::Object
        || ability.value_type != ValueType::Ability
        || *validated != *target
        || *input != *source
        || *captured != *source_target
        || capture.kind != CaptureKind::SourceAtCreation
        || capture.tag != *capture_tag
        || capture.value_type != ValueType::Target
        || *capture_tag != 0
        || inputs.as_slice() != [*ability, *boundary]
    {
        return Err(invalid("source capture and scheduling operands"));
    }
    Ok((immediate, *target, *value))
}

fn append_target_effects(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    operations: &[Operation],
    target: Register,
) -> Result<(), RulesTextErrorKind> {
    let (pairs, remainder) = operations.as_chunks::<2>();
    if pairs.is_empty() || !remainder.is_empty() {
        return Err(invalid("complete numeric target effects"));
    }
    for (index, pair) in pairs.iter().enumerate() {
        let [Operation::ConstInt { out: amount, value }, effect] = pair else {
            return Err(invalid("constant numeric target effect"));
        };
        let number = RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(*value),
            style: NumberStyle::Digits,
        });
        match effect {
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs.as_slice() == [target, *amount] => {
                output.extend(object_subject(catalog, face, true));
                output.text(" deals ");
                output.token(number);
                output.text(if index == 0 {
                    " damage to any target. "
                } else {
                    " damage to that target. "
                });
            }
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } if inputs.as_slice() == [target, *amount] => {
                output.text("Prevent the next ");
                output.token(number);
                output.text(if index == 0 {
                    " damage that would be dealt to any target this turn. "
                } else {
                    " damage that would be dealt to that target this turn. "
                });
            }
            _ => return Err(invalid("supported immediate target operation")),
        }
    }
    Ok(())
}

fn append_source_payload(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    program: &Program,
) -> Result<(), RulesTextErrorKind> {
    if program.kind != ProgramKind::TriggerResolution || !program.captures.is_empty() {
        return Err(invalid("linked source payload"));
    }
    match program.operations.as_slice() {
        [
            Operation::ConstBool {
                out: regeneration,
                value,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if matches!(program.parameters.as_slice(), [subject]
                if subject.value_type == ValueType::Target && inputs.as_slice() == [*subject, *regeneration]) =>
        {
            // The supported source-schedule clause permits regeneration;
            // do not silently omit a prohibition from a mutated program.
            if !value {
                return Err(invalid("regeneration-permitted scheduled destruction"));
            }
            output.text("Destroy ");
            output.extend(object_subject(catalog, face, false));
        }
        [
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: owner_inputs,
            },
            Operation::ResolveRegion {
                out: destination,
                kind: RegionKind::Hand,
                owner: Some(region_owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs,
            },
            Operation::Return,
        ] if matches!(program.parameters.as_slice(), [subject, controller]
                if subject.value_type == ValueType::Target && controller.value_type == ValueType::Player
                && owner_inputs.as_slice() == [*subject] && owner == region_owner
                && inputs.as_slice() == [*subject, *destination, *controller]) =>
        {
            output.text("Return ");
            output.extend(object_subject(catalog, face, false));
            output.text(" to its owner's hand");
        }
        _ => return Err(invalid("complete supported delayed source payload")),
    }
    ProgramDecoder::new(program)?;
    Ok(())
}

pub(super) fn append_boundary(output: &mut TokenBuilder, boundary: ScheduleBoundaryKind) {
    append_boundary_words(output, boundary);
    output.text(".");
}

pub(super) fn append_boundary_words(output: &mut TokenBuilder, boundary: ScheduleBoundaryKind) {
    output.text(" at the beginning of ");
    append_boundary_subject(output, boundary, "your");
}

pub(super) fn append_boundary_subject(
    output: &mut TokenBuilder,
    boundary: ScheduleBoundaryKind,
    controller_pronoun: &'static str,
) {
    if boundary.step == vizier_rules::ScheduleStep::Upkeep {
        match boundary.player {
            None => output.text("the next turn's upkeep"),
            Some(vizier_rules::DurationPlayer::EffectController) => {
                output.text(controller_pronoun);
                output.text(" next upkeep");
            }
            Some(vizier_rules::DurationPlayer::PermittedPlayer) => {
                output.text("that player's next upkeep");
            }
        }
        return;
    }
    if boundary.step == vizier_rules::ScheduleStep::ThatTurnEnd {
        output.text("that turn's end step");
        return;
    }
    if boundary.step == vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd {
        output.text("the end step of that player's next turn");
        return;
    }
    if boundary.step == vizier_rules::ScheduleStep::NextTurnEnd {
        output.text("the end step of ");
        output.text(controller_pronoun);
        output.text(" next turn");
        return;
    }
    output.text(match boundary.player {
        None => "the",
        Some(vizier_rules::DurationPlayer::EffectController) => controller_pronoun,
        Some(vizier_rules::DurationPlayer::PermittedPlayer) => "that player's",
    });
    output.text(" next ");
    output.text(boundary_step_name(boundary.step));
    output.text(match boundary.step {
        vizier_rules::ScheduleStep::Upkeep
        | vizier_rules::ScheduleStep::End
        | vizier_rules::ScheduleStep::ThatTurnEnd
        | vizier_rules::ScheduleStep::NextTurnEnd
        | vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd
        | vizier_rules::ScheduleStep::EndOfCombat
        | vizier_rules::ScheduleStep::ThisTurnEndOfCombat
        | vizier_rules::ScheduleStep::Draw
        | vizier_rules::ScheduleStep::Cleanup => " step",
        vizier_rules::ScheduleStep::ThisTurnMainPhase => " this turn",
    });
}

pub(super) fn boundary_step_name(step: vizier_rules::ScheduleStep) -> &'static str {
    match step {
        vizier_rules::ScheduleStep::Upkeep => "upkeep",
        vizier_rules::ScheduleStep::End
        | vizier_rules::ScheduleStep::ThatTurnEnd
        | vizier_rules::ScheduleStep::NextTurnEnd
        | vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd => "end",
        vizier_rules::ScheduleStep::EndOfCombat
        | vizier_rules::ScheduleStep::ThisTurnEndOfCombat => "end of combat",
        vizier_rules::ScheduleStep::Draw => "draw",
        vizier_rules::ScheduleStep::Cleanup => "cleanup",
        vizier_rules::ScheduleStep::ThisTurnMainPhase => "main phase",
    }
}

fn invalid(contract: &'static str) -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape(contract)
}
