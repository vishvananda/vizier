//! Read the step and each ordered player effect from their executable contracts.

use super::{
    decode::ProgramDecoder,
    decode_support::decode_mana_kind,
    fragments::TokenBuilder,
    token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, ManaSymbol, NumberExpr,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CaptureKind, CaptureSpec, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    Register, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let step = trigger.step.ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.captures.is_empty()
        || trigger.exclude_source
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let controller_scope = trigger.controller_scope;
    let mut output = TokenBuilder::default();
    append_boundary(&mut output, step, controller_scope)?;

    let (roles, operations) = player_roles(program)?;
    let mut remaining = operations
        .strip_suffix(&[Operation::Return])
        .ok_or_else(invalid)?;
    if remaining.is_empty() {
        return Err(invalid());
    }
    let group_controller = if controller_scope == TriggerControllerScope::SourceController {
        roles.controller.or(roles.active)
    } else {
        roles.controller
    };
    if program.kind != ProgramKind::TriggerResolution
        && !(program.kind == ProgramKind::Resolution
            && super::group_life_loss_render::decode_group_loss_prefix(remaining, group_controller)
                .is_ok_and(|(_, _, rest)| rest.is_empty()))
    {
        return Err(invalid());
    }
    let decoder = ProgramDecoder::new(program)?;
    let mut first = true;
    while !remaining.is_empty() {
        if !first {
            output.text(" Then ");
        }
        if let Ok((subject, amount, rest)) =
            super::group_life_loss_render::decode_group_loss_prefix(remaining, group_controller)
        {
            output.text(format!("each {subject} loses {amount} life"));
            remaining = rest;
        } else {
            let (player, event, rest) = next_event(remaining, &decoder).ok_or_else(invalid)?;
            let controller = match (
                roles.controller == Some(player),
                roles.active == Some(player),
            ) {
                (true, false) => true,
                (false, true) => controller_scope == TriggerControllerScope::SourceController,
                _ => return Err(invalid()),
            };
            event.append(&mut output, step, controller, catalog, face)?;
            remaining = rest;
        }
        output.text(".");
        first = false;
    }
    Ok(output.finish())
}

fn append_boundary(
    output: &mut TokenBuilder,
    step: TriggerStep,
    scope: TriggerControllerScope,
) -> Result<(), RulesTextErrorKind> {
    let subject = match scope {
        TriggerControllerScope::SourceController => "your",
        TriggerControllerScope::Any => "each player's",
        TriggerControllerScope::OpponentOfSourceController => "each opponent's",
        TriggerControllerScope::AttachedController | TriggerControllerScope::ChosenPlayer => {
            return Err(invalid());
        }
    };
    match step {
        TriggerStep::BeginningOfCombat if scope == TriggerControllerScope::SourceController => {
            output.text("At the beginning of combat on your turn, ");
        }
        TriggerStep::BeginningOfCombat => {
            output.text(format!("At the beginning of combat on {subject} turn, "));
        }
        TriggerStep::EndOfCombat if scope == TriggerControllerScope::Any => {
            output.text("At end of combat, ");
        }
        TriggerStep::EndOfCombat => {
            output.text(format!("At end of combat on {subject} turn, "));
        }
        TriggerStep::Upkeep if scope == TriggerControllerScope::Any => {
            output.text("At the beginning of each upkeep, ");
        }
        TriggerStep::PostcombatMainPhase if scope == TriggerControllerScope::SourceController => {
            output.text("At the beginning of each of your postcombat main phases, ");
        }
        TriggerStep::PostcombatMainPhase if scope == TriggerControllerScope::Any => {
            output.text("At the beginning of each postcombat main phase, ");
        }
        TriggerStep::End if scope == TriggerControllerScope::Any => {
            output.text("At the beginning of each end step, ");
        }
        step => {
            let phase = match step {
                TriggerStep::Upkeep => "upkeep",
                TriggerStep::Draw => "draw step",
                TriggerStep::FirstMainPhase => "first main phase",
                TriggerStep::SecondMainPhase => "second main phase",
                TriggerStep::PostcombatMainPhase => "postcombat main phase",
                TriggerStep::MainPhase => "main phase",
                TriggerStep::End => "end step",
                TriggerStep::BeginningOfCombat
                | TriggerStep::EndOfCombat
                | TriggerStep::DeclareBlockers
                | TriggerStep::Cleanup => return Err(invalid()),
            };
            output.text(format!("At the beginning of {subject} {phase}, "));
        }
    }
    Ok(())
}

struct PlayerRoles {
    controller: Option<Register>,
    active: Option<Register>,
}

