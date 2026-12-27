//! Owner of a condition on one object as an instruction is performed: "if
//! that creature was a Zombie", "if its mana value was 2 or less" (rules
//! 608.2c and 608.2h).
//!
//! One read of the object answers the shared predicate. The read is made as
//! the body starts when that gives the answer of the printed moment:
//!
//! - Nothing but reads precedes the condition.
//! - What an object is (its types, colors and mana value) outlasts moves,
//!   damage and counters. No earlier instruction can change those facts.
//! - The first instruction that changes something moves the object. Its last
//!   known information is then its information as the body starts.
//!
//! Otherwise the read stays at its instruction, and the instruction evaluator
//! answers it from the state that the earlier instructions left
//! (`vizier_rules::choice_prefix::tests_after_effect`). That needs a
//! resolution with a stack object. An object that an earlier instruction can
//! have moved is read through its information: itself, or its last known
//! information once it has left. That answers only the facts that a snapshot
//! keeps.
//!
//! The new object of an earlier move or choice is read where the condition
//! stands.
//!
//! Work: one membership test over at most one object, and one pass over the
//! operations that precede it.
use std::collections::BTreeSet;

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, CardProperty, ContributionKind, ObjectNumber, ObjectPredicate,
    Operation, ProposalKind, QueryKind, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::{Extent, Resolution, Scope, TargetGroup};
use super::context::{Lowered, Lowering, NodeCapability};
use super::held_object_test::{member, occupied};
use super::{event_subject, filter, flow, move_results, object_test, objects, result_objects};

/// What an instruction moved, for a later "exiled this way".
#[derive(Clone, Copy, Debug)]
pub(super) enum Moved {
    Target(Register),
    Group(TargetGroup),
}

/// The object a condition tests, by what the engine can read of it.
#[derive(Clone, Copy)]
enum Tested {
    /// An announced permanent. Its target validation precedes the read.
    Permanent(Register),
    /// An announced card in a graveyard, or an announced spell.
    Card(Register),
    /// "Up to one target": the legal members of a group of at most one.
    Optional(TargetGroup),
    /// The source or the event's subject, which may have left its zone.
    Known(Register),
    /// The resolving spell, which is on the stack until it has resolved
    /// (rule 608.2n).
    Spell(Register),
}

impl Tested {
    fn register(self) -> Register {
        match self {
            Self::Permanent(register)
            | Self::Card(register)
            | Self::Known(register)
            | Self::Spell(register) => register,
            Self::Optional(group) => group.objects,
        }
    }

    /// Whether no instruction of the body changes the answer.
    fn keeps(self, predicate: &ObjectPredicate) -> bool {
        if matches!(self, Self::Spell(_)) {
            lasting_cast(predicate)
        } else {
            lasting(predicate)
        }
    }

    fn answers(self, predicate: &ObjectPredicate) -> bool {
        match self {
            Self::Permanent(_) => true,
            Self::Card(_) => lasting(predicate),
            Self::Optional(group) => group.permanent || lasting(predicate),
            Self::Known(_) => answers_after_leaving(predicate),
            // How the spell was cast and paid for does not change while it
            // resolves.
            Self::Spell(_) => lasting_cast(predicate),
        }
    }

    /// Whether the object is a card that has the same facts in each zone.
    fn is_card(self) -> bool {
        match self {
            Self::Card(_) => true,
            Self::Optional(group) => !group.permanent,
            Self::Permanent(_) | Self::Known(_) | Self::Spell(_) => false,
        }
    }
}

/// "Attached to a creature you control" names the permanents of a kind. The
/// kind is a test of the host itself, which its last known information
/// answers also when the host left with the object (rule 608.2h).
fn host_of_a_kind(filter: &ir::ObjectFilter) -> Option<ir::ObjectFilter> {
    if let ir::ObjectFilter::AttachedTo(host) = filter
        && let ir::ObjectFilter::InSet(set) = host.as_ref()
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: kind,
        } = set.as_ref()
    {
        Some(ir::ObjectFilter::AttachedTo(Box::new(kind.clone())))
    } else {
        None
    }
}

/// Whether a known object answers the predicate also after it left. A trigger
/// subject answers what its snapshot holds, and the shared quality atom reads
/// each object as it last was (rule 608.2h).
pub(in crate::oracle_node) fn answers_after_leaving(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) = predicate {
        return parts.iter().all(answers_after_leaving);
    }
    if let ObjectPredicate::Not(inner) = predicate {
        return answers_after_leaving(inner);
    }
    // "If this card is suspended": a card that left exile is not suspended
    // (rule 702.62b), and the query answers so.
    matches!(
        predicate,
        ObjectPredicate::Shares { .. }
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::State(vizier_rules::ObjectStateFact::Suspended)
    ) || super::trigger::last_known(predicate)
}

