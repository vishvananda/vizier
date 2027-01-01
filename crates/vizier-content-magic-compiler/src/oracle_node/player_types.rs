//! Public creature type choices (rules 101.4, 205.3m and 608.2d).
//! Each visit writes one answer, including repeats. The ordinary filter reads
//! their union after the last visit, before any joint action (rule 608.2e).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, DecisionKind, GATHERED_CREATURE_TYPES_CAPTURE, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, SelectorKind, ValueType,
};

use super::{bindings::Scope, chosen, context::Lowering, players, receipt};

pub(super) fn bind(
    lowering: &Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChooseValue {
                    choosers: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
                    kind: ir::ValueKind::CreatureType,
                    terms,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    if !matches!(domain, ir::PlayerSet::All)
        || player.0 != binding
        || terms.secret
        || terms.random
        || terms.ordered
        || terms.unchosen
        || !terms.options.is_empty()
        || !terms.except.is_empty()
        || !chosen::exactly(terms, 1)
        || !chosen::can_ask(lowering, scope)
        || !scope.emitter.body_is_empty()
        || scope.chosen_subtype.is_some()
        || scope.chosen_subtypes.is_some()
        || scope.unread_choice.is_some()
    {
        return false;
    }
    let collection = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let answer = scope.emitter.register(ValueType::Subtype);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector: SelectorKind::CreatureTypeOptions,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::ForEach {
        collection,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::Choose {
                out: answer,
                player: item,
                options,
                kind: DecisionKind::CreatureType,
                continuation_slot,
                maximum: 1,
            },
            Operation::Capture {
                capture_tag: GATHERED_CREATURE_TYPES_CAPTURE,
                value: answer,
            },
        ],
    });
    let answers = receipt::load(scope, GATHERED_CREATURE_TYPES_CAPTURE, ValueType::Subtype);
    scope.chosen_subtypes = Some(answers);
    scope.unread_choice = Some(answers);
    true
}
