use crate::{
    CounterKind, DefinitionCatalog, NumberExpr, NumberVariable, TargetChooser,
    TargetGroupDefinition, TargetPredicate,
};
use vizier_rules::{
    ActionKind, IterationAuthority, Operation, Program, ProposalKind, Register, SelectorKind,
    ValueType,
};

use super::{ObjectEffect, Recipient, invalid};
use crate::rules_text::fragments::{
    TokenBuilder, append_permanent_characteristics, number, target_phrase, validate_terms,
};
use crate::rules_text::token::{
    NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase,
};

#[derive(Clone, Copy)]
pub(super) struct Binding {
    targets: Register,
    maximum: u16,
    controller: Option<Register>,
}

impl Binding {
    pub(super) fn new(
        group: &TargetGroupDefinition,
        parameters: &[Register],
        operation: &Operation,
    ) -> Result<Self, RulesTextErrorKind> {
        let Operation::Select {
            out,
            selector: SelectorKind::LegalTargets,
            inputs,
            maximum,
        } = operation
        else {
            return Err(invalid());
        };
        let [ability] = inputs.as_slice() else {
            return Err(invalid());
        };
        let controller = match parameters {
            [only] if only == ability => None,
            [a, player] if a == ability && player.value_type == ValueType::Player => Some(*player),
            [player, a] if a == ability && player.value_type == ValueType::Player => Some(*player),
            _ => return Err(invalid()),
        };
        let expected_maximum = match group.chooser {
            TargetChooser::AbilityController => group.maximum,
            TargetChooser::AbilityControllerForEachOpponent
            | TargetChooser::AbilityControllerForEachPlayer
                if group.minimum == 0
                    && group.maximum == 1
                    && group.maximum_source_counter.is_none() =>
            {
                vizier_rules::MAXIMUM_BOUNDED_ITEMS
            }
            TargetChooser::AbilityControllerForEachOpponent
            | TargetChooser::AbilityControllerForEachPlayer
            | TargetChooser::OpponentChosenByAbilityController
            | TargetChooser::EventPlayer
            | TargetChooser::EventObjectController
            | TargetChooser::DefendingPlayer
            | TargetChooser::Random
            | TargetChooser::ControllerOfFirstTarget => return Err(invalid()),
        };
        if !group.distinct
            || (group.maximum_source_counter.is_some()
                && (group.minimum != 0 || group.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS))
            || expected_maximum != *maximum
            || ability.value_type != ValueType::Ability
            || out.value_type != ValueType::TargetSet
        {
            return Err(invalid());
        }
        Ok(Self {
            targets: *out,
            maximum: *maximum,
            controller,
        })
    }

    pub(super) fn decode(
        self,
        step: &[Operation],
    ) -> Result<(Recipient, ObjectEffect), RulesTextErrorKind> {
        if let Some(tapped) = decode_group_tap(step, self.targets, self.maximum) {
            return Ok((Recipient::Target, ObjectEffect::Tap { tapped }));
        }
        if let Some(regeneration) =
            decode_object_action(step, self.targets, self.maximum, ActionKind::DestroyObjects)
        {
            return Ok((Recipient::Target, ObjectEffect::Destroy { regeneration }));
        }
        match step {
            [
                Operation::ConstInt {
                    out: kind,
                    value: tag,
                },
                Operation::ConstInt {
                    out: count,
                    value: amount,
                },
                Operation::Simultaneous {
                    maximum,
                    operations,
                },
            ] if *maximum == self.maximum && *amount > 0 => {
                let [
                    Operation::ForEach {
                        collection,
                        item,
                        maximum,
                        authority: IterationAuthority::FiniteCollection,
                        operations,
                    },
                ] = operations.as_slice()
                else {
                    return Err(invalid());
                };
                let [
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        inputs,
                    },
                ] = operations.as_slice()
                else {
                    return Err(invalid());
                };
                if *collection != self.targets
                    || *maximum != self.maximum
                    || inputs.as_slice() != [*item, *kind, *count]
                {
                    return Err(invalid());
                }
                let kind = CounterKind::from_runtime_tag(*tag).ok_or_else(invalid)?;
                Ok((
                    Recipient::Target,
                    ObjectEffect::Counters {
                        kind,
                        amount: *amount,
                    },
                ))
            }
            [
                Operation::ConstInt { out, value },
                Operation::ProposeEvent { kind, inputs },
            ] if matches!(inputs.as_slice(), [player, count]
                if Some(*player) == self.controller && out == count) =>
            {
                let effect = match kind {
                    ProposalKind::Draw if *value > 0 => ObjectEffect::Draw { count: *value },
                    ProposalKind::LifeChange if *value != i64::MIN => {
                        ObjectEffect::LifeChange { amount: *value }
                    }
                    _ => return Err(invalid()),
                };
                Ok((Recipient::Controller, effect))
            }
            _ => Err(invalid()),
        }
    }
}

