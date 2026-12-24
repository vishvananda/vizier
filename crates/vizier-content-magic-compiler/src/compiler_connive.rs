//! The reusable connive instruction: the creature's controller draws, chooses
//! discards, and the same creature receives one counter per nonland discarded.

use std::collections::BTreeSet;

use crate::{AbilityKind, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, QueryKind, Register, ValueType,
};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Connive {
        recipient: EffectRecipient::Target,
        count: NumberExpr::Constant(count),
    } = effect
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let number = Register::new(2, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: match kind {
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
            _ => ProgramKind::Resolution,
        },
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::DrawProposal,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::Connive),
        ]),
        operations: vec![
            Operation::Query {
                out: controller,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: number,
                value: *count,
            },
            Operation::ApplyAction {
                kind: ActionKind::Connive,
                inputs: vec![target, controller, number],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) fn assert_connive_contract() {
    let source = r#"{"oracle_id":"4f568a59-c546-46b2-bd10-8cb827df7210","name":"Generic Connive Instruction","layout":"normal","mana_cost":"{1}{U}","type_line":"Instant","oracle_text":"Target creature connives."}"#;
    let base = crate::default_ruleset().expect("base ruleset");
    let card = crate::compile_oracle_fixture(source, &base).expect("connive source");
    let ruleset =
        crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("connive ruleset");
    let catalog = crate::build_catalog(vec![card], &ruleset).expect("connive catalog");
    let program = catalog
        .program(
            catalog.abilities[0]
                .programs
                .resolution
                .expect("resolution"),
        )
        .expect("connive program");
    assert!(program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::Connive,
            ..
        }
    )));
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("source-blind connive text");
    assert_eq!(rendered, "Target creature connives.");
}
