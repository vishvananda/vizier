//! Owner of a loop over objects (rules 608.2c and 608.2f). A body is a payment
//! or damage that `object_visits` owns, one Role attached to the object, one
//! creation of tokens for its controller or owner, or instructions that no
//! player decides anything in. The creations of all objects are one event, and
//! so is one instruction that only proposes events. Several instructions are
//! performed for one object, then for the next. Work is linear in the emitted
//! operations here and in the objects and created tokens when the program
//! runs.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DIE_RESULT_CAPTURE, DamageChange, DamageSideForm, DecisionKind,
    DurationKind, IntegerComparison, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    PreventedDamage, PreventionRider, ProposalKind, ProtectedPlayers, QueryKind, RegionKind,
    Register, SelectorKind, ValueType, choice_prefix,
};

use super::bindings::{Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::Objects;
use super::{object_visits, player_loop, players, role};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: &ir::LoopBinding,
    body: &ir::Program,
) -> Lowered<()> {
    if let Some(lowered) = super::play_grant::to_owners(lowering, scope, instruction) {
        return lowered;
    }
    if let Some(lowered) = super::assimilate::each(lowering, scope, objects, binding.0, body) {
        return lowered;
    }
    if role::for_each_target(scope, objects, binding, body).is_some() {
        return Ok(());
    }
    if let Some(lowered) = role::for_each_object(lowering, scope, objects, binding, body) {
        return lowered;
    }
    if let Some(lowered) =
        object_visits::lower(lowering, scope, instruction, objects, binding.0, body)
    {
        return lowered;
    }
    if let ir::ObjectSet::Targets(slot) = objects
        && let Some((id, targets, maximum)) = scope.bindings.mixed_targets
        && id == slot.0
    {
        return target_visits(
            lowering,
            scope,
            instruction,
            (targets, maximum),
            binding.0,
            body,
        );
    }
    if creates_for_its_player(body, binding.0) {
        return creations(lowering, scope, instruction, objects, binding.0, body);
    }
    visits(lowering, scope, instruction, objects, binding.0, body)
}

