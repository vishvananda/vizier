//! Decode uniform counter proposals over a finite, untargeted battlefield set.
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::trigger_render::{SimpleTriggerContext, append_simple_trigger_prefix};
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, GrantedKeyword, NumberExpr,
};
use vizier_rules::{
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, Register, SelectorKind,
    ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !ability.targets.is_empty() {
        return render_targeted(catalog, face, ability);
    }
    render_fixed(catalog, face, ability, false)
}

pub(super) fn render_step(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    render_fixed(catalog, face, ability, true)
}

fn render_fixed(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    step: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("uniform object set counters");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [controller, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let mut operations = program.operations.as_slice();
    let (selection, objects) = if step {
        super::object_set_decode::step_counter_selection(&mut operations, *controller, *source)
    } else {
        super::object_set_decode::selection_with_source(
            &mut operations,
            Some(*controller),
            Some(*source),
        )
    }
    .ok_or_else(invalid)?;
    let FixedPlacement {
        kind,
        amount,
        simultaneous,
        required_keyword,
    } = fixed_placement(operations, objects).ok_or_else(invalid)?;
    let subtype_only =
        step && selection.types.is_empty() && matches!(selection.subtypes.as_slice(), [(_, true)]);
    if selection.excluded_source.is_some() && !simultaneous
        || !subtype_only && (selection.types.len() != 1 || !selection.subtypes.is_empty())
        || step && !simultaneous
        || selection.nontoken
        || selection.tapped.is_some()
        || selection.expansion.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if step {
        super::fixed_step_counter_render::append_prefix(&mut output, catalog, face, ability)?;
        output.text("put ");
    } else if simultaneous {
        if let Some(trigger) = &ability.trigger {
            if append_simple_trigger_prefix(&mut output, catalog, face, ability, trigger)?
                != SimpleTriggerContext::SourceEnters
            {
                return Err(invalid());
            }
            output.text(", put ");
        } else if ability.activation.is_some() {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("Put ");
        } else {
            return Err(invalid());
        }
    } else {
        output.text("Put ");
    }
    if amount == 1 {
        output.text("a ");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(amount),
            style: NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(kind));
    if amount != 1 {
        output.text("s");
    }
    output.text(" on each ");
    if selection.excluded_source.is_some() {
        output.text("other ");
    }
    if let Some(color) = selection.color {
        if selection.color_negated {
            output.text("non");
        }
        output.text(super::vocabulary::color_name(color));
        output.text(" ");
    }
    if subtype_only {
        let subtype = catalog
            .registries
            .subtypes
            .id_for(&selection.subtypes[0].0)
            .ok_or_else(invalid)?;
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    } else {
        output.text(selection.types[0].oracle_name().to_ascii_lowercase());
    }
    if selection.controlled() {
        output.text(" you control");
    } else if selection.opponents() {
        output.text(" each opponent controls");
    }
    if let Some(keyword) = required_keyword {
        output.text(" with ");
        output.token(RulesTextToken::Keyword(
            super::modal_render::keyword_id(catalog, keyword)?,
            TermCase::Lowercase,
        ));
    }
    output.text(".");
    if simultaneous && let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

struct FixedPlacement {
    kind: CounterKind,
    amount: i64,
    simultaneous: bool,
    required_keyword: Option<GrantedKeyword>,
}

fn fixed_placement(operations: &[Operation], objects: Register) -> Option<FixedPlacement> {
    let [placement, Operation::Return] = operations else {
        return None;
    };
    let (constants, iterate, objects, required_keyword) = match placement {
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations,
        } => {
            let (iterate, setup) = operations.split_last()?;
            match setup {
                [
                    constants @ ..,
                    Operation::ConstInt {
                        out: keyword,
                        value: tag,
                    },
                    Operation::Select {
                        out: selected,
                        selector: SelectorKind::ObjectsInSetWithKeyword,
                        inputs,
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                    },
                ] => {
                    if keyword.value_type != ValueType::Int
                        || selected.value_type != ValueType::ObjectSet
                        || inputs.as_slice() != [objects, *keyword]
                    {
                        return None;
                    }
                    (
                        Some(constants),
                        iterate,
                        *selected,
                        Some(GrantedKeyword::from_runtime_tag(*tag)?),
                    )
                }
                constants => (Some(constants), iterate, objects, None),
            }
        }
        _ => (None, placement, objects, None),
    };
    let Operation::ForEach {
        collection,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    } = iterate
    else {
        return None;
    };
    let simultaneous = constants.is_some();
    let (constants, proposal) = if let Some(constants) = constants {
        (constants, operations.as_slice())
    } else {
        operations.split_at_checked(2)?
    };
    let [
        Operation::ConstInt {
            out: counter,
            value: tag,
        },
        Operation::ConstInt { out: amount, value },
    ] = constants
    else {
        return None;
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
    ] = proposal
    else {
        return None;
    };
    if *value <= 0
        || counter.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || *collection != objects
        || input != item
        || item.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || inputs.as_slice() != [*target, *counter, *amount]
    {
        return None;
    }
    Some(FixedPlacement {
        kind: CounterKind::from_runtime_tag(*tag)?,
        amount: *value,
        simultaneous,
        required_keyword,
    })
}

pub(super) fn render_per_object(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use crate::{
        PermanentType, SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerStep,
        TriggerSubject,
    };
    use vizier_rules::QueryKind;

    let invalid = || RulesTextErrorKind::InvalidProgramShape("counters by recipient value");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [controller, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
        || controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
    {
        return Err(invalid());
    }
    let mut operations = program.operations.as_slice();
    let (selection, objects) = super::object_set_decode::selection_with_source(
        &mut operations,
        Some(*controller),
        Some(*source),
    )
    .ok_or_else(invalid)?;
    if selection.types.as_slice() != [PermanentType::Creature]
        || !selection.controlled()
        || selection.excluded_source != Some(*source)
        || selection.color.is_some()
        || !selection.subtypes.is_empty()
        || selection.nontoken
        || selection.tapped.is_some()
        || selection.expansion.is_some()
    {
        return Err(invalid());
    }
    let [
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations,
        },
        Operation::Return,
    ] = operations
    else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: counter,
            value: tag,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: value,
            kind,
            inputs: query_inputs,
        },
        Operation::CheckedSubtractFloorZero {
            out: amount,
            left,
            right,
        },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if *collection != objects
        || query_inputs.as_slice() != [*item]
        || left != value
        || right != zero
        || input != item
        || inputs.as_slice() != [*target, *counter, *amount]
    {
        return Err(invalid());
    }
    let property = match kind {
        QueryKind::ObjectToughness => "toughness",
        QueryKind::ObjectPower => "power",
        QueryKind::ObjectManaValue => "mana value",
        _ => return Err(invalid()),
    };
    let kind = CounterKind::from_runtime_tag(*tag).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, put a number of ");
    output.token(RulesTextToken::Counter(kind));
    output.text("s on each other creature you control equal to that creature's ");
    output.text(property);
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_adjust_existing(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use crate::{
        AbilityZone, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    };
    let invalid = || RulesTextErrorKind::InvalidProgramShape("adjust existing counter kinds");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.from_zone.is_some()
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || target.minimum != 1
        || target.maximum != 1
        || target.predicate != TargetPredicate::Permanent
        || !crate::counter_adjustment::is_program(super::misc_render::resolution_program(
            catalog, ability,
        )?)
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature enters, for each kind of counter on target permanent, put another counter of that kind on it or remove one from it.".to_owned(),
    )])
}