/// The condition's truth, or `None` if no object that this body can read is
/// tested. An illegal target leaves the result undetermined, and the engine
/// then performs neither branch (rule 608.2b).
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    if let Some(out) = super::receipt::sacrifice_matches(lowering, scope, condition) {
        return Some(out);
    }
    if let Some(happened) = super::held_object_test::happened(scope, filter, object) {
        return Some(Ok(happened));
    }
    if let Some(arrival) = arrival(scope, object) {
        return Some(test_arrival(lowering, scope, arrival, condition, filter));
    }
    let Some(tested) = tested(scope, object) else {
        return super::held_object_test::lower(lowering, scope, condition, object, filter);
    };
    let now = scope.emitter.reading_initial_state();
    let departed = scope.emitter.departs_first(tested.register())
        || match tested {
            Tested::Permanent(target) | Tested::Card(target) => {
                scope.emitter.first_effect_moves(&[target])
            }
            Tested::Optional(group) => scope
                .emitter
                .first_effect_moves(&[group.targets, group.objects]),
            Tested::Known(object) | Tested::Spell(object) => {
                scope.emitter.first_effect_moves(&[object])
            }
        };
    // Mana that was produced leaves every object as it was.
    let untouched = scope.emitter.effects().all(produces_mana);
    let kept =
        scope.continuous.iter().all(keeps_facts) && scope.emitter.effects().all(keeps_facts_in);
    let present = present(scope, tested);
    // Where the object may have left, the read is of the object or of its
    // last known information, at the instruction.
    let informed = !now && !departed && !untouched && !present && has_cursor(scope);
    scope.emitter.open_block();
    // Only the card's own costs name a kicker.
    let own = matches!(object, ir::ObjectRef::Source);
    let lowered = test(
        lowering,
        scope,
        (tested, now, informed, own),
        condition,
        filter,
    );
    let operations = scope.emitter.close_block();
    let (out, lasts, informed) = match lowered {
        Ok(lowered) => lowered,
        Err(refused) => return Some(Err(refused)),
    };
    if now {
        for operation in operations {
            scope.emitter.push(operation);
        }
        return Some(Ok(out));
    }
    // A computed operand has its own moment.
    let fixed = operations.iter().all(|operation| {
        !matches!(
            operation,
            Operation::AggregateObjects { .. }
                | Operation::CountMoves { .. }
                | Operation::Select { .. }
        ) && !matches!(operation, Operation::Query { kind, .. }
        if !matches!(
            kind,
            QueryKind::TargetObject
                | QueryKind::ObjectInformation
                | QueryKind::ObjectInSet
                | QueryKind::ObjectSetSize
        ))
    });
    if fixed && (departed || untouched || kept && lasts) {
        for operation in operations {
            scope.emitter.push_prelude(operation);
        }
        return Some(Ok(out));
    }
    if present || informed {
        for operation in operations {
            scope.emitter.push(operation);
        }
        return Some(Ok(out));
    }
    Some(Err(lowering.refuse(
        "Condition",
        condition,
        NodeCapability::Slot("moment of an object condition"),
    )))
}

/// Whether an operation changes nothing but a mana pool or a register.
fn produces_mana(operation: &Operation) -> bool {
    match operation {
        Operation::ApplyAction { kind, .. } => matches!(
            kind,
            ActionKind::AddResource
                | ActionKind::AddValidatedResource
                | ActionKind::ProduceColoredMana
                | ActionKind::ProducePhaseMana
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations
            .iter()
            .chain(else_operations)
            .all(produces_mana),
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            operations.iter().all(produces_mana)
        }
        Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::NativeCall { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. } => false,
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::AggregateObjects { .. }
        | Operation::CountMoves { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
    }
}

/// Whether the earlier instructions only tap or untap permanents, which does
/// not change what an object is or what it is attached to.
pub(super) fn taps_only(scope: &Scope, filter: &ir::ObjectFilter) -> bool {
    let lasting = matches!(
        filter,
        ir::ObjectFilter::Subtype(_) | ir::ObjectFilter::CardType(_)
    );
    lasting
        && scope.emitter.effects().all(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::SetObjectTapped,
                    ..
                } | Operation::ProposeEvent {
                    kind: ProposalKind::TapState,
                    ..
                } | Operation::Query { .. }
                    | Operation::ConstBool { .. }
                    | Operation::ConstInt { .. }
                    | Operation::AsTarget { .. }
            )
        })
}

/// Whether the instruction evaluator performs this body. A replacement or
/// an entry program has no instruction cursor.
fn has_cursor(scope: &Scope) -> bool {
    matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    )
}