/// The objects that the loop visits.
fn domain(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<Objects> {
    // "For each permanent destroyed this way, its controller draws a card":
    // the body asks only for players of the objects, so it can visit them as
    // they last existed (rules 608.2c and 608.2h). A card in exile has no
    // controller, so "for each creature exiled this way" visits them so too.
    if let ir::ObjectSet::Transition { result, phase } = objects
        && (matches!(phase, ir::ObjectPhase::Before)
            || super::receipt::exiled(scope, result.0)
            || super::move_results::exiled(scope, result.0))
        && super::receipt::tapped_set(scope, result.0).is_none()
        && scope.movers.contains(&result.0)
        && asks_only_players(body, binding)
        && let Some(set) =
            super::performed::departed(scope, result.0, Some(RegionKind::Battlefield))
    {
        return Ok(Objects::Set(set, MAXIMUM_BOUNDED_ITEMS));
    }
    lowering.field("objects", |lowering| {
        super::objects::lower_objects(lowering, scope, objects)
    })
}

/// Whether each mention of the loop object is as "its controller" or "its
/// owner". One walk of the node.
pub(super) fn asks_only_players(node: &impl serde::Serialize, binding: u32) -> bool {
    let Ok(root) = serde_json::to_value(node) else {
        return false;
    };
    let Ok(looped) = serde_json::to_value(ir::ObjectRef::Bound(ir::LoopBinding(binding))) else {
        return false;
    };
    let mut nodes = vec![&root];
    while let Some(node) = nodes.pop() {
        if *node == looped {
            return false;
        }
        match node {
            serde_json::Value::Array(items) => nodes.extend(items),
            serde_json::Value::Object(fields) => {
                // "Its controller" and "its owner" hold the object as `args`.
                let player = fields.get("args") == Some(&looped)
                    && fields
                        .get("kind")
                        .is_some_and(|kind| kind == "ControllerOf" || kind == "OwnerOf");
                if !player {
                    nodes.extend(fields.values());
                }
            }
            serde_json::Value::Null
            | serde_json::Value::Bool(_)
            | serde_json::Value::Number(_)
            | serde_json::Value::String(_) => {}
        }
    }
    true
}

/// Whether the body is one creation of tokens by the controller or the owner
/// of the object.
fn creates_for_its_player(body: &ir::Program, binding: u32) -> bool {
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateTokens {
                    players:
                        ir::PlayerSet::One(
                            ir::PlayerRef::ControllerOf(object) | ir::PlayerRef::OwnerOf(object),
                        ),
                    ..
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    matches!(object.as_ref(), ir::ObjectRef::Bound(id) if id.0 == binding)
}

/// The instructions of one object, in a loop in which no player decides
/// anything. "Its controller" and "its owner" are the players of the object
/// as the visit found it (rule 608.2h).
fn visits(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each object");
    // `role` owns a Role attached to each object.
    let role = matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect { operation, .. }] if role::attached_role(operation).is_some()
    );
    if role || scope.loop_player.is_some() || scope.loop_object.is_some() {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let set = domain(lowering, scope, objects, binding, body)?;
    let Objects::Set(set, maximum) = set else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("a loop whose domain is one named object"),
        ));
    };
    // APNAP order of the controllers (rule 608.2f).
    let ordered = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: ordered,
        selector: SelectorKind::ObjectsByControllerInTurnOrder,
        inputs: vec![set],
        maximum,
    });
    // Whether the loop is the last instruction: nothing after it can read
    // what one visit recorded.
    let last = scope.final_step;
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let controller = players::query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        item,
    );
    let owner = players::query_player(scope, QueryKind::ObjectOwner, Capability::OwnerQuery, item);
    let extent = std::mem::replace(&mut scope.extent, Extent::Step);
    scope.loop_object = Some((binding, item));
    scope.visited_players = Some((binding, controller, owner));
    let lowered = lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    });
    scope.visited_players = None;
    scope.loop_object = None;
    scope.extent = extent;
    let operations = scope.emitter.close_block();
    lowered?;
    let called_prevention = last
        && blocking_called_prevention(objects, binding, body)
        && called_prevention_operations(&operations, item, scope.controller());
    if !operations.iter().all(choice_prefix::completes) && !called_prevention {
        let gap = NodeCapability::Engine("a decision inside a loop over objects");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    let creates = |kind: ProposalKind| {
        matches!(
            kind,
            ProposalKind::CreateToken | ProposalKind::CreateTokenCopy
        )
    };
    let batched = |kind: ProposalKind| {
        creates(kind)
            || matches!(
                kind,
                ProposalKind::ZoneMove | ProposalKind::LifeChange | ProposalKind::Damage
            )
    };
    let drawn = |kind: ProposalKind| matches!(kind, ProposalKind::Draw);
    let one_instruction = body.instructions.len() == 1;
    let each = Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    let one_event = only(&each, &creates) || one_instruction && only(&each, &batched);
    if one_event {
        scope.emitter.push(Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        });
    } else if one_instruction && only(&each, &drawn) {
        // Cards are drawn one at a time (rule 121.2).
        scope.emitter.push(each);
    } else if !one_instruction && last {
        scope.emitter.push(each);
    } else if one_instruction {
        // The action of each object is one event with the others, which no
        // batch of proposals can hold.
        return Err(lowering.refuse("Instruction", instruction, steps));
    } else {
        let gap = NodeCapability::Engine("what the visits of a loop recorded, under one name");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    Ok(())
}

