//! Recover reinforce's number and cost from its typed activation and program.
use super::fragments::{TokenBuilder, number};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, ActivationAuthority, ActivationSourceDisposition,
    ActivationTiming, ActivationTracking, CounterKind, DefinitionCatalog, TargetPredicate,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("reinforce hand cost and counters");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || activation.timing != ActivationTiming::Any
        || activation.source_disposition != ActivationSourceDisposition::Discard
        || activation.authority != ActivationAuthority::Controller
        || activation.tracking != ActivationTracking::None
        || activation.taps_source
        || activation.is_mana_ability
        || activation.loyalty_cost.is_some()
        || activation.dynamic_mana_cost.is_some()
        || activation.variable_mana_cost_counter.is_some()
        || activation.source_counter_cost.is_some()
        || activation.notes_mana_kind_slot.is_some()
        || !activation.mana_kind_choices.is_empty()
        || !activation.mana_spend_restrictions.is_empty()
        || !activation.conditions.is_empty()
        || !ability.additional_costs.is_empty()
        || ability.targets.len() != 1
        || ability.targets[0].minimum != 1
        || ability.targets[0].maximum != 1
        || ability.targets[0].predicate != TargetPredicate::PermanentTypes(vec![creature])
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    // No constant states the number of "Reinforce X".
    let amount = counter_amount(program);
    if amount.is_none() && !announced_amount(program) {
        return Err(invalid());
    }
    let cost = activation.mana_cost.ok_or_else(invalid)?;
    let mut cost_tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if cost_tokens.is_empty() {
        cost_tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let mut output = TokenBuilder::default();
    output.text("Reinforce ");
    match amount {
        Some(amount) => output.token(number(amount, NumberStyle::Digits)),
        None => output.text("X"),
    }
    output.text("—");
    output.extend(cost_tokens.clone());
    if reminder {
        output.text(" (");
        output.extend(cost_tokens);
        output.text(", Discard this card: Put ");
        match amount {
            Some(1) => output.text("a "),
            Some(amount) => {
                output.token(number(amount, NumberStyle::Word));
                output.text(" ");
            }
            None => output.text("X "),
        }
        output.token(RulesTextToken::Counter(CounterKind::PlusOnePlusOne));
        output.text(if amount == Some(1) {
            " on target creature.)"
        } else {
            "s on target creature.)"
        });
    }
    Ok(output.finish())
}

// Existing fixed-counter lowerers use two equivalent shapes: the one-counter
// specialization relies on the ability target contract, while the general
// counter lowerer additionally emits ValidateTarget. Decode both by their operands.
fn counter_amount(program: &vizier_rules::Program) -> Option<i64> {
    let [target] = program.parameters.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
    {
        return None;
    }
    let operations = match program.operations.as_slice() {
        [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            rest @ ..,
        ] if validated == target => rest,
        operations => operations,
    };
    let [
        Operation::ConstInt { out: first, .. },
        Operation::ConstInt { out: second, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    let [recipient, counter, amount] = inputs.as_slice() else {
        return None;
    };
    if recipient != target
        || first == second
        || !([*counter, *amount] == [*first, *second] || [*counter, *amount] == [*second, *first])
    {
        return None;
    }
    let decoder = super::decode::ProgramDecoder::new(program).ok()?;
    (decoder.integer(*counter).ok()? == CounterKind::PlusOnePlusOne.runtime_tag()).then_some(())?;
    let amount = decoder.integer(*amount).ok()?;
    (amount >= 0).then_some(amount)
}

/// Whether the program puts an integer parameter, the announced X, in +1/+1
/// counters on its target.
fn announced_amount(program: &vizier_rules::Program) -> bool {
    let mut changes = program.operations.iter().filter_map(|operation| {
        if let Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } = operation
        {
            Some(inputs.as_slice())
        } else {
            None
        }
    });
    let (Some([recipient, counter, amount]), None) = (changes.next(), changes.next()) else {
        return false;
    };
    let announced = |register: vizier_rules::Register, value_type| {
        register.value_type == value_type && program.parameters.contains(&register)
    };
    announced(*recipient, ValueType::Target)
        && announced(*amount, ValueType::Int)
        && super::decode::ProgramDecoder::new(program).is_ok_and(|decoder| {
            decoder.integer(*counter) == Ok(CounterKind::PlusOnePlusOne.runtime_tag())
        })
}
