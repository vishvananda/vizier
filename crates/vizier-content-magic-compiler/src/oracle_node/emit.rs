//! The program one frame emits: registers, parameters, operations and the
//! capabilities they require.

use std::collections::{BTreeMap, BTreeSet};

use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureSpec, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) use vizier_content_magic::token_copy_program::EXPLICIT_SOURCE;

#[path = "emit_first_move.rs"]
mod first_move;
#[path = "emit_receipt.rs"]
mod receipt_rewrites;
pub(super) use receipt_rewrites::countered_loop;

/// An operation that only reads, or creates a continuous or rule effect.
pub(super) fn silent(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } = operation {
        return operations.iter().all(silent);
    }
    if let Operation::If {
        then_operations,
        else_operations,
        ..
    } = operation
    {
        return then_operations.iter().chain(else_operations).all(silent);
    }
    // A creation of a triggered ability is no event.
    if let Operation::ApplyAction {
        kind:
            vizier_rules::ActionKind::CreateDelayedTriggeredAbility
            | vizier_rules::ActionKind::ScheduleProgram,
        ..
    } = operation
    {
        return true;
    }
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstSubtype { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::AsObjectSet { .. }
            | Operation::AsTarget { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::AggregateObjects { .. }
            | Operation::ValidateTarget { .. }
            | Operation::Capture { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CompareInt { .. }
            | Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect
                    | vizier_rules::ActionKind::CreateRuleEffect
                    | vizier_rules::ActionKind::RestrictObjectUntap,
                ..
            }
    )
}

/// Whether the instruction casts no spell. A proposal casts nothing. Actions
/// not named here are refused.
pub(super) fn casts_nothing(operation: &Operation) -> bool {
    if let Operation::ApplyAction { kind, .. } = operation {
        return matches!(
            kind,
            vizier_rules::ActionKind::ShuffleLibrary
                | vizier_rules::ActionKind::SearchRegion
                | vizier_rules::ActionKind::ObjectSelection
                | vizier_rules::ActionKind::CreateContinuousEffect
                | vizier_rules::ActionKind::SetObjectTapped
                | vizier_rules::ActionKind::DestroyObject
                | vizier_rules::ActionKind::DestroyObjects
                | vizier_rules::ActionKind::SacrificeObject
                | vizier_rules::ActionKind::BatchSacrifice
                | vizier_rules::ActionKind::DiscardChosen
                | vizier_rules::ActionKind::AddResource
                | vizier_rules::ActionKind::AddValidatedResource
                | vizier_rules::ActionKind::CreateDelayedTriggeredAbility
        );
    }
    if matches!(operation, Operation::ProposeEvent { .. }) {
        return true;
    }
    !matches!(
        operation,
        Operation::NativeCall { .. } | Operation::ProposeZoneMoveThen { .. }
    ) && vizier_rules::register_flow::blocks(operation)
        .into_iter()
        .all(|block| block.iter().all(casts_nothing))
}

/// A position in an unfinished program.
#[derive(Debug, Clone, Copy)]
pub(super) struct Mark {
    prelude: usize,
    body: usize,
    last_known: u16,
}

/// Collects one program. The engine binds parameters by position
/// (`resolve_program_inputs`): validated targets first, in announcement
/// order, then the other parameters.
#[derive(Debug, Default, Clone)]
pub struct Emitter {
    next: u16,
    continuations: u16,
    prelude_end: usize,
    /// Reads placed before an earlier move of their object.
    last_known_reads: u16,
    /// Number of leading body operations known to read without changing state.
    initial_reads: usize,
    /// The program tests a condition and changes nothing.
    read_only: bool,
    /// A this-turn damage read can cross a life change. A damage
    /// proposal, decision, or nested block invalidates the binding.
    controller_damage: Option<Register>,
    /// Body offset of the first move of an announced target, by register.
    departures: BTreeMap<u16, usize>,
    /// Body offsets of moves whose IR results may be read later.
    pending_moves: BTreeMap<u32, usize>,
    /// The last exile of the source: its result, the depth of its block
    /// and its place there.
    source_exile: Option<(u32, usize, usize)>,
    /// The depth of the block of a pass of a loop, or zero.
    pass_depth: usize,
    targets: Vec<Register>,
    parameters: Vec<Register>,
    operations: Vec<Operation>,
    /// The end of an already complete program that owns its decisions.
    sole_end: Option<usize>,
    /// Open nested blocks, innermost last. `push` appends to the innermost.
    blocks: Vec<Vec<Operation>>,
    /// Simultaneous groups cannot publish a creation before the group commits.
    creation_group_depth: usize,
    capabilities: BTreeSet<Capability>,
    /// The values the program captures for an effect it creates.
    captures: Vec<CaptureSpec>,
    /// A rule reads all the damage that the resolving spell deals.
    reads_spell_damage: bool,
    /// A read is of the current state only if the instruction evaluator
    /// runs the program.
    awaits_cursor: std::cell::Cell<bool>,
    /// Each operation that another one took the place of, with what took it,
    /// in the order of the changes.
    replaced: Vec<(Operation, Vec<Operation>)>,
    /// The operations that replaced a remembered move of an earlier
    /// instruction.
    batch_reads: Vec<Operation>,
}

impl Emitter {
    /// Whether the program grants a permission to play cards already; with
    /// `gated`, one with a condition.
    pub(super) fn grants_play(&self, gated: bool) -> bool {
        let grant = |operation: &Operation| {
            matches!(operation, Operation::EmitPlayPermission { permission, .. }
                if !gated || permission.window.is_gated())
        };
        std::iter::once(&self.operations)
            .chain(&self.blocks)
            .any(|block| vizier_content_magic::any_operation(block, &grant))
    }

    /// Replace a source conversion and its independently lowered token
    /// proposal with the deployed conversion-success procedure.
    pub(super) fn convert_then_token(
        &mut self,
        source: Register,
        player: Register,
        branch: &[Operation],
    ) -> bool {
        use vizier_rules::{ActionKind, ProposalKind};
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || self.targets.as_slice() != [source]
            || !matches!(self.parameters.as_slice(), [p, definition] if *p == player
                && definition.value_type == ValueType::Definition)
            || !matches!(self.operations.as_slice(), [Operation::ApplyAction {
                kind: ActionKind::TransformObject, inputs, continuation_slot: None, item_bound: 1,
            }] if inputs.as_slice() == [source])
            || !matches!(branch, [
                Operation::ConstInt { out: count, value: 1 },
                Operation::ProposeEvent { kind: ProposalKind::CreateToken, inputs },
            ] if inputs.as_slice() == [self.parameters[1], player, *count])
        {
            return false;
        }
        let program = vizier_content_magic::convert_program::then_token();
        if program.parameters.as_slice() != [source, player, self.parameters[1]] {
            return false;
        }
        self.operations.clear();
        self.capabilities.clear();
        self.next = 5;
        self.emit_sole_program(program)
    }