pub(in crate::rules_text) fn decode_support_counters(
    program: &Program,
    group: &TargetGroupDefinition,
) -> Result<Option<i64>, RulesTextErrorKind> {
    if group.maximum_source_counter.is_some() || group.chooser != TargetChooser::AbilityController {
        return Err(invalid());
    }
    let [selection, effects @ .., Operation::Return] = program.operations.as_slice() else {
        return Err(invalid());
    };
    let binding = Binding::new(group, &program.parameters, selection)?;
    let (placement, tail) = effects.split_at_checked(3).ok_or_else(invalid)?;
    if !matches!(
        binding.decode(placement)?,
        (
            Recipient::Target,
            ObjectEffect::Counters {
                kind: CounterKind::PlusOnePlusOne,
                amount: 1
            }
        )
    ) {
        return Err(invalid());
    }
    if tail.is_empty() {
        return binding
            .controller
            .is_none()
            .then_some(None)
            .ok_or_else(invalid);
    }
    match binding.decode(tail)? {
        (Recipient::Controller, ObjectEffect::Draw { count }) => Ok(Some(count)),
        _ => Err(invalid()),
    }
}

pub(in crate::rules_text) fn decode_group_tap(
    operations: &[Operation],
    target_set: Register,
    maximum_bound: u16,
) -> Option<bool> {
    decode_object_action(
        operations,
        target_set,
        maximum_bound,
        ActionKind::SetObjectTapped,
    )
}

fn decode_object_action(
    operations: &[Operation],
    target_set: Register,
    maximum_bound: u16,
    action: ActionKind,
) -> Option<bool> {
    match operations {
        [
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsFromTargets,
                inputs: selection,
                maximum,
            },
            Operation::ConstBool { out: state, value },
            Operation::ApplyAction {
                kind,
                inputs,
                continuation_slot: None,
                item_bound,
            },
        ] if *kind == action
            && [*maximum, *item_bound] == [maximum_bound; 2]
            && selection.as_slice() == [target_set]
            && inputs.as_slice() == [*objects, *state] =>
        {
            Some(*value)
        }
        _ => None,
    }
}

pub(in crate::rules_text) fn group_phrase(
    catalog: &DefinitionCatalog,
    group: &TargetGroupDefinition,
    chosen_x: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut out = TokenBuilder::default();
    let maximum = i64::from(group.maximum);
    match (chosen_x, group.minimum, group.maximum) {
        (true, _, _) => {
            if group.maximum_source_counter.is_some() {
                out.text("up to ");
            }
            out.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Variable(NumberVariable::ChosenX),
                style: NumberStyle::Digits,
            }));
            out.text(" ");
        }
        (false, 1, 1) => {}
        (false, 0, _) => {
            out.text("up to ");
            out.token(number(maximum, NumberStyle::Word));
            out.text(" ");
        }
        (false, minimum, _) => {
            if minimum < group.maximum {
                out.token(number(i64::from(minimum), NumberStyle::Word));
                out.text(if minimum + 1 == group.maximum {
                    " or "
                } else {
                    " to "
                });
            }
            out.token(number(maximum, NumberStyle::Word));
            out.text(" ");
        }
    }
    out.text("target ");
    if group.maximum == 1 {
        out.extend(target_phrase(catalog, group)?);
    } else {
        append_plural(catalog, &mut out, &group.predicate)?;
    }
    if crate::opponent_target_groups::per_player(group.chooser) {
        out.text(" that player controls");
    }
    validate_terms(catalog, out.as_slice())?;
    Ok(out.finish())
}

fn append_plural(
    catalog: &DefinitionCatalog,
    out: &mut TokenBuilder,
    predicate: &TargetPredicate,
) -> Result<(), RulesTextErrorKind> {
    let (types, suffix) = match predicate {
        TargetPredicate::Permanent => {
            out.text("permanents");
            return Ok(());
        }
        TargetPredicate::SnowLand => {
            out.text("snow lands");
            return Ok(());
        }
        TargetPredicate::PermanentCharacteristics { .. } => {
            append_permanent_characteristics(catalog, out, predicate, true);
            return Ok(());
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            for (index, subtype) in subtypes.iter().enumerate() {
                if index > 0 {
                    out.text(" and/or ");
                }
                out.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
                out.text("s");
            }
            return Ok(());
        }
        TargetPredicate::CreatureOrPlaneswalker => {
            out.text("creatures and/or planeswalkers");
            return Ok(());
        }
        TargetPredicate::PermanentTypes(types) => (types, ""),
        TargetPredicate::OpponentPermanentTypes(types) => (types, " an opponent controls"),
        TargetPredicate::SourceControllerPermanentTypes(types) => (types, " you control"),
        _ => return Err(invalid()),
    };
    for (index, kind) in types.iter().enumerate() {
        if index > 0 {
            out.text(" and/or ");
        }
        out.token(RulesTextToken::CardType(*kind, TermCase::Lowercase));
        out.text("s");
    }
    out.text(suffix);
    Ok(())
}
