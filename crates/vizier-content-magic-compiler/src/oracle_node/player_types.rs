//! Public choices (rules 101.4, 205.3m and 608.2d).
//! Each visit writes one answer, including repeats. A later filter reads
//! the union or one answer, before any joint action (rule 608.2e).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, DecisionKind, GATHERED_COLORS_CAPTURE, GATHERED_CREATURE_TYPES_CAPTURE,
    IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation, Register, SelectorKind, ValueType,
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
        || !terms.options.is_empty()
        || scope.chosen_subtype.is_some()
        || !can_gather(lowering, scope, terms)
    {
        return false;
    }
    let answers = gather(scope, Domain::CreatureType);
    scope.chosen_subtypes = Some(answers);
    true
}

pub(super) fn bind_colors(lowering: &Lowering, scope: &mut Scope, terms: &ir::ChoiceTerms) -> bool {
    if scope.chosen_color.is_some() || !can_gather(lowering, scope, terms) {
        return false;
    }
    let answers = gather(scope, Domain::Color);
    scope.chosen_colors = Some(answers);
    true
}

fn can_gather(lowering: &Lowering, scope: &Scope, terms: &ir::ChoiceTerms) -> bool {
    !terms.secret
        && !terms.random
        && !terms.ordered
        && !terms.unchosen
        && terms.except.is_empty()
        && chosen::exactly(terms, 1)
        && chosen::can_ask(lowering, scope)
        && scope.emitter.body_is_empty()
        && scope.chosen_subtypes.is_none()
        && scope.chosen_colors.is_none()
        && scope.unread_choice.is_none()
}

#[derive(Clone, Copy)]
enum Domain {
    CreatureType,
    Color,
}

fn gather(scope: &mut Scope, domain: Domain) -> Register {
    let (kind, selector, value_type, capture_tag, maximum) = match domain {
        Domain::CreatureType => (
            DecisionKind::CreatureType,
            SelectorKind::CreatureTypeOptions,
            ValueType::Subtype,
            GATHERED_CREATURE_TYPES_CAPTURE,
            MAXIMUM_BOUNDED_ITEMS,
        ),
        Domain::Color => (
            DecisionKind::Color,
            SelectorKind::ColorOptions,
            ValueType::Color,
            GATHERED_COLORS_CAPTURE,
            5,
        ),
    };
    let collection = players::turn_order(scope);
    let item = scope.emitter.register(ValueType::Player);
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let answer = scope.emitter.register(value_type);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs: Vec::new(),
        maximum,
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
                kind,
                continuation_slot,
                maximum: 1,
            },
            Operation::Capture {
                capture_tag,
                value: answer,
            },
        ],
    });
    let answers = receipt::load(scope, capture_tag, value_type);
    scope.unread_choice = Some(answers);
    answers
}

/// The selector reads a completed public answer per owner or controller.
/// The rest of the predicate (negation, alternatives and number tests)
/// remains in the ordinary filter tree.
pub(super) fn matching(
    scope: &mut Scope,
    candidates: Register,
    answers: Register,
    selector: SelectorKind,
) -> Register {
    super::listed_choice::read(scope, answers);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs: vec![candidates, answers],
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}