    /// The deployed compound program consumes exactly the immediately preceding
    /// source conversion and the following guarded adapt amount.
    pub(super) fn convert_then_adapt(&mut self, source: Register, amount: i64) -> bool {
        use vizier_rules::ActionKind;
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || !self.parameters.is_empty()
            || self.targets.as_slice() != [source]
            || !matches!(self.operations.as_slice(), [Operation::ApplyAction {
                kind: ActionKind::TransformObject, inputs, continuation_slot: None, item_bound: 1,
            }] if inputs.as_slice() == [source])
        {
            return false;
        }
        let Some(program) = vizier_content_magic::convert_adapt_program::program(amount) else {
            return false;
        };
        if program.parameters.as_slice() != [source] {
            return false;
        }
        self.operations.clear();
        self.capabilities.clear();
        self.emit_sole_program(program)
    }
    /// This deployed resolver consumes the entire spell and its player slot.
    pub(super) fn controlled_hand_play(&mut self, player: Register) -> bool {
        use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS};
        if !self.validated_target_prefix(player) {
            return false;
        }
        self.operations.clear();
        self.capabilities = BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ControlPlayerToPlayChosenHandCard),
        ]);
        self.operations.push(Operation::ApplyAction {
            kind: ActionKind::ControlPlayerToPlayChosenHandCard,
            inputs: vec![player],
            continuation_slot: Some(0),
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        });
        self.sole_end = Some(self.operations.len());
        true
    }
    /// Install a deployed action whose parameter order is controller then target.
    pub(super) fn cloak_target_pile(&mut self, target: Register, mut program: Program) -> bool {
        if !self.validated_target_prefix(target)
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.targets.clear();
        self.parameters.clone_from(&program.parameters);
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.captures = program.captures;
        self.next = 9;
        self.continuations = 1;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// Replace the exact one-counter proposal with the runtime action that
    /// also installs its counter-dependent land type contribution.
    pub(super) fn countered_land_type(
        &mut self,
        target: Register,
        counter: crate::CounterKind,
        land: crate::BasicLandType,
    ) -> bool {
        use vizier_rules::{ActionKind, ProposalKind};
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || !self.parameters.is_empty()
            || self.targets.as_slice() != [target]
            || !matches!(self.operations.as_slice(), [
                Operation::ValidateTarget { target: validated, target_spec: 1 },
                Operation::ConstInt { out: amount, value: 1 },
                Operation::ConstInt { out: kind, value },
                Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs },
            ] if *validated == target && *value == counter.runtime_tag() && inputs.as_slice() == [target, *kind, *amount])
        {
            return false;
        }
        let mut next = Self::default();
        let bound = next.target(ValueType::Target);
        if bound != target {
            return false;
        }
        next.require(Capability::TargetValidation);
        next.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
        next.begin_body();
        let kind = next.constant(counter.runtime_tag());
        let land = next.constant(i64::from(land.runtime_bit()));
        next.require(Capability::CoreAction(
            ActionKind::MarkLandWithCounteredBasicLandType,
        ));
        next.push(Operation::ApplyAction {
            kind: ActionKind::MarkLandWithCounteredBasicLandType,
            inputs: vec![target, kind, land],
            continuation_slot: None,
            item_bound: 1,
        });
        *self = next;
        true
    }

    /// Hold a single damage proposal while its recipient-only riders are
    /// installed. The resolution planner must see those before lethal damage.
    pub(super) fn take_single_damage(&mut self, target: Register) -> Option<Operation> {
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || self.targets.as_slice() != [target]
            || self.operations.len() != self.prelude_end + 1
            || !matches!(self.operations.last(), Some(Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage, inputs,
            }) if inputs.len() == 2 && inputs[0] == target)
        {
            return None;
        }
        self.operations.pop()
    }
    /// Finish the separately checked target rule and delayed boundary using
    /// the scheduler's deployed capture layout.
    pub(super) fn target_attack_schedule(
        &mut self,
        target: Register,
        mut program: Program,
    ) -> bool {
        if !self.validated_target_prefix(target)
            || program.parameters.first() != Some(&target)
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.targets.clear();
        self.parameters.clone_from(&program.parameters);
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.captures = program.captures;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// Only one validated target precedes the resolution action.
    pub(super) fn validated_target_prefix(&self, target: Register) -> bool {
        self.body_is_empty()
            && self.captures.is_empty()
            && self.parameters.is_empty()
            && self.targets.as_slice() == [target]
            && matches!(self.operations.as_slice(), [Operation::ValidateTarget { target: validated, target_spec: 1 }] if *validated == target)
    }

    /// The scalar-name continuation owns the body after its one player target.
    pub(super) fn named_top(&mut self, player: Register, damage: Option<i64>) -> bool {
        let mut program = crate::compiler_value_choice::compare_top_card(damage);
        if !self.validated_target_prefix(player)
            || self.targets != program.parameters
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.next = if damage.is_some() { 13 } else { 12 };
        self.continuations = 1;
        self.prelude_end = 0;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// Replace one plain token proposal with the deployed receipt consumer.
    pub(super) fn attachment_counter_token(&mut self) -> Option<Register> {
        use vizier_rules::{ActionKind, MAXIMUM_BOUNDED_ITEMS, ProposalKind};
        if !self.blocks.is_empty() || !self.targets.is_empty() || !self.captures.is_empty() {
            return None;
        }
        let [definition, controller] = self.parameters.as_slice() else {
            return None;
        };
        let [
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs,
            },
        ] = self.operations.as_slice()
        else {
            return None;
        };
        if definition.value_type != ValueType::Definition
            || controller.value_type != ValueType::Player
            || inputs.as_slice() != [*definition, *controller, *count]
        {
            return None;
        }
        let mut next = Self::default();
        let source = next.parameter(ValueType::Object);
        let definition = next.parameter(ValueType::Definition);
        let controller = next.parameter(ValueType::Player);
        let excluded = next.parameter(ValueType::Object);
        next.require(Capability::CoreAction(
            ActionKind::CreateTokenWithAttachmentCounters,
        ));
        next.require(Capability::CreateTokenProposal);
        next.require(Capability::CounterChangeProposal);
        next.push(Operation::ApplyAction {
            kind: ActionKind::CreateTokenWithAttachmentCounters,
            inputs: vec![source, definition, controller, excluded],
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        });
        next.sole_end = Some(next.operations.len());
        *self = next;
        Some(excluded)
    }

    /// The deployed multi-target damage resolver uses two target parameters
    /// and one shared fixed amount. It owns the complete resolution program.
    pub(super) fn opponent_target_damage(
        &mut self,
        first: Register,
        second: Register,
        amount: i64,
    ) -> bool {
        let mut program = crate::compiler_effects::multi_targeted_damage(amount, 2);
        if !self.body_is_empty()
            || !self.captures.is_empty()
            || !self.parameters.is_empty()
            || self.targets.as_slice() != [first, second]
            || self.targets != program.parameters
            || !matches!(self.operations.as_slice(), [
                Operation::ValidateTarget { target: a, target_spec: 1 },
                Operation::ValidateTarget { target: b, target_spec: 2 },
            ] if *a == first && *b == second)
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.sole_end = Some(self.operations.len());
        true
    }
    pub(super) fn target_aura_reattachment(&mut self) -> bool {
        let mut program = vizier_content_magic::aura_reattachment::program();
        if !self.body_is_empty()
            || !self.blocks.is_empty()
            || !self.captures.is_empty()
            || !self.parameters.is_empty()
            || self.targets.as_slice() != &program.parameters[..1]
            || !matches!(self.operations.as_slice(), [Operation::ValidateTarget { target, target_spec: 1 }] if *target == self.targets[0])
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.parameters.push(program.parameters[1]);
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// The entry damage contract snapshots the host at the event. Promote
    /// the ordinary tap only when that host is the sole subject and no
    /// other operation, target, parameter or capture would be displaced.
    pub(super) fn entry_host_damage(&mut self, source: Register) -> bool {
        use vizier_rules::{ProposalKind, QueryKind};
        if !self.blocks.is_empty()
            || !self.targets.is_empty()
            || !self.captures.is_empty()
            || self.parameters.as_slice() != [source]
            || !matches!(self.operations.as_slice(),[
                Operation::Query{kind:QueryKind::AttachedObject,out:host,inputs:objects},
                Operation::AsTarget{out:target,input},
                Operation::ConstBool{out:tapped,value:true},
                Operation::ProposeEvent{kind:ProposalKind::TapState,inputs}
            ] if objects.as_slice()==[source] && input==host && inputs.as_slice()==[*target,*tapped])
        {
            return false;
        }
        let mut next = Self::default();
        next.parameter(ValueType::Object);
        next.parameter(ValueType::Player);
        if !next.emit_sole_program(
            vizier_content_magic::attached_entry_power_damage_program::program(true),
        ) {
            return false;
        }
        *self = next;
        true
    }

    /// The directed-attack action consumes two target values. Player target
    /// bindings normally use Player registers, so adapt the validated prelude
    /// only when it is exactly the action's documented two-slot contract.
    pub(super) fn directed_attack(&mut self, creature: Register, player: Register) -> bool {
        let program = vizier_content_magic::attack_player::program();
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || !self.parameters.is_empty()
            || self.targets.as_slice() != [creature, player]
            || creature != program.parameters[0]
            || player != Register::new(1, ValueType::Player)
            || !self.body_is_empty()
            || !matches!(self.operations.as_slice(),
                [Operation::ValidateTarget { target: a, target_spec: 1 },
                 Operation::ValidateTarget { target: b, target_spec: 2 }]
                if *a == creature && *b == player)
        {
            return false;
        }
        self.targets[1] = program.parameters[1];
        self.operations = program.operations[..program.operations.len() - 1].to_vec();
        self.capabilities = program.required_capabilities;
        self.sole_end = Some(self.operations.len());
        true
    }
    /// Promote the immediately preceding single damage proposal to the
    /// deployed receipt-and-restriction program, only for its exact prelude.
    pub(super) fn finish_damage_regeneration(&mut self, amount: i64) -> bool {
        let mut program = vizier_content_magic::damage_regeneration_program::program(amount);
        if !self.blocks.is_empty()
            || !self.captures.is_empty()
            || self
                .targets
                .iter()
                .chain(&self.parameters)
                .ne(&program.parameters)
            || self.operations.len() != 3
            || self.operations[..2] != program.operations[..2]
            || !matches!((&self.operations[2], &program.operations[2]),
                (Operation::ProposeEvent { kind: left, inputs: a },
                 Operation::ProposeEventWithResult { kind: right, inputs: b, .. }) if left == right && a == b)
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.next = 10;
        self.sole_end = Some(program.operations.len());
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        true
    }
    /// The linked prevention executor accepts exactly one target and one
    /// fixed shield, with no other effects or captures in the parent.
    pub(super) fn prevention_shield_operands(&self) -> Option<(Register, Register)> {
        if !self.blocks.is_empty() || !self.captures.is_empty() || !self.parameters.is_empty() {
            return None;
        }
        let [target] = self.targets.as_slice() else {
            return None;
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ConstInt { out: amount, value },
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreatePreventionShield,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = self.operations.as_slice()
        else {
            return None;
        };
        (*validated == *target && *value > 0 && inputs.as_slice() == [*target, *amount])
            .then_some((*target, *amount))
    }

    pub(super) fn promote_prevention_shield(
        &mut self,
        target: Register,
        amount: Register,
        counter: i64,
        ability: Register,
    ) {
        self.operations.pop();
        let kind = self.constant(counter);
        let per = self.constant(1);
        self.capabilities.remove(&Capability::CoreAction(
            vizier_rules::ActionKind::CreatePreventionShield,
        ));
        self.require(Capability::CoreAction(
            vizier_rules::ActionKind::PreventionShieldWithCounterRider,
        ));
        self.push(Operation::ApplyAction {
            kind: vizier_rules::ActionKind::PreventionShieldWithCounterRider,
            inputs: vec![target, amount, kind, per, ability],
            continuation_slot: None,
            item_bound: 1,
        });
    }

    /// A new register for a value an operation defines.
    pub fn register(&mut self, value_type: ValueType) -> Register {
        let register = Register::new(self.next, value_type);
        self.next += 1;
        register
    }

    /// Keep every register through `last` for operations that number their
    /// own, such as a selection prefix.
    pub(super) fn reserve_through(&mut self, last: u16) {
        self.next = self.next.max(last.saturating_add(1));
    }

    /// A parameter bound to the next announced target.
    pub fn target(&mut self, value_type: ValueType) -> Register {
        let register = self.register(value_type);
        self.targets.push(register);
        register
    }

    /// Library decisions retain the validated target through suspension.
    /// Query the player once from that target, keeping the player register
    /// distinct from the controller the frame supplies.
    pub(super) fn library_player_target(&mut self, player: Register) -> bool {
        if self.targets.as_slice() != [player]
            || player.value_type != ValueType::Player
            || !matches!(self.operations.as_slice(), [Operation::ValidateTarget { target, target_spec: 1 }] if *target == player)
            || !self.body_is_empty()
        {
            return false;
        }
        let target = self.register(ValueType::Target);
        self.targets[0] = target;
        self.operations[0] = Operation::ValidateTarget {
            target,
            target_spec: 1,
        };
        self.require(Capability::StateQuery);
        self.push_prelude(Operation::Query {
            out: player,
            kind: vizier_rules::QueryKind::TargetController,
            inputs: vec![target],
        });
        true
    }

    /// A parameter the engine binds from the frame, such as the controller.
    pub fn parameter(&mut self, value_type: ValueType) -> Register {
        let register = self.register(value_type);
        self.parameters.push(register);
        register
    }

    pub fn push(&mut self, operation: Operation) {
        if self.reading_initial_state()
            && matches!(
                &operation,
                Operation::ConstInt { .. }
                    | Operation::ConstBool { .. }
                    | Operation::ConstSubtype { .. }
                    | Operation::Query { .. }
                    | Operation::ResolveRegion { .. }
                    | Operation::Select { .. }
                    | Operation::SelectMatching { .. }
                    | Operation::CountMoves { .. }
                    | Operation::AggregateObjects { .. }
                    | Operation::CheckedSubtractFloorZero { .. }
                    | Operation::CheckedAdd { .. }
                    | Operation::CheckedSubtract { .. }
                    | Operation::CheckedNegate { .. }
                    | Operation::IntegerFunction { .. }
                    | Operation::CheckedDivide { .. }
                    | Operation::CheckedMultiply { .. }
                    | Operation::CompareInt { .. }
            )
        {
            self.initial_reads += 1;
        }
        if self.controller_damage.is_some()
            && !matches!(
                &operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::LifeChange,
                    ..
                }
            )
        {
            self.controller_damage = None;
        }
        self.blocks
            .last_mut()
            .unwrap_or(&mut self.operations)
            .push(operation);
    }

    pub(super) fn remember_controller_damage(&mut self, amount: Register) {
        self.controller_damage = Some(amount);
    }

    pub(super) fn controller_damage(&self) -> Option<Register> {
        // Only reuse a read across a life change in the same straight-line body.
        (self.blocks.is_empty()
            && self.operations.len() == self.prelude_end + self.initial_reads + 1)
            .then_some(self.controller_damage)
            .flatten()
    }

    /// The body has entered a single conditional branch immediately
    /// after testing when this spell was cast. Its consumer will also
    /// validate the guard register and the complete capture sequence.
    pub(super) fn in_cast_timing_branch(&self) -> bool {
        self.blocks.len() == 1
            && matches!(
                self.operations.last(),
                Some(Operation::Query {
                    kind: vizier_rules::QueryKind::SpellCastDuringOwnMainPhase,
                    ..
                })
            )
    }

    pub(super) fn enter_creation_group(&mut self) {
        self.creation_group_depth += 1;
    }

    pub(super) fn leave_creation_group(&mut self) {
        self.creation_group_depth -= 1;
    }

    /// Start a nested block, such as the body of a loop. Prelude reads
    /// still go to the program's prelude.
    pub fn open_block(&mut self) {
        self.blocks.push(Vec::new());
    }

    /// Take what the innermost block got after its first `held` operations.
    pub(super) fn take_since(&mut self, held: usize) -> Vec<Operation> {
        let block = self.blocks.last_mut().unwrap_or(&mut self.operations);
        block.split_off(held)
    }

    /// Put back taken operations as they are.
    pub(super) fn put_back(&mut self, operations: Vec<Operation>) {
        let block = self.blocks.last_mut().unwrap_or(&mut self.operations);
        block.extend(operations);
    }

    /// What the innermost block holds so far.
    pub(super) fn current_block(&self) -> &[Operation] {
        self.blocks.last().unwrap_or(&self.operations)
    }

    /// Whether no nested block is open.
    pub(super) fn at_root(&self) -> bool {
        self.blocks.is_empty()
    }

    /// The operations of the innermost open block.
    pub fn close_block(&mut self) -> Vec<Operation> {
        self.blocks.pop().expect("an open block")
    }

    /// End the frame's own operations, such as target validation. The body
    /// follows them.
    pub fn begin_body(&mut self) {
        self.prelude_end = self.operations.len();
        self.initial_reads = 0;
    }

    /// The connive continuation reads targets directly, not their object projection.
    pub(super) fn discard_unused_target_projection(
        &mut self,
        targets: Register,
        objects: Register,
    ) -> bool {
        if self.body_is_empty()
            && self.captures.is_empty()
            && objects.index.checked_add(1) == Some(self.next)
            && matches!(self.operations.as_slice(), [
                Operation::Select { out, selector: vizier_rules::SelectorKind::LegalTargets, .. },
                Operation::Select { .. },
            ] if *out == targets)
            && matches!(self.operations.last(), Some(Operation::Select {
                out, selector: vizier_rules::SelectorKind::ObjectsFromTargets, inputs, ..
            }) if *out == objects && inputs.as_slice() == [targets])
        {
            self.operations.pop();
            self.prelude_end -= 1;
            self.next -= 1;
            true
        } else {
            false
        }
    }

    /// The deployed recipient continuation replays only this public prefix.
    pub(super) fn connive_group_prefix(&self, targets: Register) -> bool {
        matches!(self.operations.as_slice(), [
            Operation::Select { out, selector: vizier_rules::SelectorKind::LegalTargets, .. },
            Operation::ConstInt { value: 1, .. },
            Operation::ForEach { collection, operations, .. },
        ] if *out == targets && *collection == targets && matches!(operations.as_slice(), [
            Operation::Query { kind: vizier_rules::QueryKind::TargetController, .. },
            Operation::ApplyAction { kind: vizier_rules::ActionKind::Connive, .. },
        ]))
    }

    /// Every read of a program without effects sees one game state, also in
    /// a branch or a loop.
    pub(super) fn read_only(&mut self) {
        self.read_only = true;
    }

    /// Start a loop that only reads. When the program has changed nothing,
    /// its reads see the state at its start (rule 608.2h).
    pub(super) fn begin_reading(&mut self) -> (bool, usize) {
        let mark = (self.read_only, self.initial_reads);
        self.read_only = self.reading_initial_state();
        mark
    }

    /// End that loop. It is one more read of the program.
    pub(super) fn end_reading(&mut self, (read_only, initial_reads): (bool, usize)) {
        let initial = self.read_only;
        self.read_only = read_only;
        self.initial_reads = initial_reads;
        if initial && self.blocks.is_empty() {
            self.initial_reads = self.operations.len() - self.prelude_end;
        }
    }

    /// The instructions before this point, when no block encloses it.
    pub(super) fn top_level(&self) -> Option<&[Operation]> {
        self.blocks.is_empty().then_some(self.operations.as_slice())
    }

    /// Every instruction before this point, also those of the parents of an
    /// open block.
    pub(super) fn earlier(&self) -> impl Iterator<Item = &Operation> {
        self.operations.iter().chain(self.blocks.iter().flatten())
    }

    /// The program tests a condition and changes nothing, so every read in
    /// it sees the same game state.
    pub(super) const fn reads_only(&self) -> bool {
        self.read_only
    }

    /// Record a read that only the instruction evaluator makes current.
    pub(super) fn read_through_cursor(&self) {
        self.awaits_cursor.set(true);
    }

    pub(super) fn awaits_cursor(&self) -> bool {
        self.awaits_cursor.get()
    }

    /// No earlier effect or enclosing block can invalidate an initial read.
    pub(super) fn reading_initial_state(&self) -> bool {
        self.read_only
            || self.blocks.is_empty()
                && self.prelude_end + self.initial_reads == self.operations.len()
    }

    /// The staged evaluator commits the first life change before it reads
    /// this turn's gain total. Subsequent arithmetic may reuse the total.
    pub(super) fn after_life_change(&self, player: Register) -> bool {
        if !self.blocks.is_empty() {
            return false;
        }
        let Some(
            [
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::LifeChange,
                    inputs,
                },
                rest @ ..,
            ],
        ) = self.operations.get(self.prelude_end + self.initial_reads..)
        else {
            return false;
        };
        matches!(inputs.as_slice(), [recipient, _] if *recipient == player)
            && rest.iter().all(|op| {
                matches!(op, Operation::Query {
                    kind: vizier_rules::QueryKind::PlayerLifeGainedThisTurn,
                    inputs,
                    ..
                } if inputs.as_slice() == [player])
                    || matches!(
                        op,
                        Operation::ConstInt { .. }
                            | Operation::CheckedMultiply { .. }
                            | Operation::CheckedNegate { .. }
                            | Operation::IntegerFunction { .. }
                    )
            })
    }

    /// Whether the body so far only reads and creates continuous effects.
    /// Neither can produce an event that a later created trigger would have
    /// to miss (rule 603.7a). Operations not named here are refused.
    pub(super) fn only_continuous_creation(&self) -> bool {
        self.blocks.is_empty() && self.operations[self.prelude_end..].iter().all(silent)
    }

    /// Whether the body so far, with its open branches, cast no spell, so a
    /// later created trigger that watches casts has missed none.
    pub(super) fn casts_no_spell(&self) -> bool {
        self.operations[self.prelude_end..]
            .iter()
            .chain(self.blocks.iter().flatten())
            .all(casts_nothing)
    }

    /// Whether the body so far can have tapped no permanent, so that a later
    /// created trigger on becoming tapped sees no earlier tap (rule 603.7a).
    /// A destruction taps only a regenerated permanent. Actions not named
    /// here are refused.
    pub(super) fn only_destroys(&self) -> bool {
        self.blocks.is_empty()
            && self.operations[self.prelude_end..].iter().all(|operation| {
                silent(operation)
                    || matches!(
                        operation,
                        Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::DestroyObject
                                | vizier_rules::ActionKind::DestroyObjects,
                            ..
                        }
                    )
            })
    }

    /// Whether the body so far moved no permanent. A created trigger that
    /// watches one object can follow damage, counters and other changes in
    /// place, since state-based actions wait for the resolution to end (rules
    /// 603.7c and 704.3). Operations not named here are refused, except
    /// `card_moves`, which moved only cards that were no permanents.
    pub(super) fn keeps_permanents(&self, card_moves: &[Operation]) -> bool {
        self.changes_in_place(true, card_moves)
    }

    /// The same, without damage. A created damage watcher must miss nothing
    /// that its own resolution dealt before it existed (rule 603.7a).
    pub(super) fn deals_no_damage(&self) -> bool {
        self.changes_in_place(false, &[])
    }

    fn changes_in_place(&self, damage: bool, card_moves: &[Operation]) -> bool {
        fn in_place(operation: &Operation, damage: bool, card_moves: &[Operation]) -> bool {
            if let Operation::ForEach { operations, .. }
            | Operation::Simultaneous { operations, .. } = operation
            {
                return operations
                    .iter()
                    .all(|inner| in_place(inner, damage, card_moves));
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return then_operations
                    .iter()
                    .chain(else_operations)
                    .all(|inner| in_place(inner, damage, card_moves));
            }
            silent(operation)
                || card_moves.contains(operation)
                || matches!(
                    operation,
                    Operation::LoadCapture { .. }
                        | Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::LifeChange
                                | vizier_rules::ProposalKind::Draw
                                | vizier_rules::ProposalKind::CounterChange
                                | vizier_rules::ProposalKind::CreateToken
                                | vizier_rules::ProposalKind::TapState,
                            ..
                        }
                        | Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::SetObjectTapped
                            // Phasing is no departure (rule 702.26d).
                            | vizier_rules::ActionKind::Phasing
                            // A choice changes nothing, and a discard moves
                            // only cards of a hand.
                            | vizier_rules::ActionKind::ObjectSelection
                            | vizier_rules::ActionKind::DiscardChosen,
                            ..
                        }
                )
                || damage
                    && matches!(
                        operation,
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::Damage,
                            ..
                        } | Operation::ApplyAction {
                            kind: vizier_rules::ActionKind::Fight,
                            ..
                        }
                    )
        }
        self.effects()
            .all(|operation| in_place(operation, damage, card_moves))
    }

    /// Whether nothing the body has emitted, also in each open block, changes
    /// state.
    /// A choice of objects asks a player and changes nothing.
    pub(super) fn only_reads_or_chooses(&self) -> bool {
        fn reads(operation: &Operation, choice: vizier_rules::ActionKind) -> bool {
            if let Operation::ForEach { operations, .. } = operation {
                return operations.iter().all(|operation| reads(operation, choice));
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return then_operations
                    .iter()
                    .chain(else_operations)
                    .all(|operation| reads(operation, choice));
            }
            if let Operation::ApplyAction { kind, .. } = operation {
                // A look moves nothing either (rule 701.20e).
                return *kind == choice
                    || matches!(
                        kind,
                        vizier_rules::ActionKind::InspectObject
                            | vizier_rules::ActionKind::InspectHand
                    );
            }
            // A reveal moves nothing, a stored choice is only read and a
            // decision changes nothing.
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Reveal,
                    ..
                } | Operation::LoadCapture { .. }
                    | Operation::Choose { .. }
            ) || silent(operation)
        }
        self.effects()
            .all(|operation| reads(operation, vizier_rules::ActionKind::ObjectSelection))
    }

    /// A later damage instruction would widen the rule that was just stated.
    pub(super) fn read_spell_damage(&mut self) {
        self.reads_spell_damage = true;
    }

    #[must_use]
    pub(super) fn reads_spell_damage(&self) -> bool {
        self.reads_spell_damage
    }

    /// The damage proposals that the program states, in whatever block.
    pub(super) fn damage_proposals(&self) -> usize {
        fn count(operation: &Operation) -> usize {
            // The parts of one damage event are dealt at once.
            if let Operation::Simultaneous { operations, .. } = operation {
                return operations.iter().map(count).sum::<usize>().min(1);
            }
            if let Operation::ForEach { operations, .. } = operation {
                return operations.iter().map(count).sum();
            }
            if let Operation::If {
                then_operations,
                else_operations,
                ..
            } = operation
            {
                return then_operations
                    .iter()
                    .chain(else_operations)
                    .map(count)
                    .sum();
            }
            usize::from(matches!(
                operation,
                Operation::ProposeEvent {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                } | Operation::ProposeEventWithResult {
                    kind: vizier_rules::ProposalKind::Damage,
                    ..
                }
            ))
        }
        self.operations
            .iter()
            .chain(self.blocks.iter().flatten())
            .map(count)
            .sum()
    }

    /// Whether no body instruction has emitted an operation or opened a block.
    #[must_use]
    pub fn body_is_empty(&self) -> bool {
        self.blocks.is_empty() && self.operations.len() == self.prelude_end
    }

    /// Whether an action of this kind is already in the body.
    pub(super) fn applies(&self, wanted: vizier_rules::ActionKind) -> bool {
        self.operations
            .iter()
            .chain(self.blocks.iter().flatten())
            .any(|operation| matches!(operation, Operation::ApplyAction { kind, .. } if *kind == wanted))
    }

    /// Whether the body holds nothing yet, in the open block and around it.
    pub(super) fn nothing_precedes(&self) -> bool {
        self.operations.len() == self.prelude_end && self.blocks.iter().all(Vec::is_empty)
    }

    /// Whether the body so far only reads and asks, so no zone has changed.
    pub(super) fn changes_nothing_yet(&self) -> bool {
        self.operations[self.prelude_end..]
            .iter()
            .chain(self.blocks.iter().flatten())
            .all(|operation| {
                vizier_rules::choice_prefix::read_only(operation)
                    || matches!(
                        operation,
                        Operation::Choose { .. }
                            // A die roll, a reveal and a selection change no zone.
                            | Operation::ProposeEvent {
                                kind: vizier_rules::ProposalKind::Reveal,
                                ..
                            }
                            | Operation::ApplyAction {
                                kind: vizier_rules::ActionKind::RollDie
                                    | vizier_rules::ActionKind::RollKeepHighest
                                    | vizier_rules::ActionKind::ObjectSelection
                                    | vizier_rules::ActionKind::PlayersObjectSelection,
                                ..
                            }
                    )
            })
    }

    /// A hand discard cannot change the library order before a top read.
    pub(super) fn only_discarded_hand(&self, player: Register) -> bool {
        self.blocks.is_empty()
            && self.captures.is_empty()
            && matches!(self.operations.as_slice(), [Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DiscardHand, inputs,
                continuation_slot: None, ..
            }] if inputs.as_slice() == [player])
    }

    /// An optional body may reserve a payment before emitting any effects.
    pub(super) fn empty_optional_body(&self) -> bool {
        self.operations.len() == self.prelude_end
            && self.blocks.len() == 1
            && self.blocks[0].is_empty()
    }

    /// Rule 122.8. A group of up to one legal target needs a loop so
    /// choosing none leaves the counter bag untouched. The executor reads
    /// targets directly and binds the former permanent before the ability.
    pub(super) fn duplicate_to_group(&mut self, targets: Register, objects: Register) -> bool {
        use vizier_rules::SelectorKind;
        let [ability] = self.parameters.as_slice() else {
            return false;
        };
        if !self.body_is_empty()
            || !self.targets.is_empty()
            || !self.captures.is_empty()
            || self.sole_end.is_some()
            || ability.value_type != ValueType::Ability
            || self.capabilities != BTreeSet::from([Capability::CandidateSelection])
        {
            return false;
        }
        let [
            Operation::ConstInt {
                out: slot,
                value: 1,
            },
            Operation::Select {
                out: selected,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: selection,
                maximum: 1,
            },
            Operation::Select {
                out: projection,
                selector: SelectorKind::ObjectsFromTargets,
                inputs,
                maximum: 1,
            },
        ] = self.operations.as_slice()
        else {
            return false;
        };
        if selection != &[*ability, *slot]
            || *selected != targets
            || *projection != objects
            || inputs != &[targets]
        {
            return false;
        }
        let program = vizier_content_magic::duplicate_departed_counters_target_group_program();
        let mut emitted = Self::default();
        for param in &program.parameters {
            emitted.parameter(param.value_type);
        }
        if !emitted.emit_sole_program(program) {
            return false;
        }
        *self = emitted;
        true
    }

    /// Append the canonical choice and transfer after its exact target prelude.
    pub(super) fn append_chosen_counter_move(&mut self) -> bool {
        let mut program = vizier_content_magic::move_chosen_counter_program();
        if !self.body_is_empty()
            || self.sole_end.is_some()
            || !self.captures.is_empty()
            || self
                .targets
                .iter()
                .chain(&self.parameters)
                .ne(&program.parameters)
            || self.operations.as_slice() != &program.operations[..2]
            || self.capabilities != BTreeSet::from([Capability::TargetValidation])
        {
            return false;
        }
        program.operations.pop();
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.next = 6;
        self.continuations = 1;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// Whether the next operation will be the first in the program.
    pub(super) fn program_is_empty(&self) -> bool {
        self.blocks.is_empty() && self.operations.is_empty()
    }

    /// Only the frame's target legality checks precede the next instruction.
    pub(super) fn target_validation_only(&self) -> bool {
        self.body_is_empty()
            && self.operations.len() == self.targets.len()
            && self
                .operations
                .iter()
                .zip(&self.targets)
                .all(|(operation, target)| {
                    matches!(operation, Operation::ValidateTarget { target: actual, .. } if actual == target)
                })
    }

    /// A separately resolved payment consequence may be lowered in one empty
    /// block; its caller must validate the resulting continuation before use.
    pub(super) fn blight_site_empty(&self) -> bool {
        self.body_is_empty()
            || (self.operations.is_empty() && self.blocks.len() == 1 && self.blocks[0].is_empty())
    }

    /// A single positive draw with only the controller as an input.
    pub(super) fn controller_draw(&self) -> Option<(Register, i64)> {
        let [player] = self.parameters.as_slice() else {
            return None;
        };
        if !self.blocks.is_empty()
            || !self.targets.is_empty()
            || player.value_type != ValueType::Player
            || !self.captures.is_empty()
            || self.sole_end.is_some()
        {
            return None;
        }
        let [
            Operation::ConstInt { out, value },
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Draw,
                inputs,
            },
        ] = self.operations.as_slice()
        else {
            return None;
        };
        if inputs.as_slice() != [*player, *out]
            || *value <= 0
            || self.capabilities != BTreeSet::from([Capability::DrawProposal])
        {
            return None;
        }
        Some((*player, *value))
    }

    /// The existing blight continuation decoder accepts a single value-free
    /// draw prefix. Rebuild that emitted prefix in its canonical register order.
    pub(super) fn append_blight_after_draw(&mut self, amount: u16, player: Register) -> bool {
        let Some((controller, value)) = self.controller_draw() else {
            return false;
        };
        if player != controller {
            return false;
        }
        let Some(mut program) = vizier_content_magic::blight_program(
            amount,
            ProgramKind::TriggerResolution,
            Some(value),
        ) else {
            return false;
        };
        program.operations.pop();
        self.operations = program.operations;
        self.capabilities = program.required_capabilities;
        self.next = 3;
        self.continuations = 1;
        self.sole_end = Some(self.operations.len());
        true
    }

    /// Append operations that a shared builder numbered from the next free
    /// register, and reserve the registers that they define.
    pub(super) fn push_numbered(&mut self, operations: Vec<Operation>) {
        for operation in operations {
            if let Some(out) = vizier_rules::register_flow::defines(&operation) {
                self.next = self.next.max(out.index + 1);
            }
            self.push(operation);
        }
    }

    /// An operation that runs after the frame's operations and before the
    /// body's first effect, such as a read of an announced target.
    pub fn push_prelude(&mut self, operation: Operation) {
        self.operations.insert(self.prelude_end, operation);
        self.prelude_end += 1;
    }

    /// A move can make its target unavailable to subsequent instructions.
    /// Save the body offset so later prelude insertions cannot shift it.
    pub fn mark_departure(&mut self, object: Register) {
        self.departures
            .entry(object.index)
            .or_insert(self.operations.len() - self.prelude_end);
    }

    /// Note that the instruction after `mark` moved the members of a set. A
    /// move in an open block has no position in the body.
    pub(super) fn mark_departure_since(&mut self, object: Register, mark: Mark) {
        if self.blocks.is_empty() {
            self.departures.entry(object.index).or_insert(mark.body);
        }
    }

    /// Whether an earlier instruction created a continuous effect, which can
    /// change who controls a permanent.
    pub(super) fn created_effect(&self) -> bool {
        self.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    ..
                }
            )
        })
    }

    /// Whether an earlier instruction moved any object.
    pub(super) fn departed_any(&self) -> bool {
        !self.departures.is_empty()
    }

    /// Whether each earlier operation is known to leave in its zone every
    /// object that is none of `named`, nor the object or one-member set read
    /// from one of them. The work is linear in the body.
    pub(super) fn moves_only(&self, named: &[Register]) -> bool {
        let mut known = named.iter().map(|register| register.index).collect();
        self.departures
            .keys()
            .all(|index| named.iter().any(|register| register.index == *index))
            && self.operations[self.prelude_end..]
                .iter()
                .chain(self.blocks.iter().flatten())
                .all(|operation| moves_no_other(operation, &mut known))
    }

    /// Whether an earlier instruction moved `object`.
    pub(super) fn departed(&self, object: Register) -> bool {
        self.departures.contains_key(&object.index)
    }

    /// Whether the first instruction that changes something moves `object`.
    pub(super) fn departs_first(&self, object: Register) -> bool {
        self.departures
            .get(&object.index)
            .is_some_and(|offset| *offset <= self.initial_reads)
    }

    /// Whether the first operation that changes something moves one of
    /// `objects`, an object that was read from one of them, or each member
    /// of a set of them. A read of the object as the body starts is then its
    /// last known information (rule 608.2h). The work is linear in the body.
    pub(super) fn first_effect_moves(&self, objects: &[Register]) -> bool {
        let mut names = objects.iter().map(|object| object.index).collect();
        let start = (self.prelude_end + self.initial_reads).min(self.operations.len());
        first_move::first_change(&self.operations[start..], &mut names) == Some(true)
    }

    /// Everything the body has emitted, also in each open block.
    pub(super) fn effects(&self) -> impl Iterator<Item = &Operation> {
        self.operations[self.prelude_end..]
            .iter()
            .chain(self.blocks.iter().flatten())
    }

    /// The end of the prelude and of the body, to find what a later step
    /// emits.
    pub(super) fn mark(&self) -> Mark {
        Mark {
            prelude: self.prelude_end,
            body: self.effects().count(),
            last_known: self.last_known_reads,
        }
    }

    /// The reads and effects emitted since the mark, early reads included.
    /// `None` if a read moved to a point before the mark (rule 608.2h).
    pub(super) fn emitted_since(&self, mark: Mark) -> Option<impl Iterator<Item = &Operation>> {
        (self.last_known_reads == mark.last_known).then(|| {
            self.operations[mark.prelude.min(self.prelude_end)..self.prelude_end]
                .iter()
                .chain(self.effects().skip(mark.body))
        })
    }

    /// Put another operation in the place of the one operation since the
    /// mark, outside every block, for which `with` gives one. False without
    /// exactly one such operation.
    pub(super) fn replace_sole_since(
        &mut self,
        mark: Mark,
        with: impl Fn(&Operation) -> Option<Operation>,
    ) -> bool {
        let start = self.prelude_end.saturating_add(mark.body);
        let mut found = self
            .operations
            .iter()
            .enumerate()
            .skip(start)
            .filter_map(|(at, operation)| with(operation).map(|new| (at, new)));
        let (Some((at, new)), None) = (found.next(), found.next()) else {
            return false;
        };
        self.replaced
            .push((self.operations[at].clone(), vec![new.clone()]));
        self.operations[at] = new;
        true
    }

    /// A nested counter cannot supply a straight-line last-known read.
    pub(super) fn mark_straight_departure(&mut self, object: Register) {
        if self.blocks.is_empty() {
            self.mark_departure(object);
        }
    }

    /// Rule 608.2h. Preserve the last value just before a zone change,
    /// including earlier changes during this resolution. A value on an
    /// object that hasn't moved is read at the instruction using it.
    pub fn read_property(&mut self, object: Register, query: Operation) {
        self.read_properties(object, vec![query]);
    }

    /// The same rule for a value that needs more than one read operation.
    pub(super) fn read_properties(&mut self, object: Register, reads: Vec<Operation>) {
        if let Some(&offset) = self.departures.get(&object.index) {
            self.last_known_reads = self.last_known_reads.saturating_add(1);
            let count = reads.len();
            let start = self.prelude_end + offset;
            self.operations.splice(start..start, reads);
            for position in self.pending_moves.values_mut() {
                if *position >= offset {
                    *position += count;
                }
            }
            for position in self.departures.values_mut() {
                if *position >= offset {
                    *position += count;
                }
            }
        } else {
            let initial = self.reading_initial_state() && !self.read_only;
            for read in reads {
                self.push(read);
            }
            // A conversion between reads changes nothing either.
            if initial && self.blocks.is_empty() {
                self.initial_reads = self.operations.len() - self.prelude_end;
            }
        }
    }

    /// The operation at `index` of the root (depth 0) or of an open block.
    fn nested_mut(&mut self, depth: usize, index: usize) -> Option<&mut Operation> {
        match depth.checked_sub(1) {
            Some(block) => self.blocks.get_mut(block)?,
            None => &mut self.operations,
        }
        .get_mut(index)
    }

    /// Upgrade only the identified operation, in the current block or one
    /// that encloses it. Its output is populated from the corresponding
    /// committed event before resuming.
    pub(super) fn removal_receipt(&mut self, delta: Register) -> Option<Register> {
        use vizier_rules::ProposalKind;
        let names = |op: &Operation| {
            matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::CounterChange, inputs }
            | Operation::ProposeEventWithResult { kind: ProposalKind::CounterChange, inputs, .. }
            if matches!(inputs.as_slice(), [_, _, amount] if *amount == delta))
        };
        let (depth, index) = std::iter::once(&self.operations)
            .chain(&self.blocks)
            .enumerate()
            .find_map(|(depth, block)| block.iter().position(names).map(|index| (depth, index)))?;
        if let Operation::ProposeEventWithResult { out, .. } = self.nested_mut(depth, index)? {
            return Some(*out);
        }
        let out = self.register(ValueType::Int);
        let operation = self.nested_mut(depth, index)?;
        let Operation::ProposeEvent { kind, inputs } = operation else {
            return None;
        };
        *operation = Operation::ProposeEventWithResult {
            out,
            kind: *kind,
            inputs: std::mem::take(inputs),
        };
        Some(out)
    }

    /// Make the identified damage proposal return its result, as a proposal
    /// of the program itself with one recipient and one amount can.
    pub(super) fn damage_result(&mut self, made: &Operation) -> Option<(Register, Operation)> {
        let index = self.operations.iter().position(|op| op == made)?;
        if let Operation::ProposeEventWithResult { out, .. } = made {
            return Some((*out, made.clone()));
        }
        if !matches!(made, Operation::ProposeEvent { inputs, .. } if inputs.len() == 2) {
            return None;
        }
        let out = self.register(ValueType::DamageResult);
        let Operation::ProposeEvent { kind, inputs } = made.clone() else {
            return None;
        };
        let proposal = Operation::ProposeEventWithResult { out, kind, inputs };
        self.operations[index] = proposal.clone();
        Some((out, proposal))
    }

    /// Keep the objects that the identified token creation creates. Only an
    /// instruction of the program itself qualifies: a group commits its
    /// creations together at its end.
    pub(super) fn creation_receipt(&mut self, creation: &[Register]) -> Option<Register> {
        self.token_result(creation, false)
    }

    /// A conditional delay in the same branch reads that branch's own
    /// creation. Never descend into another branch or a simultaneous group.
    pub(super) fn local_creation_receipt(&mut self, creation: &[Register]) -> Option<Register> {
        self.token_result(creation, true)
    }

    /// A conditional reads a creation in its immediately enclosing branch.
    /// The caller verifies that all open blocks are conditional branches.
    pub(super) fn enclosing_branch_creation_receipt(
        &mut self,
        creation: &[Register],
    ) -> Option<Register> {
        if self.creation_group_depth != 0 || self.depth() < 2 {
            return None;
        }
        self.token_result_at(creation, self.depth() - 1, true)
    }

    fn token_result(&mut self, creation: &[Register], local: bool) -> Option<Register> {
        let depth = if local { self.depth() } else { 0 };
        self.token_result_at(creation, depth, local)
    }

    fn token_result_at(
        &mut self,
        creation: &[Register],
        depth: usize,
        unique: bool,
    ) -> Option<Register> {
        use vizier_rules::ProposalKind;
        let block = if depth == 0 {
            self.operations.as_slice()
        } else {
            &self.blocks[depth - 1]
        };
        let mut matching = block.iter().enumerate().filter(|(_, op)| {
            matches!(op,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                inputs,
            }
            | Operation::ProposeEventWithResult {
                kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
                inputs,
                ..
            } if inputs.as_slice() == creation)
        });
        let (index, maker) = matching.next()?;
        if unique && matching.next().is_some() {
            return None;
        }
        if let Operation::ProposeEventWithResult { out, .. } = maker {
            return Some(*out);
        }
        let out = self.register(ValueType::ObjectSet);
        let op = if depth == 0 {
            &mut self.operations[index]
        } else {
            &mut self.blocks[depth - 1][index]
        };
        let Operation::ProposeEvent { kind, inputs } = op else {
            return None;
        };
        *op = Operation::ProposeEventWithResult {
            out,
            kind: *kind,
            inputs: std::mem::take(inputs),
        };
        Some(out)
    }

    pub fn changes_counters(&self) -> bool {
        self.capabilities
            .contains(&Capability::CounterChangeProposal)
    }

    pub fn pending_moves(&self) -> BTreeSet<u32> {
        self.pending_moves.keys().copied().collect()
    }

    pub fn restore_pending_moves(&mut self, pending: &BTreeSet<u32>) {
        self.pending_moves
            .retain(|result, _| pending.contains(result));
    }

    /// Remember the just-emitted move without changing its program unless read.
    pub fn remember_move(&mut self, result: u32) -> bool {
        if !self.blocks.is_empty() {
            return false;
        }
        let offset = self.operations.len() - self.prelude_end - 1;
        if let std::collections::btree_map::Entry::Vacant(entry) = self.pending_moves.entry(result)
        {
            entry.insert(offset);
            true
        } else {
            false
        }
    }

    /// Remember the just-emitted exile of the source, in any block, for a
    /// transformed return that reads its result (rule 712.14).
    pub(super) fn note_source_exile(&mut self, result: u32) {
        self.source_exile = self
            .current_block()
            .len()
            .checked_sub(1)
            .map(|place| (result, self.blocks.len(), place));
    }

    /// Consume the exile of `target` that `result` names, if it is still the
    /// last operation of this block.
    pub(super) fn take_source_exile(&mut self, result: u32, target: Register) -> bool {
        let here = self
            .current_block()
            .len()
            .checked_sub(1)
            .map(|place| (result, self.blocks.len(), place));
        if here.is_none()
            || self.source_exile != here
            || !matches!(self.current_block().last(), Some(Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove, inputs,
            }) if inputs.first() == Some(&target))
        {
            return false;
        }
        self.source_exile = None;
        self.blocks.last_mut().unwrap_or(&mut self.operations).pop();
        true
    }

    /// The object operand of the unread move that a result remembers.
    pub(super) fn pending_move_subject(&self, result: u32) -> Option<Register> {
        let offset = *self.pending_moves.get(&result)?;
        let Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs,
        } = self.operations.get(self.prelude_end + offset)?
        else {
            return None;
        };
        inputs.first().copied()
    }

    /// Replace a still-unread move with a single linked procedure.
    /// Never move a return across another operation or into a branch.
    pub(super) fn take_last_move(&mut self, result: u32, target: Register) -> bool {
        let Some(offset) = self.pending_moves.get(&result) else {
            return false;
        };
        if !self.blocks.is_empty()
            || self.prelude_end + offset + 1 != self.operations.len()
            || !matches!(self.operations.last(), Some(Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::ZoneMove, inputs,
            }) if inputs.first() == Some(&target))
        {
            return false;
        }
        self.pending_moves.remove(&result);
        self.operations.pop();
        true
    }

    /// Consume the exact ordinary move and retain its checked operands.
    pub(super) fn take_last_move_operands(
        &mut self,
        result: u32,
        target: Register,
    ) -> Option<Vec<Register>> {
        let Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs,
        } = self.operations.last()?
        else {
            return None;
        };
        let [object, _, _] = inputs.as_slice() else {
            return None;
        };
        if *object != target {
            return None;
        }
        let operands = inputs.clone();
        self.take_last_move(result, target).then_some(operands)
    }

    /// Name the player who may look at the cards of the face-down exile that
    /// loaded `arrivals`. Linear in the program.
    pub(super) fn set_exile_viewer(&mut self, arrivals: Register, viewer: Register) -> bool {
        let blocks = self.blocks.iter_mut().chain([&mut self.operations]);
        for block in blocks {
            let Some(tag) = block.iter().find_map(|operation| {
                if let Operation::LoadCapture { out, capture_tag } = operation
                    && *out == arrivals
                {
                    Some(*capture_tag)
                } else {
                    None
                }
            }) else {
                continue;
            };
            for operation in block {
                if let Operation::ProposeEventWithResult { out, inputs, .. } = operation
                    && vizier_rules::zone_move_arrivals_capture(*out)
                        .is_some_and(|capture| capture.tag == tag)
                    && let Some(slot) = inputs.get_mut(5)
                {
                    // A granted foretell cost already identifies its viewer.
                    // Replacing it would silently discard the cast permission.
                    if slot.value_type == ValueType::Int {
                        return false;
                    }
                    *slot = viewer;
                    return true;
                }
            }
            return false;
        }
        false
    }

    /// A single receipt for the actual arrivals, including replacements,
    /// regardless of how many legal objects remain in the set (400.7).
    pub(super) fn move_arrivals(
        &mut self,
        set: Register,
        region: Register,
        controller: Register,
        owner_control: Option<Register>,
    ) -> Option<([Operation; 3], Register)> {
        let no = self.register(ValueType::Bool);
        let receipt = self.register(ValueType::ObjectSet);
        let arrivals = self.register(ValueType::ObjectSet);
        let capture = vizier_rules::zone_move_arrivals_capture(receipt)?;
        self.capture(capture);
        self.require(Capability::ZoneMoveProposal);
        Some((
            [
                Operation::ConstBool {
                    out: no,
                    value: false,
                },
                Operation::ProposeEventWithResult {
                    out: receipt,
                    kind: vizier_rules::ProposalKind::ZoneMove,
                    inputs: vec![set, region, controller, owner_control.unwrap_or(no), no],
                },
                Operation::LoadCapture {
                    out: arrivals,
                    capture_tag: capture.tag,
                },
            ],
            arrivals,
        ))
    }

    /// Promote a remembered ordinary move to its committed-arrival form.
    /// New registers are defined at the move, before every possible read.
    pub fn bind_move_arrivals(&mut self, result: u32) -> Option<Register> {
        let offset = *self.pending_moves.get(&result)?;
        let index = self.prelude_end + offset;
        let Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs,
        } = self.operations.get(index)?
        else {
            return None;
        };
        let [target, region, controller] = inputs.as_slice() else {
            return None;
        };
        let (target, region, controller) = (*target, *region, *controller);
        let object = self.register(ValueType::Object);
        let set = self.register(ValueType::ObjectSet);
        let (moves, arrivals) = self.move_arrivals(set, region, controller, None)?;
        self.require(Capability::StateQuery);
        let replacement: Vec<_> = [
            Operation::Query {
                out: object,
                kind: vizier_rules::QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::AsObjectSet {
                out: set,
                input: object,
            },
        ]
        .into_iter()
        .chain(moves)
        .collect();
        self.replaced
            .push((self.operations[index].clone(), replacement.clone()));
        self.batch_reads.extend(replacement.iter().cloned());
        self.operations.splice(index..=index, replacement);
        self.pending_moves.remove(&result);
        for position in self.pending_moves.values_mut() {
            if *position > offset {
                *position += 4;
            }
        }
        for position in self.departures.values_mut() {
            if *position > offset {
                *position += 4;
            }
        }
        Some(arrivals)
    }

    /// Remember a completed move of a whole card set, so that a later
    /// instruction can bind its arrivals.
    pub(super) fn remember_batch(&mut self, result: u32) -> bool {
        self.operations[self.prelude_end..]
            .last()
            .and_then(super::move_results::batch_move)
            .is_some()
            && self.remember_move(result)
    }

    /// Whether the operation belongs to an earlier move that now reports its
    /// arrivals, and not to the instruction that asked for them.
    pub(super) fn reads_earlier_batch(&self, operation: &Operation) -> bool {
        self.batch_reads.contains(operation)
    }

    /// Replace a remembered batch with the result-bearing move of the same
    /// cards to the same region (rules 608.2c and 608.2h). Returns the
    /// arrivals and their destination region.
    pub(super) fn bind_batch_arrivals(&mut self, result: u32) -> Option<(Register, Register)> {
        let offset = *self.pending_moves.get(&result)?;
        let index = self.prelude_end + offset;
        let batch = super::move_results::batch_move(self.operations.get(index)?)?;
        let region = batch.region;
        let (replacement, _, arrivals) = self.batch_arrivals(batch)?;
        let added = replacement.len() - 1;
        self.replaced
            .push((self.operations[index].clone(), replacement.clone()));
        self.batch_reads.extend(replacement.iter().cloned());
        self.operations.splice(index..=index, replacement);
        self.pending_moves.remove(&result);
        for position in self
            .pending_moves
            .values_mut()
            .chain(self.departures.values_mut())
        {
            if *position > offset {
                *position += added;
            }
        }
        Some((arrivals, region))
    }

    /// The operations emitted after the load of `arrivals`, with those of the
    /// open blocks.
    pub(super) fn after_load(
        &self,
        arrivals: Register,
    ) -> Option<impl Iterator<Item = &Operation>> {
        let load = |operation: &Operation| matches!(operation, Operation::LoadCapture { out, .. } if *out == arrivals);
        // The load is in the root block, or in the block of a pass.
        let (rest, open) = if let Some(at) = self.operations.iter().position(load) {
            (&self.operations[at + 1..], &self.blocks[..])
        } else {
            let (depth, at) = self
                .blocks
                .iter()
                .enumerate()
                .find_map(|(depth, block)| Some((depth, block.iter().position(load)?)))?;
            (&self.blocks[depth][at + 1..], &self.blocks[depth + 1..])
        };
        Some(rest.iter().chain(open.iter().flatten()))
    }

    /// Whether the innermost open block is one pass of a loop, which can hold
    /// a move whose arrivals that pass reads.
    pub(super) fn set_pass_block(&mut self, pass: bool) {
        self.pass_depth = if pass { self.blocks.len() } else { 0 };
    }

    /// Whether a move of the innermost block defines its registers for the
    /// instructions that follow it: the program itself, or one pass.
    pub(super) fn holds_receipts(&self) -> bool {
        self.blocks.is_empty() || self.blocks.len() == self.pass_depth
    }

    pub fn require(&mut self, capability: Capability) {
        self.capabilities.insert(capability);
    }

    /// Whether an earlier part of the program already needs the capability.
    pub(super) fn requires(&self, capability: Capability) -> bool {
        self.capabilities.contains(&capability)
    }

    /// The payment branch has a single source tap. Its only proposal
    /// becomes the staged action that runs before the opponent chooses.
    pub(super) fn replace_lone_tap_proposal(&mut self) -> bool {
        self.body_is_empty() && self.capabilities.remove(&Capability::TapStateProposal)
    }

    /// The next continuation slot of a suspending action.
    pub fn continuation(&mut self) -> u16 {
        let slot = self.continuations;
        self.continuations += 1;
        slot
    }

    /// An integer register holding `value`.
    pub fn constant(&mut self, value: i64) -> Register {
        let out = self.register(ValueType::Int);
        self.push(Operation::ConstInt { out, value });
        out
    }

    /// The ability's source is distinct from observed and paid objects.
    /// Keep it separate from an effect's numbered target and value captures.
    pub fn capture_source(&mut self, source: Register) {
        self.capture(EXPLICIT_SOURCE);
        self.push_prelude(Operation::Capture {
            capture_tag: EXPLICIT_SOURCE.tag,
            value: source,
        });
    }

    /// The attached-event cursor identifies the source through capture tag 0.
    pub(super) fn capture_attached_event_source(&mut self, source: Register) {
        self.capture(CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        });
        self.push_prelude(Operation::Capture {
            capture_tag: 0,
            value: source,
        });
    }

    /// Declare a capture the program writes.
    pub(super) fn capture_available(&self, tag: u16) -> bool {
        self.captures.iter().all(|capture| capture.tag != tag)
    }

    /// Whether the program keeps exactly this value under the tag on each way
    /// to this place.
    pub(super) fn keeps(&self, tag: u16, value: Register) -> bool {
        self.operations.iter().any(|operation| {
            matches!(operation, Operation::Capture { capture_tag, value: kept }
                if *capture_tag == tag && *kept == value)
        })
    }

    pub(super) fn has_no_captures(&self) -> bool {
        self.captures.is_empty()
    }

    /// The declared inputs other than announced targets.
    pub(super) fn parameters(&self) -> &[Register] {
        &self.parameters
    }

    /// A source-only shield's marker must not affect another shield or
    /// share its capture with any other producer in this program.
    pub(super) fn source_combat_marker_isolated(&self) -> bool {
        fn count(operations: &[Operation], actions: &mut usize, captures: &mut usize) {
            for op in operations {
                if let Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateObjectCombatDamagePrevention,
                    ..
                } = op
                {
                    *actions += 1;
                }
                if let Operation::Capture { capture_tag, .. } = op
                    && *capture_tag == vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE
                {
                    *captures += 1;
                }
                if let Operation::LoadCapture { capture_tag, .. } = op
                    && *capture_tag == vizier_rules::SOURCE_ONLY_COMBAT_PREVENTION_CAPTURE
                {
                    *captures += 1;
                }
                if let Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } = op
                {
                    count(then_operations, actions, captures);
                    count(else_operations, actions, captures);
                }
                if let Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. }
                | Operation::ProposeZoneMoveThen { operations, .. } = op
                {
                    count(operations, actions, captures);
                }
            }
        }
        let (mut actions, mut captures) = (0, 0);
        count(&self.operations, &mut actions, &mut captures);
        actions == 1 && captures == 1
    }

    /// Promote an independently lowered single-target continuous effect to
    /// the deployed reciprocal departure registration. Its contribution
    /// captures are rebound by the caller to the scheduler's target slot.
    pub(super) fn paired_departure(&mut self, target: Register) -> bool {
        use vizier_rules::{ActionKind, CaptureKind, DurationKind};
        let [ability] = self.parameters.as_slice() else {
            return false;
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] = self.operations.as_slice()
        else {
            return false;
        };
        if *validated != target
            || *value != target
            || inputs.as_slice() != [*ability, *duration]
            || self.targets.as_slice() != [target]
            || self.captures.as_slice()
                != [CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::LockedTarget,
                    value_type: ValueType::Target,
                }]
            || !self.blocks.is_empty()
            || self.sole_end.is_some()
        {
            return false;
        }
        let Some(program) = crate::compiler_schedule::resolution::lower(
            crate::compiler_schedule::resolution::Recipient::Target,
            crate::compiler_schedule::resolution::Immediate::Continuous {
                capture_target_power: false,
                controller_capture: None,
            },
            crate::compiler_schedule::resolution::Registration::ZoneChangePair,
            DurationKind::UntilEndOfTurn,
        ) else {
            return false;
        };
        let mut emitter = Self::default();
        for parameter in &program.parameters {
            if parameter.value_type == ValueType::Target {
                emitter.target(ValueType::Target);
            } else {
                emitter.parameter(parameter.value_type);
            }
        }
        if !emitter.emit_sole_program(program) {
            return false;
        }
        *self = emitter;
        true
    }

    /// Operations accepted by the catalog-event registration's public
    /// reference provenance check before a delayed subscription is armed.
    pub(super) fn public_departure_prefix(&self) -> bool {
        self.operations.iter().all(|operation| {
            if let Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::TapState,
                inputs,
            } = operation
            {
                return matches!(inputs.as_slice(), [target, tapped]
                    if tapped.value_type == ValueType::Bool
                        && target.value_type == ValueType::Target);
            }
            matches!(
                operation,
                Operation::ValidateTarget { .. }
                    | Operation::ConstInt { .. }
                    | Operation::ConstBool { .. }
                    | Operation::ConstDuration { .. }
                    | Operation::ConstCapturedRule { .. }
                    | Operation::AsTarget { .. }
                    | Operation::Capture { .. }
                    | Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect
                            | vizier_rules::ActionKind::CreateRuleEffect
                            | vizier_rules::ActionKind::SetObjectTapped,
                        continuation_slot: None,
                        item_bound: 1,
                        ..
                    }
            )
        })
    }

    /// A preceding continuous effect can share its sole locked-target
    /// capture with a schedule only when both retain the same incarnation.
    pub(super) fn only_locked_target_capture(&self, tag: u16, target: Register) -> bool {
        let spec = CaptureSpec {
            tag,
            kind: vizier_rules::CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        };
        if self.captures.as_slice() != [spec] {
            return false;
        }
        let mut writes = self.operations.iter().filter_map(|operation| {
            if let Operation::Capture { capture_tag, value } = operation {
                Some((*capture_tag, *value))
            } else {
                None
            }
        });
        writes.next() == Some((tag, target)) && writes.all(|write| write == (tag, target))
    }

    /// A control contribution may also capture the resolving controller.
    /// Both values are public and the object must remain the announced one.
    pub(super) fn target_and_controller_captures(&self, target: Register) -> bool {
        let [object, player] = self.captures.as_slice() else {
            return false;
        };
        if *object
            != (CaptureSpec {
                tag: 0,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            })
            || *player
                != (CaptureSpec {
                    tag: 1,
                    kind: vizier_rules::CaptureKind::ChosenValue,
                    value_type: ValueType::Target,
                })
        {
            return false;
        }
        let mut writes = self.operations.iter().filter_map(|op| {
            if let Operation::Capture { capture_tag, value } = op {
                Some((*capture_tag, *value))
            } else {
                None
            }
        });
        let Some((0, object_value)) = writes.next() else {
            return false;
        };
        let Some((1, player_value)) = writes.next() else {
            return false;
        };
        object_value == target
            && writes.next().is_none()
            && self.operations.iter().any(|op| {
                matches!(op,
                Operation::AsTarget { out, input } if *out == player_value
                    && input.value_type == ValueType::Player && self.parameters.contains(input))
            })
    }

    /// A target-power pump has the two additional scalar captures recognized
    /// by the scheduler. The completed producer is checked by its decoder.
    pub(super) fn target_power_captures(&self, tag: u16, target: Register) -> bool {
        let specs = [
            CaptureSpec {
                tag,
                kind: vizier_rules::CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: tag + 1,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: tag + 2,
                kind: vizier_rules::CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ];
        self.captures == specs
            && self.operations.iter().any(|op| matches!(op, Operation::Capture { capture_tag, value } if *capture_tag == tag && *value == target))
    }

    /// Whether the program already declares the capture `tag`.
    pub(super) fn declares_capture(&self, tag: u16) -> bool {
        self.captures.iter().any(|capture| capture.tag == tag)
    }

    pub fn capture(&mut self, spec: CaptureSpec) {
        if !self.captures.contains(&spec) {
            self.captures.push(spec);
        }
    }

    /// Append Learn at the end of a resolution (701.48). Its questions take
    /// the next free continuation slots, so it can follow other choices.
    /// Learn has a dedicated controller parameter. After a resolution that
    /// waits for nothing, its decoder removes that parameter to recover the
    /// prefix; after other choices the whole program runs as one sequence.
    pub(super) fn append_learn(&mut self) -> bool {
        if self.sole_end.is_some() || !self.blocks.is_empty() || self.operations.is_empty() {
            return false;
        }
        let alone = self.continuations == 0
            && !self.capabilities.contains(&Capability::PlayerDecision)
            && !self.operations.iter().any(|op| {
                matches!(
                    op,
                    Operation::If { .. }
                        | Operation::ForEach { .. }
                        | Operation::ApplyAction {
                            continuation_slot: Some(_),
                            ..
                        }
                )
            });
        let controller = Register::new(self.next, ValueType::Player);
        let Some(mut learn) = vizier_content_magic::learn_program_with_controller_at(
            ProgramKind::Resolution,
            None,
            controller,
            self.next,
        ) else {
            return false;
        };
        if !matches!(learn.operations.pop(), Some(Operation::Return)) {
            return false;
        }
        self.parameters.push(controller);
        move_slots(&mut learn.operations, self.continuations);
        // Learn numbers its four questions from zero through three.
        self.continuations += 4;
        self.reserve_through(controller.index.saturating_add(11));
        self.capabilities.extend(learn.required_capabilities);
        self.operations.extend(learn.operations);
        if alone {
            self.sole_end = Some(self.operations.len());
        }
        true
    }

    /// Install a shared program whose frame parameters have not yet been allocated.
    pub(super) fn install_unbound_sole_program(&mut self, program: Program) -> bool {
        if !self.targets.is_empty() || !self.parameters.is_empty() || !self.program_is_empty() {
            return false;
        }
        self.parameters.clone_from(&program.parameters);
        self.next = 14;
        self.emit_sole_program(program)
    }

    /// Install a complete shared program as the only instruction of a
    /// frame with exactly its parameters. The program owns all internal
    /// registers and continuation slots. Only finish may follow this call.
    pub fn emit_sole_program(&mut self, mut program: Program) -> bool {
        if !self.blocks.is_empty()
            || !self.operations.is_empty()
            || !self.captures.is_empty()
            || !self.capabilities.is_empty()
            || self
                .targets
                .iter()
                .chain(&self.parameters)
                .ne(&program.parameters)
            || !matches!(program.operations.pop(), Some(Operation::Return))
        {
            return false;
        }
        self.sole_end = Some(program.operations.len());
        self.operations = program.operations;
        self.captures = program.captures;
        self.capabilities = program.required_capabilities;
        true
    }

    /// A shared constructor supplied the entire body. No instruction
    /// has since extended it around its decision.
    pub fn is_sole_program(&self) -> bool {
        self.sole_end == Some(self.operations.len())
    }

    /// Drop what the body emitted since `earlier`. Parameters, registers and
    /// early reads stay, because the scope can name them.
    pub(super) fn restore_body(&mut self, earlier: &Self) {
        self.operations.truncate(self.prelude_end);
        self.operations
            .extend_from_slice(&earlier.operations[earlier.prelude_end..]);
        self.blocks.clone_from(&earlier.blocks);
        self.captures.clone_from(&earlier.captures);
    }

    #[must_use]
    pub fn finish(mut self, kind: ProgramKind) -> Program {
        assert!(self.blocks.is_empty(), "every opened block is closed");
        self.operations.push(Operation::Return);
        let mut parameters = self.targets;
        parameters.append(&mut self.parameters);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind,
            parameters,
            captures: self.captures,
            required_capabilities: self.capabilities,
            operations: self.operations,
        }
    }
}