/// Whether the instruction evaluator can make a later read current, by
/// committing each earlier instruction first (rule 608.2c). `tests_resume`
/// then refuses a resolution that cannot run through it.
pub(super) fn read_by_cursor(scope: &Scope) -> bool {
    let cursor = has_cursor(scope);
    if cursor {
        scope.emitter.read_through_cursor();
    }
    cursor
}

/// Whether a read at this instruction finds the object: the instruction
/// evaluator resolves this body, and no earlier instruction moved the object.
fn present(scope: &Scope, tested: Tested) -> bool {
    if !has_cursor(scope) || scope.emitter.departed(tested.register()) {
        return false;
    }
    let mut library = BTreeSet::new();
    scope
        .emitter
        .effects()
        .all(|operation| keeps_place(operation, tested.is_card(), &mut library))
}

/// Whether an operation leaves each object that a condition can test where it
/// is (rule 400.7). `library` collects the sets of cards from the top of a
/// library: to move those cards moves no permanent. An operation that this
/// function does not name can move anything.
fn keeps_place(operation: &Operation, card: bool, library: &mut BTreeSet<u16>) -> bool {
    match operation {
        // A countered spell leaves the stack; no permanent and no card
        // of a graveyard moves.
        Operation::ApplyAction {
            kind: ActionKind::CounterStackObject,
            ..
        } => !card,
        Operation::ApplyAction { kind, .. } => matches!(
            kind,
            ActionKind::AddResource
                | ActionKind::AddValidatedResource
                | ActionKind::ProduceColoredMana
                | ActionKind::ProducePhaseMana
                | ActionKind::CreateDamageEffect
                | ActionKind::ChooseDamageSource
                | ActionKind::CreateDelayedTriggeredAbility
                | ActionKind::BecomeSaddled
                | ActionKind::SetObjectTapped
                | ActionKind::RestrictObjectUntap
                | ActionKind::RegenerateObject
                | ActionKind::CreateContinuousEffect
                | ActionKind::CreatePreventionShield
                | ActionKind::PreventionShieldWithCounterRider
                | ActionKind::CreateCombatDamagePrevention
                | ActionKind::CreateObjectCombatDamagePrevention
                | ActionKind::InstallObjectDamagePrevention
                | ActionKind::BecomeCopy
                | ActionKind::Fight
                | ActionKind::ExchangeControl
                | ActionKind::AttachSourceToTarget
                | ActionKind::InspectLibraryTop
                | ActionKind::ReorderRegionTop
                | ActionKind::ShuffleLibrary
        ),
        // The top card of a library moves no permanent. The card that a
        // condition names can be that card.
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs,
        }
        | Operation::ProposeEventWithResult {
            kind: ProposalKind::ZoneMove,
            inputs,
            ..
        } if !card
            && inputs
                .first()
                .is_some_and(|moved| library.contains(&moved.index)) =>
        {
            true
        }
        Operation::ProposeEvent { kind, .. } | Operation::ProposeEventWithResult { kind, .. } => {
            match kind {
                ProposalKind::Damage
                | ProposalKind::LifeChange
                | ProposalKind::CounterChange
                | ProposalKind::TapState
                | ProposalKind::CreateToken
                | ProposalKind::CreateTokenCopy
                | ProposalKind::Reveal
                | ProposalKind::RecordChosenValue => true,
                // A replaced draw can move a card out of a graveyard.
                ProposalKind::Draw => !card,
                ProposalKind::ZoneMove | ProposalKind::Discard | ProposalKind::DestroyObjects => {
                    false
                }
            }
        }
        Operation::Select {
            out,
            selector: SelectorKind::TopObjectsInRegion,
            ..
        } => {
            library.insert(out.index);
            true
        }
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations
            .iter()
            .chain(else_operations)
            .all(|inner| keeps_place(inner, card, library)),
        Operation::ForEach {
            collection,
            operations,
            ..
        } => {
            let cards = !card && library.contains(&collection.index);
            operations.iter().all(|inner| {
                cards
                    && matches!(
                        inner,
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            ..
                        }
                    )
                    || keeps_place(inner, card, library)
            })
        }
        Operation::Simultaneous { operations, .. } => operations
            .iter()
            .all(|inner| keeps_place(inner, card, library)),
        Operation::ProposeZoneMoveThen { .. }
        | Operation::PayCost { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::NativeCall { .. }
        | Operation::ReplaceDamage { .. } => false,
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::AggregateObjects { .. }
        | Operation::CountMoves { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::ChangeSpell { .. }
        | Operation::Choose { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
    }
}

/// Remember which announced object an instruction exiled or returned. A
/// destruction or sacrifice can fail, so its result is not remembered.
pub(super) fn remember_move(
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) {
    let certain = match destination {
        ir::MovementDestination::Exile { visibility, .. } => {
            matches!(visibility, ir::ExileVisibility::FaceUp)
        }
        ir::MovementDestination::OwnersHand(_) => true,
        ir::MovementDestination::Battlefield { .. }
        | ir::MovementDestination::Library { .. }
        | ir::MovementDestination::Hand { .. }
        | ir::MovementDestination::OwnersGraveyard(_)
        | ir::MovementDestination::CommandZone(_)
        | ir::MovementDestination::Ante(_)
        | ir::MovementDestination::OwnersPlanarDeck { .. } => false,
    };
    let Some(result) = scope.result.filter(|_| certain) else {
        return;
    };
    let moved = if let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects {
        scope
            .bindings
            .target(slot.0, *index)
            .map(|target| Moved::Target(target.register))
    } else if let ir::ObjectSet::Targets(slot) = objects {
        scope.bindings.group(slot.0).map(Moved::Group)
    } else {
        None
    };
    if let Some(moved) = moved {
        scope.moved_targets.insert(result, moved);
    }
}

/// The object that a filter compares with its candidates (CR 201.5). A target
/// that has left stays the object it was, so it equals no candidate. A group
/// that can be empty names no object.
pub(super) fn identity(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    match tested(scope, object)? {
        Tested::Known(object) | Tested::Spell(object) => Some(object),
        Tested::Permanent(target) | Tested::Card(target) => Some(target_object(scope, target)),
        Tested::Optional(_) => None,
    }
}

/// The members of "up to one target", a set that can be empty (rule 609.3).
pub(super) fn optional_group(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    if !matches!(object, ir::ObjectRef::Target { .. }) {
        return None;
    }
    match tested(scope, object)? {
        Tested::Optional(group) => Some(group.objects),
        Tested::Known(_) | Tested::Permanent(_) | Tested::Card(_) | Tested::Spell(_) => None,
    }
}

/// The object of an announced target, as it is or as it last was (rule
/// 608.2h).
pub(super) fn target_information(scope: &mut Scope, target: Register) -> Register {
    let object = target_object(scope, target);
    read_information(scope, object, true)
}

fn target_object(scope: &mut Scope, target: Register) -> Register {
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    object
}

fn tested(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Tested> {
    if let ir::ObjectRef::Target { slot, index } = object {
        if let Some(group) = scope.bindings.group(slot.0) {
            return optional(scope, group);
        }
        let target = scope.bindings.target(slot.0, *index)?;
        return announced(scope, target.register, target.permanent);
    }
    if let ir::ObjectRef::Result {
        result,
        index: 0,
        phase,
    } = object
    {
        let tested = match *scope.moved_targets.get(&result.0)? {
            Moved::Target(target) => {
                announced(scope, target, scope.bindings.permanent_target(target))
            }
            Moved::Group(group) => optional(scope, group),
        }?;
        // A permanent's effects end as it moves, so the card in the new zone
        // can have other facts.
        return (matches!(phase, ir::ObjectPhase::Before) || tested.is_card()).then_some(tested);
    }
    let source = matches!(object, ir::ObjectRef::Source)
        || matches!(object, ir::ObjectRef::EventSubject) && scope.subject_role.identifies_source();
    if source {
        // A spell reads the object of itself on the stack.
        if let Some(spell) = scope.spell_source_count() {
            return Some(Tested::Spell(spell));
        }
        // A source that left is read as it last was (rule 608.2h).
        return matches!(
            scope.resolution,
            Resolution::Triggered | Resolution::Activated
        )
        .then(|| {
            scope
                .source_object()
                .or_else(|| scope.bindings.departed_subject(&mut scope.emitter))
        })
        .flatten()
        .map(Tested::Known);
    }
    if !matches!(object, ir::ObjectRef::EventSubject) {
        return None;
    }
    if scope.subject_role.observes_spell() {
        return Some(Tested::Known(event_subject::cast_spell(scope)));
    }
    if !scope
        .observed_permanent
        .is_some_and(event_subject::ObservedPermanent::reads_subject)
    {
        return None;
    }
    // The read has its own moment, so the instruction's place in a sequence
    // does not restrict it.
    let extent = std::mem::replace(&mut scope.extent, Extent::Whole);
    let subject = event_subject::observed_object(scope);
    scope.extent = extent;
    subject.map(Tested::Known)
}

fn announced(scope: &Scope, target: Register, permanent: bool) -> Option<Tested> {
    if target.value_type != ValueType::Target {
        return None;
    }
    if permanent {
        return Some(Tested::Permanent(target));
    }
    (scope.bindings.card_targets.contains(&target)
        || scope.bindings.spell_targets.contains(&target))
    .then_some(Tested::Card(target))
}

fn optional(scope: &Scope, group: TargetGroup) -> Option<Tested> {
    (group.maximum == 1
        && (group.permanent || scope.bindings.card_targets.contains(&group.targets)))
    .then_some(Tested::Optional(group))
}

fn test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (tested, now, informed, own): (Tested, bool, bool, bool),
    condition: &ir::Condition,
    filter: &ir::ObjectFilter,
) -> Lowered<(Register, bool, bool)> {
    let parity = lowering.field("filter", |lowering| {
        object_test::counter_parity(lowering, filter).transpose()
    })?;
    if let Some(parity) = parity {
        // No staged read commits a pending counter change before this query,
        // so the count is read only as the body starts.
        if !now {
            let capability = if scope.emitter.changes_counters() {
                NodeCapability::Engine("count after counter change")
            } else {
                NodeCapability::Slot("moment of an object condition")
            };
            return Err(lowering.refuse("Condition", condition, capability));
        }
        let object = match tested {
            Tested::Known(object) => object,
            Tested::Permanent(target) => target_object(scope, target),
            // A card has no counters that a move keeps, a spell has none,
            // and an empty group has no object to count.
            Tested::Card(_) | Tested::Spell(_) | Tested::Optional(_) => {
                return Err(lowering.refuse(
                    "Condition",
                    condition,
                    NodeCapability::Engine("facts of a tested object that no register holds"),
                ));
            }
        };
        return Ok((parity.push(scope, object), false, false));
    }
    // A spell target, or the spell that a cast trigger observed.
    let spell = match tested {
        Tested::Known(object) => scope.cast_spell == Some(object),
        Tested::Card(target) => scope.bindings.spell_targets.contains(&target),
        Tested::Spell(_) => true,
        Tested::Permanent(_) | Tested::Optional(_) => false,
    };
    let kicked_with = if own {
        super::kicker::named_cost(lowering, filter).transpose()?
    } else {
        None
    };
    // As the body starts, a target is still where it was chosen, so each of
    // its facts can be read. A known object can have left.
    let still_there = now && !matches!(tested, Tested::Known(_));
    let host = (!still_there).then(|| host_of_a_kind(filter)).flatten();
    let filter = host.as_ref().unwrap_or(filter);
    let selection = lowering.field("filter", |lowering| {
        if let Some(predicate) = kicked_with {
            return Ok(filter::Filter {
                predicate: Some(predicate),
                ..filter::Filter::default()
            });
        }
        let reads = filter::Reads {
            card_subtypes: tested.is_card(),
            computed: true,
            source: true,
            stack: spell,
            ..filter::Reads::default()
        };
        filter::lower_reading(lowering, scope, reads, filter)
    })?;
    let mut refuse =
        |gap| Err(lowering.refuse("Condition", condition, NodeCapability::Engine(gap)));
    // "This way" alone asks whether the move happened. Of an "up to one"
    // group that is whether the group has its object.
    if matches!(filter, ir::ObjectFilter::Any)
        && let Tested::Optional(group) = tested
    {
        return Ok((occupied(scope, group.objects), true, false));
    }
    // "This way" alone asks whether the move happened.
    let Some(predicate) = selection.predicate.filter(|_| selection.zone.is_none()) else {
        return refuse("facts of a tested object that no register holds");
    };
    if (!still_there && !tested.answers(&predicate))
        || (spell && matches!(tested, Tested::Card(_)) && filter::reads_adventure(&predicate))
    {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine(super::trigger::retention_gap(&predicate)),
        ));
    }
    // Last known information answers only the facts that a snapshot keeps.
    let informed = informed && answers_after_leaving(&predicate);
    let out = match tested {
        Tested::Known(object) | Tested::Spell(object) => {
            let object = read_information(scope, object, informed);
            flow::object_matches(lowering, scope, object, predicate.clone(), selection.inputs)?
        }
        Tested::Permanent(target) | Tested::Card(target) => {
            let inputs = filter::registers(lowering, scope, selection.inputs)?;
            let out = scope.emitter.register(ValueType::Bool);
            let object = target_object(scope, target);
            let object = read_information(scope, object, informed);
            flow::push_object_test(scope, out, object, predicate.clone(), inputs);
            out
        }
        Tested::Optional(group) => {
            let inputs = filter::registers(lowering, scope, selection.inputs)?;
            let out = member(scope, group.objects, predicate.clone(), inputs);
            return Ok((out, lasting(&predicate), false));
        }
    };
    Ok((out, tested.keeps(&predicate), informed))
}