/// The precise object-loop form whose coin decision may resume per visit.
fn blocking_called_prevention(objects: &ir::ObjectSet, binding: u32, body: &ir::Program) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return false;
    };
    if !matches!(
        filters.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::Blocking
        ]
    ) {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::FlipCoin {
                    player: ir::PlayerRef::AbilityController,
                    protocol: ir::CoinProtocol::Called,
                },
            result: flip,
        },
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    if flip.0 != u32::MAX || !otherwise.instructions.is_empty() {
        return false;
    }
    if !matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::CountCoinOutcomes {
                source: ir::CoinCountSource::Latest,
                outcome: ir::CoinOutcome::Won
            },
            test: ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1)
            },
        }
    ) {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateReplacement {
                    event: ir::ReplacementEvent::Damage(damage),
                    limit: ir::ReplacementLimit::UntilExpired,
                    duration: ir::Duration::EndOfTurn,
                    body: replacement,
                },
            result,
        },
    ] = then.instructions.as_slice()
    else {
        return false;
    };
    if result.0 != u32::MAX - 2
        || !matches!(damage.grouping, ir::DamageGrouping::SourceRecipient)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
        || !matches!(damage.kind, ir::DamageKind::Combat)
        || !matches!(damage.source_kind, ir::ObjectKind::Permanent)
        || !matches!(damage.recipients, ir::DamageRecipients::Any)
        || !matches!(&damage.sources, ir::ObjectFilter::SameObject(ir::ObjectRef::Bound(id)) if id.0 == binding)
    {
        return false;
    }
    matches!(replacement.instructions.as_slice(), [ir::Instruction::Effect {
        operation: ir::Operation::ModifyEvent { change: ir::EventChange::PreventDamage(ir::DamagePrevention::All) },
        result,
    }] if result.0 == u32::MAX - 1)
}

/// Verify the complete emitted pass and the registers connecting the call,
/// the latest result and the locked damage source before allowing a pause.
fn called_prevention_operations(
    operations: &[Operation],
    item: Register,
    controller: Register,
) -> bool {
    let [
        get_controller,
        get_owner,
        count,
        options_op,
        choose,
        flip,
        capture,
        threshold_op,
        compare,
        branch,
    ] = operations
    else {
        return false;
    };
    let Operation::Query {
        kind: QueryKind::Controller,
        inputs: controller_inputs,
        ..
    } = get_controller
    else {
        return false;
    };
    let Operation::Query {
        kind: QueryKind::ObjectOwner,
        inputs: owner_inputs,
        ..
    } = get_owner
    else {
        return false;
    };
    let Operation::ConstInt {
        out: coins,
        value: 1,
    } = count
    else {
        return false;
    };
    let Operation::Select {
        out: options,
        selector: SelectorKind::BooleanOptions,
        inputs: option_inputs,
        maximum: 2,
    } = options_op
    else {
        return false;
    };
    let Operation::Choose {
        out: call,
        player,
        options: chosen_options,
        kind: DecisionKind::Boolean,
        maximum: 1,
        ..
    } = choose
    else {
        return false;
    };
    let Operation::ApplyAction {
        kind: ActionKind::FlipCalledCoins,
        inputs: flip_inputs,
        item_bound: MAXIMUM_BOUNDED_ITEMS,
        ..
    } = flip
    else {
        return false;
    };
    let Operation::LoadCapture {
        out: wins,
        capture_tag: DIE_RESULT_CAPTURE,
    } = capture
    else {
        return false;
    };
    let Operation::ConstInt {
        out: threshold,
        value: 1,
    } = threshold_op
    else {
        return false;
    };
    let Operation::CompareInt {
        out: won,
        left,
        right,
        comparison: IntegerComparison::GreaterThanOrEqual,
    } = compare
    else {
        return false;
    };
    let Operation::If {
        condition,
        then_operations,
        else_operations,
    } = branch
    else {
        return false;
    };
    if controller_inputs.as_slice() != [item]
        || owner_inputs.as_slice() != [item]
        || !option_inputs.is_empty()
    {
        return false;
    }
    if *player != controller
        || options != chosen_options
        || flip_inputs.as_slice() != [controller, *coins, *call]
    {
        return false;
    }
    if left != wins || right != threshold || condition != won || !else_operations.is_empty() {
        return false;
    }
    prevention_on_won_call(then_operations, item)
}