/// The operations are listed by what they are known to do: an operation that
/// this does not name could move any object.
fn moves_no_other(operation: &Operation, names: &mut BTreeSet<u16>) -> bool {
    use vizier_rules::{ActionKind, ProposalKind, QueryKind};
    if let Operation::Query {
        out,
        kind: QueryKind::TargetObject,
        inputs,
    } = operation
        && inputs
            .first()
            .is_some_and(|read| names.contains(&read.index))
    {
        names.insert(out.index);
    }
    if let Operation::AsObjectSet { out, input } = operation
        && names.contains(&input.index)
    {
        names.insert(out.index);
    }
    let still = vizier_rules::choice_prefix::read_only(operation)
        || matches!(
            operation,
            Operation::Choose { .. }
                | Operation::If { .. }
                | Operation::ForEach { .. }
                | Operation::Simultaneous { .. }
                | Operation::ProposeEvent {
                    kind: ProposalKind::Draw
                        | ProposalKind::LifeChange
                        | ProposalKind::CounterChange,
                    ..
                }
                | Operation::ApplyAction {
                    kind: ActionKind::LoseGame | ActionKind::WinGame,
                    ..
                }
        )
        || matches!(
            operation,
            Operation::ProposeEvent { kind: ProposalKind::ZoneMove, inputs }
            | Operation::ProposeEventWithResult {
                kind: ProposalKind::ZoneMove,
                inputs,
                ..
            } if inputs.first().is_some_and(|moved| names.contains(&moved.index))
        );
    still
        && vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .flatten()
            .all(|nested| moves_no_other(nested, names))
}

/// Number the questions of `operations` from `first`.
fn move_slots(operations: &mut [Operation], first: u16) {
    for operation in operations {
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            move_slots(then_operations, first);
            move_slots(else_operations, first);
        } else if let Operation::Choose {
            continuation_slot, ..
        }
        | Operation::ChooseOutsideCard {
            continuation_slot, ..
        }
        | Operation::ApplyAction {
            continuation_slot: Some(continuation_slot),
            ..
        } = operation
        {
            *continuation_slot += first;
        }
    }
}