/// The object as it is, or as it last was once it left (rule 608.2h), or
/// `object` itself where `informed` is false.
fn read_information(scope: &mut Scope, object: Register, informed: bool) -> Register {
    if !informed {
        return object;
    }
    let current = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: current,
        kind: QueryKind::ObjectInformation,
        inputs: vec![object],
    });
    current
}

/// The new object that an earlier move or choice of this resolution names:
/// "If it's an Angel" after a return (rule 400.7). `None` is an object that is
/// read another way.
fn arrival(scope: &mut Scope, object: &ir::ObjectRef) -> Option<(Register, bool)> {
    let ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    } = object
    else {
        return None;
    };
    // The instruction evaluator reads the set where the condition stands.
    if !matches!(
        scope.resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) || tested(scope, object).is_some()
    {
        return None;
    }
    let set = result_objects::one(scope, object).or_else(|| exiled_card(scope, result.0))?;
    let permanent = scope
        .moved_objects
        .get(&result.0)
        .is_some_and(|(_, region)| *region == RegionKind::Battlefield);
    Some((set, permanent))
}

/// "Exile the top card of your library. If it's a land card": the card that
/// this exile of one card put into exile (rule 400.7j).
fn exiled_card(scope: &mut Scope, result: u32) -> Option<Register> {
    if !move_results::exiled_one(scope, result) {
        return None;
    }
    let arrived = move_results::exiled_arrivals(scope, result)?;
    Some(objects::in_region(scope, arrived, 1, RegionKind::Exile))
}

