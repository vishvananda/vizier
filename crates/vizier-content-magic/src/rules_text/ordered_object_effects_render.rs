use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, CounterKind, DefinitionCatalog,
    TargetGroupDefinition,
};
use vizier_rules::{ActionKind, Operation, Program, ProposalKind, Register, ValueType};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_spell_additional_costs,
    counter_indefinite_article, number, source_subject, target_phrase,
};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};

#[path = "ordered_object_effects_group.rs"]
mod group;
pub(super) use group::{decode_group_tap, decode_support_counters, group_phrase};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_sequence(catalog, face, ability, true)
}

pub(super) fn render_mode(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_sequence(catalog, face, ability, false)
}

fn render_sequence(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    include_prefix: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = resolution_program(catalog, ability)?;
    let (registers, effects) = operands(program, &ability.targets)?;
    let mut out = TokenBuilder::default();
    let entry = include_prefix && render_prefix(&mut out, catalog, face, ability, program)?;
    let mut instructions = effects.split_inclusive(effect_boundary).peekable();
    let first = instructions.next().ok_or_else(invalid)?;
    if registers.group.is_none() {
        instructions.peek().ok_or_else(invalid)?;
    }

    let mut previous = None;
    let mut continuing_sentence = false;
    let mut seen_group = false;
    let per_opponent = ability
        .targets
        .first()
        .is_some_and(|group| crate::opponent_target_groups::per_player(group.chooser));
    let each_player = ability
        .targets
        .first()
        .is_some_and(|group| group.chooser == crate::TargetChooser::AbilityControllerForEachPlayer);
    for instruction in std::iter::once(first).chain(instructions) {
        let (recipient, effect) = if let Some(group) = registers.group {
            group.decode(instruction)?
        } else {
            decode_effect(instruction, &registers)?
        };
        let mut bound_counter = None;
        let first_opponent_group = per_opponent && recipient == Recipient::Target && !seen_group;
        let subject = match recipient {
            Recipient::Controller => Subject::Controller,
            Recipient::Target if registers.group.is_some() => {
                let target = &ability.targets[0];
                let plural = target.maximum > 1;
                if seen_group {
                    Subject::GroupPronoun {
                        plural: plural || per_opponent,
                    }
                } else {
                    seen_group = true;
                    bound_counter = target.maximum_source_counter;
                    let chosen_x = bound_counter.is_some()
                        || ability
                            .traits
                            .contains(&crate::AbilityTrait::TargetsEqualChosenX);
                    Subject::Group {
                        phrase: group_phrase(catalog, target, chosen_x)?,
                        plural,
                    }
                }
            }
            _ if previous == Some(recipient) => Subject::Pronoun,
            Recipient::Source => Subject::Source(source_subject(catalog, face, ability, false)),
            Recipient::Target => Subject::Target(target_phrase(catalog, &ability.targets[0])?),
        };
        let mut capitalized = match (
            previous,
            continuing_sentence,
            registers.announced.is_some() || registers.group.is_some(),
        ) {
            (None, _, _) => !include_prefix || ability.kind != AbilityKind::Triggered,
            (Some(_), true, _) => {
                out.text(" and ");
                false
            }
            (Some(_), false, _) if matches!(effect, ObjectEffect::LifeChange { .. }) => {
                out.text(" ");
                true
            }
            (Some(_), false, true) => {
                out.text(" Then ");
                false
            }
            (Some(_), false, false) => {
                out.text(" ");
                true
            }
        };
        if first_opponent_group {
            out.text(match (capitalized, each_player) {
                (true, true) => "For each player, ",
                (true, false) => "For each opponent, ",
                (false, true) => "for each player, ",
                (false, false) => "for each opponent, ",
            });
            capitalized = false;
        }
        append_effect(&mut out, effect, subject, capitalized);
        if let Some(counter) = bound_counter {
            out.text(", where X is the number of ");
            out.token(RulesTextToken::Counter(counter));
            out.text("s on ");
            out.extend(super::fragments::object_subject(catalog, face, false));
        }
        let prohibits_regeneration = matches!(
            effect,
            ObjectEffect::Destroy {
                regeneration: false
            }
        );
        continuing_sentence = entry && !prohibits_regeneration;
        if !continuing_sentence {
            out.text(".");
            if prohibits_regeneration {
                if registers.group.is_some() && (per_opponent || ability.targets[0].maximum > 1) {
                    out.text(" They can't be regenerated.");
                } else {
                    out.text(" It can't be regenerated.");
                }
            }
        }
        previous = Some(recipient);
    }
    if continuing_sentence {
        out.text(".");
    }
    if let Some(activation) = &ability.activation {
        out.extend(activation_suffix(catalog, face, activation));
    }
    Ok(out.finish())
}

