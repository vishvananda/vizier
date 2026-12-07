use std::collections::BTreeMap;

use vizier_rules::{
    ActionKind, CapturedRuleKind, CombatMembershipKind, DurationKind, ObjectRelationKind,
    Operation, Register, SelectorKind, ValueType,
};

use crate::{AbilitySource, DefinitionCatalog};

use super::decode::append_duration_words;
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};

#[derive(Clone)]
enum Value {
    Source,
    SourceTarget,
    SourceSet,
    Rule(CapturedRuleKind),
    Membership(CombatMembershipKind),
    Bool(bool),
    Integer(i64),
    Duration(DurationKind),
    CombatOpponents { sole_blocker: bool },
}

pub(super) fn render_combat_branch(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    parameters: &[Register],
    operations: &[Operation],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let sources = parameters
        .iter()
        .filter(|register| register.value_type == ValueType::Object)
        .copied()
        .collect::<Vec<_>>();
    let [source] = sources.as_slice() else {
        return Err(invalid());
    };
    let mut values = BTreeMap::from([(*source, Value::Source)]);
    let mut output = TokenBuilder::default();
    let mut actions = 0;
    for operation in operations {
        if let Operation::ApplyAction {
            kind,
            inputs,
            continuation_slot: None,
            item_bound,
        } = operation
        {
            let operands = inputs
                .iter()
                .map(|input| values.get(input).ok_or_else(invalid))
                .collect::<Result<Vec<_>, _>>()?;
            let new_sentence = actions != 0
                && matches!(
                    operands.first(),
                    Some(Value::Membership(CombatMembershipKind::BecomeUnblocked))
                );
            let clause = render_action(catalog, face, *kind, &operands, *item_bound, new_sentence)?;
            if actions != 0 {
                output.text(if new_sentence { ". " } else { " and " });
            }
            output.extend(clause);
            actions += 1;
        } else {
            let (out, value) = decode_value(operation, &values)?;
            if values.insert(out, value).is_some() {
                return Err(invalid());
            }
        }
    }
    if actions == 0 {
        return Err(invalid());
    }
    output.text(".");
    Ok(output.finish())
}

fn decode_value(
    operation: &Operation,
    values: &BTreeMap<Register, Value>,
) -> Result<(Register, Value), RulesTextErrorKind> {
    let decoded = match operation {
        Operation::ConstBool { out, value } => (*out, Value::Bool(*value)),
        Operation::ConstInt { out, value } => (*out, Value::Integer(*value)),
        Operation::ConstDuration { out, value } => (*out, Value::Duration(value.clone())),
        Operation::ConstCapturedRule { out, value } => (*out, Value::Rule(*value)),
        Operation::ConstCombatMembership { out, value } => (*out, Value::Membership(*value)),
        Operation::AsObjectSet { out, input }
            if matches!(values.get(input), Some(Value::Source)) =>
        {
            (*out, Value::SourceSet)
        }
        Operation::AsTarget { out, input } if matches!(values.get(input), Some(Value::Source)) => {
            (*out, Value::SourceTarget)
        }
        Operation::Select {
            out,
            selector,
            inputs,
            maximum: 1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        } => {
            let operands = inputs
                .iter()
                .map(|input| values.get(input))
                .collect::<Vec<_>>();
            let sole_blocker = match (*selector, operands.as_slice()) {
                (
                    SelectorKind::RelatedObjectsOfObject,
                    [Some(Value::Source), Some(Value::Integer(tag))],
                ) if ObjectRelationKind::from_runtime_tag(*tag)
                    == Some(ObjectRelationKind::CombatOpponent) =>
                {
                    false
                }
                (
                    SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
                    [Some(Value::CombatOpponents { .. }), Some(Value::Source)],
                ) => true,
                _ => return Err(invalid()),
            };
            (*out, Value::CombatOpponents { sole_blocker })
        }
        _ => return Err(invalid()),
    };
    Ok(decoded)
}

fn render_action(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    kind: ActionKind,
    operands: &[&Value],
    bound: u16,
    sentence_initial: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match (kind, operands, bound) {
        (
            ActionKind::ChangeCombatMembership,
            [
                Value::Membership(CombatMembershipKind::Remove),
                Value::SourceSet,
            ],
            1,
        ) => {
            output.text("remove ");
            output.extend(object_subject(catalog, face, false));
            output.text(" from combat");
        }
        (ActionKind::SetObjectTapped, [Value::SourceTarget, Value::Bool(tapped)], 1) => {
            output.text(if *tapped { "tap it" } else { "untap it" });
        }
        (
            ActionKind::CreateRuleEffect,
            [
                Value::Rule(CapturedRuleKind::CantBlock),
                Value::SourceTarget,
                Value::Duration(duration),
            ],
            1,
        ) => {
            output.text("it can't block");
            if *duration == DurationKind::UntilEndOfTurn {
                output.text(" this turn");
            } else {
                output.text(" ");
                append_duration_words(&mut output, duration, false)?;
            }
        }
        (
            ActionKind::ChangeCombatMembership,
            [
                Value::Membership(CombatMembershipKind::BecomeUnblocked),
                Value::CombatOpponents { sole_blocker },
            ],
            1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ) => {
            output.text(if sentence_initial {
                "Creatures it was blocking"
            } else {
                "creatures it was blocking"
            });
            if *sole_blocker {
                output.text(" that had become blocked by only ");
                output.extend(object_subject(catalog, face, false));
                output.text(" this combat");
            }
            output.text(" become unblocked");
        }
        (
            ActionKind::ChangeCombatMembership,
            [
                Value::Membership(CombatMembershipKind::BecomeUnblocked),
                Value::SourceSet,
            ],
            1,
        ) => {
            output.extend(object_subject(catalog, face, sentence_initial));
            output.text(" becomes unblocked");
        }
        (
            ActionKind::ChangeCombatMembership,
            [
                Value::Membership(CombatMembershipKind::Remove),
                Value::CombatOpponents { sole_blocker },
            ],
            1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        ) => {
            output.text("remove creatures it was blocking");
            if *sole_blocker {
                output.text(" that had become blocked by only ");
                output.extend(object_subject(catalog, face, false));
                output.text(" this combat");
            }
            output.text(" from combat");
        }
        _ => return Err(invalid()),
    }
    Ok(output.finish())
}

const fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("typed ordered combat branch")
}