fn prevention_on_won_call(operations: &[Operation], item: Register) -> bool {
    let [
        target_op,
        budget_op,
        damage_op,
        change_op,
        amount_op,
        players_op,
        once_op,
        rider_op,
        duration_op,
        src_form,
        recipient_form_op,
        destination_form_op,
        create,
    ] = operations
    else {
        return false;
    };
    let Operation::AsTarget { out: source, input } = target_op else {
        return false;
    };
    let Operation::ConstInt {
        out: budget,
        value: i64::MAX,
    } = budget_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: damage,
        value: damage_value,
    } = damage_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: change,
        value: change_value,
    } = change_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: value,
        value: change_amount,
    } = amount_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: players,
        value: players_value,
    } = players_op
    else {
        return false;
    };
    let Operation::ConstBool {
        out: once,
        value: false,
    } = once_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: rider,
        value: rider_value,
    } = rider_op
    else {
        return false;
    };
    let Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    } = duration_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: source_form,
        value: source_form_value,
    } = src_form
    else {
        return false;
    };
    let Operation::ConstInt {
        out: recipient_form,
        value: recipient_form_value,
    } = recipient_form_op
    else {
        return false;
    };
    let Operation::ConstInt {
        out: destination_form,
        value: destination_form_value,
    } = destination_form_op
    else {
        return false;
    };
    let Operation::ApplyAction {
        kind: ActionKind::CreateDamageEffect,
        inputs,
        item_bound: 1,
        ..
    } = create
    else {
        return false;
    };
    let (change_tag, change_argument) = DamageChange::PreventAll.tags();
    let change_matches = *input == item
        && *damage_value == PreventedDamage::Combat.tag()
        && *change_value == i64::from(change_tag)
        && *change_amount == i64::from(change_argument);
    let audience_matches = *players_value == ProtectedPlayers::None.tag()
        && *rider_value == PreventionRider::None.tag();
    let forms_match = *source_form_value == DamageSideForm::Bound.tag()
        && *recipient_form_value == DamageSideForm::Any.tag()
        && *destination_form_value == DamageSideForm::Any.tag();
    change_matches
        && audience_matches
        && forms_match
        && inputs.as_slice()
            == [
                *damage,
                *change,
                *value,
                *players,
                *budget,
                *once,
                *rider,
                *duration,
                *source_form,
                *recipient_form,
                *destination_form,
                *source,
            ]
}