fn render_prefix(
    out: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Result<bool, RulesTextErrorKind> {
    match ability.kind {
        AbilityKind::Activated => out.extend(ability_activation_prefix(catalog, face, ability)?),
        AbilityKind::Spell => append_spell_additional_costs(catalog, out, ability)?,
        AbilityKind::Triggered => {
            let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
            let context = append_simple_trigger_prefix(out, catalog, face, ability, trigger)?;
            out.text(", ");
            match context {
                SimpleTriggerContext::SourceEnters
                    if crate::source_zone_trigger_contract::valid(
                        catalog,
                        ability,
                        true,
                        program,
                        ability.targets.len(),
                    ) =>
                {
                    return Ok(true);
                }
                SimpleTriggerContext::SourceAttacks => {}
                _ => return Err(invalid()),
            }
        }
        AbilityKind::Static => return Err(invalid()),
    }
    Ok(false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recipient {
    Source,
    Target,
    Controller,
}

struct Recipients {
    announced: Option<Register>,
    source: Option<Register>,
    group: Option<group::Binding>,
}

#[derive(Clone, Copy)]
enum ObjectEffect {
    Tap { tapped: bool },
    Counters { kind: CounterKind, amount: i64 },
    Destroy { regeneration: bool },
    Draw { count: i64 },
    LifeChange { amount: i64 },
}

fn operands<'a>(
    program: &'a Program,
    groups: &[TargetGroupDefinition],
) -> Result<(Recipients, &'a [Operation]), RulesTextErrorKind> {
    let [effects @ .., Operation::Return] = program.operations.as_slice() else {
        return Err(invalid());
    };
    if !program.captures.is_empty() {
        return Err(invalid());
    }
    match (groups, program.parameters.as_slice(), effects) {
        ([], [source], _) if source.value_type == ValueType::Target => Ok((
            Recipients {
                announced: None,
                source: Some(*source),
                group: None,
            },
            effects,
        )),
        (
            [group],
            parameters,
            [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                rest @ ..,
            ],
        ) if group.minimum == 1
            && group.maximum == 1
            && group.distinct
            && target.value_type == ValueType::Target
            && parameters.contains(target) =>
        {
            let other = match parameters {
                [_] => None,
                [left, right] => Some(if left == target { *right } else { *left }),
                _ => return Err(invalid()),
            };
            if other.is_some_and(|value| value.value_type != ValueType::Object) {
                return Err(invalid());
            }
            Ok((
                Recipients {
                    announced: Some(*target),
                    source: other,
                    group: None,
                },
                rest,
            ))
        }
        ([group], parameters, [selection @ Operation::Select { .. }, rest @ ..]) => Ok((
            Recipients {
                announced: None,
                source: None,
                group: Some(group::Binding::new(group, parameters, selection)?),
            },
            rest,
        )),
        _ => Err(invalid()),
    }
}

fn decode_effect(
    step: &[Operation],
    registers: &Recipients,
) -> Result<(Recipient, ObjectEffect), RulesTextErrorKind> {
    let (source, step) = match step {
        [Operation::AsTarget { out, input }, rest @ ..]
            if registers.source == Some(*input) && input.value_type == ValueType::Object =>
        {
            (Some(*out), rest)
        }
        _ => (
            registers
                .source
                .filter(|p| p.value_type == ValueType::Target),
            step,
        ),
    };
    let (live_source, step) = match step {
        [
            Operation::ValidateTarget {
                target,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            rest @ ..,
        ] if source == Some(*target) => (true, rest),
        _ => (false, step),
    };
    let (target, effect) = match step {
        [
            Operation::ConstBool {
                out: operand,
                value,
            },
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] => {
            let effect = match kind {
                ActionKind::SetObjectTapped => ObjectEffect::Tap { tapped: *value },
                ActionKind::DestroyObject => ObjectEffect::Destroy {
                    regeneration: *value,
                },
                _ => return Err(invalid()),
            };
            (bool_recipient(inputs, *operand)?, effect)
        }
        [
            Operation::ConstBool {
                out: operand,
                value,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::TapState,
                inputs,
            },
        ] => (
            bool_recipient(inputs, *operand)?,
            ObjectEffect::Tap { tapped: *value },
        ),
        [
            Operation::ConstInt {
                out: left,
                value: a,
            },
            Operation::ConstInt {
                out: right,
                value: b,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs,
            },
        ] => {
            let [target, kind, amount] = inputs.as_slice() else {
                return Err(invalid());
            };
            let (tag, amount) = if (kind, amount) == (left, right) {
                (*a, *b)
            } else if (kind, amount) == (right, left) {
                (*b, *a)
            } else {
                return Err(invalid());
            };
            let kind = CounterKind::from_runtime_tag(tag).ok_or_else(invalid)?;
            if amount <= 0 {
                return Err(invalid());
            }
            (*target, ObjectEffect::Counters { kind, amount })
        }
        _ => return Err(invalid()),
    };
    if Some(target) == registers.announced && !live_source {
        return Ok((Recipient::Target, effect));
    }
    if Some(target) == source
        && matches!(
            (effect, live_source),
            (ObjectEffect::Tap { .. }, true) | (ObjectEffect::Counters { .. }, false)
        )
    {
        return Ok((Recipient::Source, effect));
    }
    Err(invalid())
}

fn bool_recipient(inputs: &[Register], operand: Register) -> Result<Register, RulesTextErrorKind> {
    match inputs {
        [target, state] if *state == operand => Ok(*target),
        _ => Err(invalid()),
    }
}

enum Subject {
    Pronoun,
    Source(Vec<RulesTextToken>),
    Target(Vec<RulesTextToken>),
    Group {
        phrase: Vec<RulesTextToken>,
        plural: bool,
    },
    GroupPronoun {
        plural: bool,
    },
    Controller,
}

fn append_effect(
    out: &mut TokenBuilder,
    effect: ObjectEffect,
    subject: Subject,
    capitalized: bool,
) {
    match effect {
        ObjectEffect::Tap { tapped } => out.text(match (capitalized, tapped) {
            (true, true) => "Tap ",
            (true, false) => "Untap ",
            (false, true) => "tap ",
            (false, false) => "untap ",
        }),
        ObjectEffect::Counters { kind, amount } => {
            out.text(if capitalized { "Put " } else { "put " });
            append_counter_count(out, kind, amount);
            out.text(" on ");
        }
        ObjectEffect::Destroy { .. } => {
            out.text(if capitalized { "Destroy " } else { "destroy " });
        }
        ObjectEffect::Draw { count } => {
            out.text(if capitalized { "Draw " } else { "draw " });
            if count == 1 {
                out.text("a card");
            } else {
                out.token(number(count, NumberStyle::Word));
                out.text(" cards");
            }
        }
        ObjectEffect::LifeChange { amount } => {
            out.text(if capitalized { "You " } else { "you " });
            out.text(if amount < 0 { "lose " } else { "gain " });
            out.token(number(amount.abs(), NumberStyle::Digits));
            out.text(" life");
        }
    }
    let counters = matches!(effect, ObjectEffect::Counters { .. });
    match subject {
        Subject::Source(tokens) => out.extend(tokens),
        Subject::Target(tokens) => {
            out.text("target ");
            out.extend(tokens);
        }
        Subject::Group { phrase, plural } => {
            if counters && plural {
                out.text("each of ");
            }
            out.extend(phrase);
        }
        Subject::GroupPronoun { plural: true } if counters => out.text("each of them"),
        Subject::GroupPronoun { plural: true } => out.text("them"),
        Subject::Pronoun | Subject::GroupPronoun { plural: false } => out.text("it"),
        Subject::Controller => {}
    }
}

fn effect_boundary(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ApplyAction { .. }
            | Operation::ProposeEvent { .. }
            | Operation::Simultaneous { .. }
    )
}

fn append_counter_count(out: &mut TokenBuilder, kind: CounterKind, amount: i64) {
    if amount == 1 {
        out.text(counter_indefinite_article(kind));
        out.token(RulesTextToken::Counter(kind));
    } else {
        out.token(number(amount, NumberStyle::Word));
        out.text(" ");
        out.token(RulesTextToken::Counter(kind));
        out.text("s");
    }
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("ordered object effects")
}