/// A permanent is tested as it is now. A card elsewhere is tested for what it
/// is. A move that did not happen leaves the set empty and the test false.
fn test_arrival(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (set, permanent): (Register, bool),
    condition: &ir::Condition,
    filter: &ir::ObjectFilter,
) -> Lowered<Register> {
    let selection = lowering.field("filter", |lowering| {
        let reads = filter::Reads {
            card_subtypes: !permanent,
            computed: true,
            source: true,
            ..filter::Reads::default()
        };
        filter::lower_reading(lowering, scope, reads, filter)
    })?;
    let Some(predicate) = selection
        .predicate
        .filter(|predicate| selection.zone.is_none() && (permanent || card_fact(predicate)))
    else {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("facts of a tested object that no register holds"),
        ));
    };
    let inputs = filter::registers(lowering, scope, selection.inputs)?;
    Ok(member(scope, set, predicate, inputs))
}

/// Whether every atom is one of what the card is, in the zone that holds it:
/// its printed words, its numbers and what `lasting` names.
pub(super) fn card_fact(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) = predicate {
        parts.iter().all(card_fact)
    } else if let ObjectPredicate::Not(inner) = predicate {
        card_fact(inner)
    } else {
        matches!(
            predicate,
            ObjectPredicate::Keyword(_)
                | ObjectPredicate::KeywordFamily(_)
                | ObjectPredicate::Compare { .. }
                | ObjectPredicate::CompareInput { .. }
                | ObjectPredicate::ParityInput { .. }
        ) || lasting(predicate)
    }
}