/// "For each of them": one pass for each target that is still legal, players
/// and objects together. A pass is performed whole before the next one, and
/// what it moved is read by its own later instructions only (rules 608.2c and
/// 608.2f). The loop is the last instruction.
///
/// Work: one pass for each target.
fn target_visits(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    (targets, maximum): (Register, u16),
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each target");
    if !scope.final_step || scope.loop_player.is_some() || scope.loop_object.is_some() {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let ordered = scope.emitter.register(ValueType::TargetSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: ordered,
        selector: SelectorKind::TargetsByControllerInTurnOrder,
        inputs: vec![targets],
        maximum,
    });
    let item = scope.emitter.register(ValueType::Target);
    // What a pass moved has no name after the pass.
    let named = scope.batch_moves.keys().copied().collect::<BTreeSet<_>>();
    scope.emitter.open_block();
    scope.emitter.set_pass_block(true);
    let extent = std::mem::replace(&mut scope.extent, Extent::Step);
    scope.loop_object = Some((binding, item));
    let lowered = lowering.field("body", |lowering| {
        super::body::lower_program(lowering, scope, body)
    });
    scope.loop_object = None;
    scope.extent = extent;
    scope.emitter.set_pass_block(false);
    let operations = scope.emitter.close_block();
    scope.batch_moves.retain(|result, _| named.contains(result));
    lowered?;
    if !operations.iter().all(choice_prefix::completes) {
        let gap = NodeCapability::Engine("a decision inside a loop over targets");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    scope.emitter.push(Operation::ForEach {
        collection: ordered,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

/// Whether the operation reads, records, or proposes an event of an accepted
/// kind, and does nothing else.
fn only(operation: &Operation, accepted: &dyn Fn(ProposalKind) -> bool) -> bool {
    let all = |operations: &[Operation]| operations.iter().all(|inner| only(inner, accepted));
    if let Operation::ProposeEvent { kind, .. } = operation {
        return accepted(*kind);
    }
    if let Operation::ForEach { operations, .. } = operation {
        return all(operations);
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return all(then_operations) && all(else_operations);
    }
    matches!(operation, Operation::Capture { .. }) || choice_prefix::read_only(operation)
}

/// "For each permanent, its controller creates a token". The loop player of
/// the body is the controller of the object as it last existed (rule 608.2h).
fn creations(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instruction: &ir::Instruction,
    objects: &ir::ObjectSet,
    binding: u32,
    body: &ir::Program,
) -> Lowered<()> {
    let steps = NodeCapability::Engine("steps for each object");
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::CreateTokens {
                    players: ir::PlayerSet::One(creator),
                    tokens,
                    entry,
                },
            result,
        },
    ] = body.instructions.as_slice()
    else {
        return Err(lowering.refuse("Instruction", instruction, steps));
    };
    let (kind, capability, object) = if let ir::PlayerRef::ControllerOf(object) = creator {
        (QueryKind::Controller, Capability::ControllerQuery, object)
    } else if let ir::PlayerRef::OwnerOf(object) = creator {
        (QueryKind::ObjectOwner, Capability::OwnerQuery, object)
    } else {
        return Err(lowering.refuse("Instruction", instruction, steps));
    };
    if !matches!(object.as_ref(), ir::ObjectRef::Bound(id) if id.0 == binding)
        || scope.loop_player.is_some()
    {
        return Err(lowering.refuse("Instruction", instruction, steps));
    }
    let among = !player_loop::alone(scope);
    if among && !player_loop::batches_among_effects(scope) {
        let gap = NodeCapability::Engine("one batch of several players within a sequence");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    // Each proposal of attackers replaces the same combat record.
    if entry
        .states
        .iter()
        .any(|state| matches!(state, ir::BattlefieldState::Attacking { .. }))
    {
        let gap = NodeCapability::Engine("several creations of attacking tokens in one event");
        return Err(lowering.refuse("Instruction", instruction, gap));
    }
    let set = domain(lowering, scope, objects, binding, body)?;
    let Objects::Set(set, maximum) = set else {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("a loop whose domain is one named object"),
        ));
    };
    let mark = scope.emitter.mark();
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let controller = players::query_player(scope, kind, capability, item);
    scope.loop_player = Some((binding, controller));
    let creator = ir::PlayerSet::One(ir::PlayerRef::Bound(ir::LoopBinding(binding)));
    let lowered = lowering.field("body", |lowering| {
        super::tokens::create(lowering, scope, operation, &creator, tokens, entry)
    });
    scope.loop_player = None;
    let operations = scope.emitter.close_block();
    lowered?;
    let each = Operation::ForEach {
        collection: set,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    scope.emitter.push(if among {
        Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        }
    } else {
        each
    });
    super::performed::note(scope, result.0, operation, mark);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::ProgramKind;

    fn program() -> serde_json::Value {
        serde_json::from_str(r#"{"instructions":[{"kind":"ForEachObject","args":{
            "binding":0,
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},
                "kind":"Permanent","filter":{"kind":"AllOf","args":[
                    {"kind":"CardType","args":"Creature"},{"kind":"Blocking"}]}}},
            "body":{"instructions":[
                {"kind":"Effect","args":{"result":4294967295,"operation":{
                    "kind":"FlipCoin","args":{"player":{"kind":"AbilityController"},"protocol":"Called"}}}},
                {"kind":"If","args":{"condition":{"kind":"Compare","args":{
                    "left":{"kind":"CountCoinOutcomes","args":{"source":"Latest","outcome":"Won"}},
                    "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual","value":{"kind":"Constant","args":1}}}}},
                    "otherwise":{"instructions":[]},"then":{"instructions":[
                        {"kind":"Effect","args":{"result":4294967293,"operation":{
                            "kind":"CreateReplacement","args":{"duration":"EndOfTurn","limit":"UntilExpired",
                                "event":{"Damage":{"grouping":"SourceRecipient","kind":"Combat","recipients":"Any",
                                    "source_kind":"Permanent","sources":{"kind":"SameObject","args":{"kind":"Bound","args":0}},"subject":"Recipient"}},
                                "body":{"instructions":[{"kind":"Effect","args":{"result":4294967294,
                                    "operation":{"kind":"ModifyEvent","args":{"change":{"PreventDamage":"All"}}}}}]}}}}}
                    ]}}}
            ]}
        }}]}"#).unwrap()
    }

    fn lower(value: serde_json::Value) -> Lowered<vizier_rules::Program> {
        let program: ir::Program = serde_json::from_value(value).unwrap();
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Spell,
            ..Scope::default()
        };
        scope.emitter.begin_body();
        super::super::body::lower_program(&mut Lowering::default(), &mut scope, &program)?;
        Ok(scope.emitter.finish(ProgramKind::Resolution))
    }

    #[test]
    fn called_flip_of_each_blocker_lowers_as_ordered_live_visits() {
        let program = lower(program()).unwrap();
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::ObjectsByControllerInTurnOrder,
                ..
            }
        )));
        let each = program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::ForEach {
                    item, operations, ..
                } = operation
                {
                    Some((*item, operations))
                } else {
                    None
                }
            })
            .expect("ordered visits");
        assert!(each.1.iter().any(|operation| matches!(
            operation,
            Operation::Choose {
                kind: DecisionKind::Boolean,
                ..
            }
        )));
        assert!(each.1.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::FlipCalledCoins,
                ..
            }
        )));
        assert!(each.1.iter().any(|operation| matches!(operation,
            Operation::If { then_operations, .. } if then_operations.iter().any(|op|
                matches!(op, Operation::AsTarget { input, .. } if *input == each.0)))));

        let controller = each
            .1
            .iter()
            .find_map(|operation| {
                if let Operation::Choose { player, .. } = operation {
                    Some(*player)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(called_prevention_operations(each.1, each.0, controller));
        assert!(!called_prevention_operations(each.1, each.0, each.0));
        let mut changed = each.1.clone();
        let comparison = changed
            .iter_mut()
            .find_map(|operation| {
                if let Operation::CompareInt { comparison, .. } = operation {
                    Some(comparison)
                } else {
                    None
                }
            })
            .unwrap();
        *comparison = IntegerComparison::LessThan;
        assert!(!called_prevention_operations(&changed, each.0, controller));
        let mut changed = each.1.clone();
        let action_inputs = changed
            .iter_mut()
            .find_map(|operation| {
                if let Operation::If {
                    then_operations, ..
                } = operation
                {
                    then_operations.iter_mut().find_map(|inner| {
                        if let Operation::ApplyAction {
                            kind: ActionKind::CreateDamageEffect,
                            inputs,
                            ..
                        } = inner
                        {
                            Some(inputs)
                        } else {
                            None
                        }
                    })
                } else {
                    None
                }
            })
            .unwrap();
        let _ = action_inputs.pop();
        assert!(!called_prevention_operations(&changed, each.0, controller));
    }

    #[test]
    fn changed_coin_or_prevention_operands_do_not_admit_the_loop() {
        let original = program();
        let mut variants = Vec::new();
        let mut wrong = original.clone();
        wrong["instructions"][0]["args"]["body"]["instructions"][0]["args"]["operation"]["args"]
            ["protocol"] = "Uncalled".into();
        variants.push(wrong);
        let mut wrong = original.clone();
        wrong["instructions"][0]["args"]["body"]["instructions"][1]["args"]["condition"]["args"]
            ["left"]["args"]["outcome"] = "Lost".into();
        variants.push(wrong);
        let mut wrong = original.clone();
        wrong["instructions"][0]["args"]["body"]["instructions"][1]["args"]["then"]["instructions"]
            [0]["args"]["operation"]["args"]["event"]["Damage"]["kind"] = "Any".into();
        variants.push(wrong);
        let mut wrong = original.clone();
        wrong["instructions"][0]["args"]["body"]["instructions"][1]["args"]["then"]["instructions"]
            [0]["args"]["operation"]["args"]["event"]["Damage"]["sources"]["args"]["args"] =
            1.into();
        variants.push(wrong);
        let mut wrong = original;
        wrong["instructions"][0]["args"]["objects"]["args"]["filter"]["args"][1]["kind"] =
            "Attacking".into();
        variants.push(wrong);
        for value in variants {
            assert!(lower(value).is_err());
        }
    }
}