fn player_roles(program: &Program) -> Result<(PlayerRoles, &[Operation]), RulesTextErrorKind> {
    match (
        program.captures.as_slice(),
        program.parameters.as_slice(),
        program.operations.as_slice(),
    ) {
        (
            [
                CaptureSpec {
                    tag,
                    kind: CaptureKind::ControllerAtCreation,
                    value_type: ValueType::Player,
                },
            ],
            [controller, active @ ..],
            [Operation::Capture { capture_tag, value }, rest @ ..],
        ) if tag == capture_tag
            && value == controller
            && controller.value_type == ValueType::Player
            && active.len() <= 1
            && active
                .iter()
                .all(|player| player.value_type == ValueType::Player && player != controller) =>
        {
            Ok((
                PlayerRoles {
                    controller: Some(*controller),
                    active: active.first().copied(),
                },
                rest,
            ))
        }
        ([], [active], operations) if active.value_type == ValueType::Player => Ok((
            PlayerRoles {
                controller: None,
                active: Some(*active),
            },
            operations,
        )),
        _ => Err(invalid()),
    }
}

enum PlayerEvent {
    Draw(i64),
    LifeChange(i64),
    AddMana(crate::ManaKind, i64),
    AddManaPerSourceCounter(crate::ManaKind, crate::CounterKind),
}

impl PlayerEvent {
    fn append(
        self,
        output: &mut TokenBuilder,
        step: TriggerStep,
        controller: bool,
        catalog: &DefinitionCatalog,
        face: AbilitySource<'_>,
    ) -> Result<(), RulesTextErrorKind> {
        match self {
            Self::Draw(count) => {
                output.text(if controller {
                    "draw "
                } else {
                    "that player draws "
                });
                if count == 1 {
                    output.text(if step == TriggerStep::Draw {
                        "an additional card"
                    } else {
                        "a card"
                    });
                } else {
                    output.token(RulesTextToken::Number(NumberToken {
                        expression: NumberExpr::Constant(count),
                        style: NumberStyle::Word,
                    }));
                    output.text(if step == TriggerStep::Draw {
                        " additional cards"
                    } else {
                        " cards"
                    });
                }
            }
            Self::LifeChange(amount) => {
                output.text(if controller { "you " } else { "that player " });
                output.text(match (amount < 0, controller) {
                    (true, true) => "lose ",
                    (true, false) => "loses ",
                    (false, true) => "gain ",
                    (false, false) => "gains ",
                });
                output.token(RulesTextToken::Number(NumberToken {
                    expression: NumberExpr::Constant(amount.checked_abs().ok_or_else(invalid)?),
                    style: NumberStyle::Digits,
                }));
                output.text(" life");
            }
            Self::AddMana(kind, amount) => {
                output.text(if controller {
                    "add "
                } else {
                    "that player adds "
                });
                for _ in 0..amount {
                    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
                }
            }
            Self::AddManaPerSourceCounter(kind, counter) => {
                output.text(if controller {
                    "add "
                } else {
                    "that player adds "
                });
                super::mana_render::append_mana_per_source_counter(
                    output, catalog, face, kind, counter,
                );
            }
        }
        Ok(())
    }
}

fn next_event<'a>(
    operations: &'a [Operation],
    decoder: &ProgramDecoder<'_>,
) -> Option<(Register, PlayerEvent, &'a [Operation])> {
    match operations {
        [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent { kind, inputs },
            rest @ ..,
        ] => {
            let [player, amount] = inputs.as_slice() else {
                return None;
            };
            if amount != out {
                return None;
            }
            let event = match kind {
                ProposalKind::Draw if *value > 0 => PlayerEvent::Draw(*value),
                ProposalKind::LifeChange => PlayerEvent::LifeChange(*value),
                _ => return None,
            };
            Some((*player, event, rest))
        }
        [
            Operation::ConstInt { out: kind, .. },
            Operation::ConstInt { out: amount, value },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            rest @ ..,
        ] => {
            let [player, resource, count] = inputs.as_slice() else {
                return None;
            };
            if resource != kind
                || count != amount
                || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(value)
            {
                return None;
            }
            let mana = decode_mana_kind(decoder.integer(*kind).ok()?).ok()?;
            Some((*player, PlayerEvent::AddMana(mana, *value), rest))
        }
        [
            Operation::ConstInt {
                out: counter_kind,
                value: tag,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ResolvingSourceCounterCount,
                inputs: query_inputs,
            },
            Operation::ConstInt {
                out: kind,
                value: color,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            rest @ ..,
        ] => {
            let [player, resource, count] = inputs.as_slice() else {
                return None;
            };
            if query_inputs.as_slice() != [*counter_kind] || resource != kind || count != amount {
                return None;
            }
            let mana = decode_mana_kind(*color).ok()?;
            let counter = crate::CounterKind::from_runtime_tag(*tag)?;
            Some((
                *player,
                PlayerEvent::AddManaPerSourceCounter(mana, counter),
                rest,
            ))
        }
        _ => None,
    }
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("ordered player effects at a turn boundary")
}