/// Whether every atom is a fact of how a spell was cast and paid for, or one
/// of what the card is.
fn lasting_cast(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) = predicate {
        parts.iter().all(lasting_cast)
    } else if let ObjectPredicate::Not(inner) = predicate {
        lasting_cast(inner)
    } else {
        matches!(predicate, ObjectPredicate::ManaSpentFrom { .. }) || lasting(predicate)
    }
}

/// Whether every atom states what the object is. No move, damage, counter,
/// draw or change of a player's life changes the answer.
pub(super) fn lasting(predicate: &ObjectPredicate) -> bool {
    match predicate {
        ObjectPredicate::All(parts) | ObjectPredicate::Any(parts) => parts.iter().all(lasting),
        ObjectPredicate::Not(inner) => lasting(inner),
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::Token
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => true,
        // A transform or a copy effect changes the other properties.
        ObjectPredicate::CardProperty(property) => matches!(
            property,
            CardProperty::DoubleFaced | CardProperty::WasKicked
        ),
        // A computed bound that is read from the game has its own moment,
        // which the caller checks on the emitted operations.
        ObjectPredicate::Compare { number, .. }
        | ObjectPredicate::CompareInput { number, .. }
        | ObjectPredicate::ParityInput { number, .. } => {
            matches!(number, ObjectNumber::ManaValue | ObjectNumber::ColorCount)
        }
        // The other object can change while this one does not.
        ObjectPredicate::Shares { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::Blocking => false,
        ObjectPredicate::State(fact) => fact.lasting(),
    }
}

/// Whether a continuous effect of this body leaves types, colors, names and
/// abilities that could change them as they were.
pub(super) fn keeps_facts(contribution: &vizier_rules::Program) -> bool {
    contribution
        .operations
        .iter()
        .all(|operation| match operation {
            Operation::EmitContribution { kind, .. } => matches!(
                kind,
                ContributionKind::ModifyPowerToughness
                    | ContributionKind::SetBasePowerToughness
                    | ContributionKind::SetBasePower
                    | ContributionKind::SetBaseToughness
                    | ContributionKind::SwitchPowerToughness
                    | ContributionKind::GrantKeyword
                    | ContributionKind::RemoveKeyword
                    | ContributionKind::ProtectionFromColor
                    | ContributionKind::CantBeBlocked
                    | ContributionKind::CantBeRegenerated
                    | ContributionKind::SetController
                    | ContributionKind::Toxic
            ),
            Operation::If {
                then_operations,
                else_operations,
                ..
            } => !holds_contribution(then_operations) && !holds_contribution(else_operations),
            Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::ConstDuration { .. }
            | Operation::ConstScheduleBoundary { .. }
            | Operation::ConstVoteDomain { .. }
            | Operation::ConstEntryValueDomain { .. }
            | Operation::ConstCapturedRule { .. }
            | Operation::ConstCombatMembership { .. }
            | Operation::AsObjectSet { .. }
            | Operation::ConstSubtype { .. }
            | Operation::LoadCapture { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::SelectEntering { .. }
            | Operation::AggregateObjects { .. }
            | Operation::CountMoves { .. }
            | Operation::ValidateTarget { .. }
            | Operation::CalculateCost { .. }
            | Operation::PayCost { .. }
            | Operation::Choose { .. }
            | Operation::ChooseOutsideCard { .. }
            | Operation::Capture { .. }
            | Operation::CheckedSubtractFloorZero { .. }
            | Operation::CheckedAdd { .. }
            | Operation::CheckedSubtract { .. }
            | Operation::CompareInt { .. }
            | Operation::CheckedDivide { .. }
            | Operation::CheckedNegate { .. }
            | Operation::IntegerFunction { .. }
            | Operation::CheckedMultiply { .. }
            | Operation::AsTarget { .. }
            | Operation::ProposeEvent { .. }
            | Operation::ProposeEventWithResult { .. }
            | Operation::ProposeZoneMoveThen { .. }
            | Operation::ReplaceDamage { .. }
            | Operation::NativeCall { .. }
            | Operation::ApplyAction { .. }
            | Operation::EmitSpellCostAdjustment { .. }
            | Operation::ChangeSpell { .. }
            | Operation::EmitPlayPermission { .. }
            | Operation::EmitProtection { .. }
            | Operation::EmitProhibition { .. }
            | Operation::EmitGraveyardExile { .. }
            | Operation::EmitDamageRule { .. }
            | Operation::EmitRestriction { .. }
            | Operation::ForEach { .. }
            | Operation::Simultaneous { .. }
            | Operation::Return
            | Operation::Fail { .. } => true,
        })
}

fn holds_contribution(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::EmitContribution { .. } | Operation::If { .. } | Operation::ForEach { .. }
        )
    })
}