fn render_targeted(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("uniform object set counters");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [controller, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player
        || source.value_type != ValueType::Object
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let mut operations = program.operations.as_slice();
    let targeted = match (ability.targets.as_slice(), operations) {
        ([], _) => false,
        (
            [target],
            [
                Operation::ValidateTarget {
                    target: register,
                    target_spec: 1,
                },
                rest @ ..,
            ],
        ) if target.minimum == 1
            && target.maximum == 1
            && target.predicate == crate::TargetPredicate::Player
            && *register == *controller =>
        {
            operations = rest;
            true
        }
        _ => return Err(invalid()),
    };
    let (selection, objects) = super::object_set_decode::selection_with_source(
        &mut operations,
        Some(*controller),
        Some(*source),
    )
    .ok_or_else(invalid)?;
    let operations = if targeted {
        let [
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations,
            },
            Operation::Return,
        ] = operations
        else {
            return Err(invalid());
        };
        operations.as_slice()
    } else {
        let [each, Operation::Return] = operations else {
            return Err(invalid());
        };
        std::slice::from_ref(each)
    };
    let [
        Operation::ForEach {
            collection,
            item,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        },
    ] = operations
    else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: counter,
            value: tag,
        },
        Operation::ConstInt { out: amount, value },
        Operation::AsTarget { out: target, input },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
    ] = operations.as_slice()
    else {
        return Err(invalid());
    };
    if *value <= 0
        || counter.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || collection != &objects
        || input != item
        || item.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || inputs.as_slice() != [*target, *counter, *amount]
        || selection.types.len() != 1
        || !selection.subtypes.is_empty()
        || selection.excluded_source.is_some()
        || selection.nontoken
        || selection.tapped.is_some()
        || selection.expansion.is_some()
    {
        return Err(invalid());
    }
    let kind = CounterKind::from_runtime_tag(*tag).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("Put ");
    if *value == 1 {
        output.text("a ");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(*value),
            style: NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(kind));
    if *value != 1 {
        output.text("s");
    }
    output.text(" on each ");
    if let Some(color) = selection.color {
        output.text(super::vocabulary::color_name(color));
        output.text(" ");
    }
    output.text(selection.types[0].oracle_name().to_ascii_lowercase());
    if targeted {
        if !selection.controlled() {
            return Err(invalid());
        }
        output.text(" target player controls");
    } else if selection.controlled() {
        output.text(" you control");
    }
    output.text(".");
    Ok(output.finish())
}
