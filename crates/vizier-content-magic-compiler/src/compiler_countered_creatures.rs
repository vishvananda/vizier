//! Oracle's counter-qualified controlled-creature set.
use std::collections::BTreeSet;

use crate::{
    AbilityAst, CounterKind, EffectRecipient, EffectSpec, GrantedKeyword, NumberExpr,
    StaticControllerScope,
};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

fn supported_counter(kind: CounterKind) -> bool {
    matches!(
        kind,
        CounterKind::PlusOnePlusOne
            | CounterKind::PlusTwoPlusTwo
            | CounterKind::PlusOnePlusZero
            | CounterKind::PlusZeroPlusOne
            | CounterKind::PlusTwoPlusZero
            | CounterKind::PlusZeroPlusTwo
            | CounterKind::PlusOnePlusTwo
    )
}

pub(super) fn keyword_grant(
    counter: CounterKind,
    keyword: GrantedKeyword,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    if !supported_counter(counter) {
        return None;
    }
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.controller = StaticControllerScope::SourceController;
    selector.with_counter = Some(counter);
    Some((
        crate::ability_spec::static_effect_ast(EffectSpec::StaticPowerToughness {
            power: 0,
            toughness: 0,
            selector,
            keyword: Some(keyword),
        }),
        "static.countered_creatures_keyword",
        "continuous.countered_creatures_keyword",
    ))
}

pub(super) fn lower_draw(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::Draw {
        count:
            NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(counter)),
        recipient: EffectRecipient::AbilityController,
    }) = effect
    else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let counter_register = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery, Capability::DrawProposal]),
        operations: vec![
            Operation::ConstInt {
                out: counter_register,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ControlledCreaturesWithCounterCount,
                inputs: vec![player, counter_register],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_countered_creatures_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
pub(crate) fn assert_countered_creatures_contract() {
    tests::countered_keyword_checks_controller_and_counter();
    tests::countered_draw_is_a_typed_counted_proposal();
}