/// Whether an earlier operation leaves what every object is unchanged. An
/// action that this list does not name can copy, transform or animate.
fn keeps_facts_in(operation: &Operation) -> bool {
    match operation {
        Operation::ApplyAction { kind, .. } => matches!(
            kind,
            ActionKind::AddResource
                | ActionKind::AddValidatedResource
                | ActionKind::ProduceColoredMana
                | ActionKind::ProducePhaseMana
                | ActionKind::CreateDamageEffect
                | ActionKind::ChooseDamageSource
                | ActionKind::SetObjectTapped
                | ActionKind::CounterStackObject
                | ActionKind::DestroyObject
                | ActionKind::DestroyObjects
                | ActionKind::RegenerateObject
                | ActionKind::RelocateObject
                | ActionKind::ObjectSetZoneChange
                | ActionKind::SacrificeObject
                | ActionKind::ShuffleLibrary
                | ActionKind::CreateContinuousEffect
                | ActionKind::CreatePreventionShield
                | ActionKind::Fight
                | ActionKind::RestrictObjectUntap
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations
            .iter()
            .chain(else_operations)
            .all(keeps_facts_in),
        Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } => {
            operations.iter().all(keeps_facts_in)
        }
        Operation::NativeCall { .. } => false,
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::SelectMatching { .. }
        | Operation::SelectEntering { .. }
        | Operation::AggregateObjects { .. }
        | Operation::CountMoves { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::ChooseOutsideCard { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::IntegerFunction { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitSpellCostAdjustment { .. }
        | Operation::ChangeSpell { .. }
        | Operation::EmitPlayPermission { .. }
        | Operation::EmitProtection { .. }
        | Operation::EmitProhibition { .. }
        | Operation::EmitGraveyardExile { .. }
        | Operation::EmitDamageRule { .. }
        | Operation::EmitRestriction { .. }
        | Operation::Return
        | Operation::Fail { .. } => true,
    }
}

/// A conjunction of the same object test across every index of one permanent
/// target group, such as "If you control neither creature". Lowered as the
/// negation of a single membership test over `group.objects`, keeping the
/// post-effect read inside the instruction cursor (rules 608.2b and 608.2c).
pub(super) fn group_all(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<(Register, bool)>> {
    let ir::Condition::AllOf(parts) = condition else {
        return None;
    };
    if parts.len() < 2 {
        return None;
    }
    let (first_inner, inverted) = flow::polarity(&parts[0]);
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::Target {
            slot,
            index: first_index,
        },
        filter: first_filter,
    } = first_inner
    else {
        return None;
    };
    let group = scope.bindings.group(slot.0)?;
    if !group.permanent || usize::from(group.maximum) != parts.len() {
        return None;
    }
    let first_json = serde_json::to_value(first_filter).ok()?;
    let mut seen = BTreeSet::new();
    seen.insert(*first_index);
    for part in &parts[1..] {
        let (inner, part_inverted) = flow::polarity(part);
        let ir::Condition::ObjectMatches {
            object:
                ir::ObjectRef::Target {
                    slot: part_slot,
                    index,
                },
            filter,
        } = inner
        else {
            return None;
        };
        if part_inverted != inverted
            || part_slot.0 != slot.0
            || !seen.insert(*index)
            || serde_json::to_value(filter).ok().as_ref() != Some(&first_json)
        {
            return None;
        }
    }
    if seen.len() != parts.len()
        || seen.iter().max().copied() != u16::try_from(parts.len() - 1).ok()
    {
        return None;
    }
    let now = scope.emitter.reading_initial_state();
    let inner_filter = if inverted {
        first_filter
    } else if let ir::ObjectFilter::Not(inner) = first_filter {
        inner.as_ref()
    } else {
        first_filter
    };
    let negate_predicate = !inverted && !matches!(first_filter, ir::ObjectFilter::Not(_));
    let lowered = (|| {
        scope.emitter.open_block();
        let reads = filter::Reads {
            computed: true,
            source: true,
            ..filter::Reads::default()
        };
        let selection = lowering.field("filter", |lowering| {
            filter::lower_reading(lowering, scope, reads, inner_filter)
        });
        let selection = match selection {
            Ok(selection) => selection,
            Err(refused) => {
                scope.emitter.close_block();
                return Err(refused);
            }
        };
        let Some(predicate) = selection.predicate.filter(|_| selection.zone.is_none()) else {
            scope.emitter.close_block();
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Engine("facts of a tested object that no register holds"),
            ));
        };
        let invariant = !now && exchange_preserves_controllers(scope, group, &predicate);
        if !(now || invariant) {
            scope.emitter.close_block();
            return Err(lowering.refuse(
                "Condition",
                condition,
                NodeCapability::Slot("moment of an object condition"),
            ));
        }
        let predicate = if negate_predicate {
            ObjectPredicate::Not(Box::new(predicate))
        } else {
            predicate
        };
        let inputs = match filter::registers(lowering, scope, selection.inputs) {
            Ok(inputs) => inputs,
            Err(refused) => {
                scope.emitter.close_block();
                return Err(refused);
            }
        };
        let matched = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::SelectMatching {
            out: matched,
            objects: group.objects,
            predicate,
            inputs,
            maximum: group.maximum,
        });
        let size = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: size,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![matched],
        });
        let one = scope.emitter.constant(1);
        let occupied = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::CompareInt {
            out: occupied,
            comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            left: size,
            right: one,
        });
        let operations = scope.emitter.close_block();
        for op in operations {
            if invariant {
                scope.emitter.push_prelude(op);
            } else {
                scope.emitter.push(op);
            }
        }
        Ok((occupied, true))
    })();
    Some(lowered)
}

/// Exchanging control of a two-object target group permutes its controllers
/// (or leaves both unchanged if the exchange fails, rule 701.12a-b), so any
/// controller membership test across the whole group is invariant.
fn exchange_preserves_controllers(
    scope: &Scope,
    group: TargetGroup,
    predicate: &ObjectPredicate,
) -> bool {
    let controller_test = matches!(
        predicate,
        ObjectPredicate::ControlledBy(_) | ObjectPredicate::ControlledByOpponentOf(_)
    );
    group.maximum == 2
        && controller_test
        && scope.emitter.effects().all(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::ExchangeControl,
                    inputs,
                    ..
                } if inputs.as_slice() == [group.objects]
            )
        })
}

#[cfg(test)]
#[path = "resolving_object_tests.rs"]
mod tests;
