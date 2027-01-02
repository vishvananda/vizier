//! Owner of one `ir::ObjectRef`: the object that an instruction, a filter,
//! a number or a condition names, as a register.
//!
//! A reference has one meaning in one ability. A reader asks for it at one of
//! two moments and says only what kind of object it needs:
//!
//! - [`lower_object`] gives the operand of an action. An object that can leave
//!   before the action is a target value there, so an action on an object that
//!   is no longer where it was does nothing (rules 608.2b and 400.7).
//! - [`known`] gives the object itself, which a number, a comparison or a copy
//!   reads. It is current while the object stays, and the object as it last
//!   existed after it left (rules 608.2h and 603.10a).
//!
//! Work: each reference takes a constant number of operations.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, QueryKind, Register, ValueType};

use super::bindings::{EventBinding, Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::objects::{as_target, is_source};

/// Whether two references are written the same, so they name one object.
pub(super) fn same(left: &ir::ObjectRef, right: &ir::ObjectRef) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

/// Resolve an attachment reached through the sole announced target.
fn attached_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    attachment: &ir::ObjectRef,
) -> Lowered<Register> {
    // A whole-program target has just been validated. Other frames
    // need a current-incarnation binding: CurrentObject may follow a
    // successor, while AttachedObject can read last-known information.
    let ir::ObjectRef::Target { slot, index } = attachment else {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("attached permanent of this object"),
        ));
    };
    if slot.0 != 0 || *index != 0 || !scope.bindings.single_permanent_target() {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("attached permanent of one of several targets"),
        ));
    }
    let target = scope
        .bindings
        .target(slot.0, *index)
        .ok_or_else(|| {
            let gap = NodeCapability::Engine("a target that this frame does not hold");
            lowering.refuse("ObjectRef", object, gap)
        })?
        .register;
    // The first effect moves the target. Its host is read before that effect,
    // which is what its last known information holds (rule 608.2h).
    let moved = scope.extent != Extent::Whole;
    if moved && !scope.emitter.first_effect_moves(&[target]) {
        let gap = NodeCapability::Engine("attached permanent after a step");
        return Err(lowering.refuse("ObjectRef", object, gap));
    }
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.open_block();
    let attachment = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: attachment,
        kind: vizier_rules::QueryKind::TargetObject,
        inputs: vec![target],
    });
    let host = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: host,
        kind: vizier_rules::QueryKind::AttachedObject,
        inputs: vec![attachment],
    });
    for operation in scope.emitter.close_block() {
        if moved {
            scope.emitter.push_prelude(operation);
        } else {
            scope.emitter.push(operation);
        }
    }
    Ok(as_target(scope, host))
}

/// The register holding one referenced object.
pub fn lower_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    if let Some(source) = super::ability_source::object(scope, object) {
        return Ok(source);
    }
    if let Some(bearers) = super::ring_bearer::set(lowering, scope, object) {
        let bearer = sole(scope, bearers?);
        return Ok(as_target(scope, bearer));
    }
    if let Some(captured) = scheduled(scope, object) {
        return Ok(captured);
    }
    if let Some(receipt) = super::receipt_value::object(lowering, scope, object) {
        return Ok(as_target(scope, receipt));
    }
    if let Some(item) = visited_object(scope, object) {
        return Ok(as_target(scope, item));
    }
    if matches!(object, ir::ObjectRef::Affected)
        && let Some(item) = scope.affected_item
    {
        return Ok(item);
    }
    if matches!(object, ir::ObjectRef::GrantingObject)
        && let Some(origin) = granting_object(scope)
    {
        return Ok(as_target(scope, origin));
    }
    match object {
        ir::ObjectRef::BlockPair(role) => {
            if let Some((_, target)) = scope
                .scheduled_pair
                .filter(|(subject, _)| super::event_pair::opposite(*subject, role))
            {
                return Ok(target);
            }
            if let Some(other) = pair_object(scope, role) {
                return Ok(as_target(scope, other));
            }
            if own_pair_role(scope, role) {
                return lower_object(lowering, scope, &ir::ObjectRef::Source);
            }
            Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine(
                    "no record of the opposite creature of a block pair in this frame",
                ),
            ))
        }
        ir::ObjectRef::Target { slot, index } => {
            if let Some(target) = scope.bindings.target(slot.0, *index) {
                return Ok(target.register);
            }
            if let Some(held) = super::held_target::object(lowering, scope, slot.0, *index) {
                return Ok(as_target(scope, held));
            }
            // "Up to one target" is bound as a set of at most one. Its
            // member is a target value, so an instruction on an absent one
            // is skipped, and a departed one still has a controller and an
            // owner (rules 608.2b and 608.2h).
            if *index == 0
                && let Some(group) = scope.bindings.group(slot.0)
                && group.maximum == 1
            {
                let permanent = sole(scope, group.objects);
                return Ok(as_target(scope, permanent));
            }
            let gap = if scope.bindings.group(slot.0).is_some() {
                "one object of a group of targets"
            } else {
                "a target that this frame does not hold"
            };
            Err(lowering.refuse("ObjectRef", object, NodeCapability::Engine(gap)))
        }
        ir::ObjectRef::RecipientObject { slot, index }
            if scope
                .creature_recipient
                .is_some_and(|(s, i, _)| s == slot.0 && i == *index) =>
        {
            Ok(scope.creature_recipient.expect("checked recipient").2)
        }
        ir::ObjectRef::Earlier {
            what: ir::EarlierObjects::SpellBecame,
            by: None,
        } => scope.spell_permanent.ok_or_else(|| {
            lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Binding("permanent the spell became"),
            )
        }),
        // The source as a target value: validated as the live source when
        // the frame announces no target, else read as the source object
        // (rule 400.7: a source that left its zone is a new object).
        ir::ObjectRef::Source => {
            if let Some(source) = scope.spell_source_target() {
                return Ok(source);
            }
            if scope.source_entry
                && scope.vote.is_some()
                && let Some(source) = scope.source_object()
            {
                return Ok(as_target(scope, source));
            }
            if let Some(source) = scope.source() {
                return Ok(source);
            }
            scope
                .source_object()
                .or_else(|| scope.spell_source_count())
                .map(|source| as_target(scope, source))
                .ok_or_else(|| {
                    // A cast trigger keeps its spell for a copy alone.
                    let missing = if scope.subject_role == super::event_subject::Role::OwnCast {
                        NodeCapability::Engine(
                            "the cast spell as an object of its own cast trigger",
                        )
                    } else {
                        NodeCapability::Engine("the source as an object in this frame")
                    };
                    lowering.refuse("ObjectRef", object, missing)
                })
        }
        // The sole permanent target is checked at resolution. Select its
        // present partner at this instruction, without targeting that partner.
        ir::ObjectRef::PairedWith(member)
            if scope.bindings.single_permanent_target()
                && matches!(member.as_ref(), ir::ObjectRef::Target { .. }) =>
        {
            let holder = known(lowering, scope, member)?;
            let relation = scope
                .emitter
                .constant(vizier_rules::ObjectRelationKind::Paired.runtime_tag());
            let selected = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.require(Capability::CandidateSelection);
            scope.emitter.push(Operation::Select {
                out: selected,
                selector: vizier_rules::SelectorKind::RelatedObjectsOfObject,
                inputs: vec![holder, relation],
                maximum: 1,
            });
            let partner = sole(scope, selected);
            Ok(as_target(scope, partner))
        }
        ir::ObjectRef::AttachedTo(attachment)
            if matches!(attachment.as_ref(), ir::ObjectRef::Target { .. }) =>
        {
            attached_target(lowering, scope, object, attachment)
        }
        // "The chosen creature" of a source that chose one as it entered
        // (rule 607.2d). The source can be known only as it last was.
        ir::ObjectRef::Chosen
            if super::chosen_filter::declared(lowering, crate::EntryValueKind::OtherCreature) =>
        {
            let source = known(lowering, scope, &ir::ObjectRef::Source)?;
            scope.emitter.require(Capability::StateQuery);
            let chosen = scope.emitter.register(ValueType::Object);
            scope.emitter.push(Operation::Query {
                out: chosen,
                kind: vizier_rules::QueryKind::ChosenObject,
                inputs: vec![source],
            });
            Ok(as_target(scope, chosen))
        }
        ir::ObjectRef::AttachedTo(attachment) => {
            super::attachment::current_host(lowering, scope, object, attachment)
        }
        ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) => {
            super::attachment::attached_host(lowering, scope, object, attachment)
        }
        ir::ObjectRef::AuraAfterEnchantedLeft { aura, host }
            if matches!(aura.as_ref(), ir::ObjectRef::Source)
                && matches!(host.as_ref(), ir::ObjectRef::EventSubject)
                && scope.graveyard_successor == EventBinding::Aura
                && scope.emitter.body_is_empty() =>
        {
            // The trigger follows the Aura's first successor, including
            // a move by state-based actions (rules 400.7 and 704.5m).
            let card = scope.emitter.parameter(ValueType::Object);
            scope.controller();
            let target = scope.emitter.register(ValueType::Target);
            let owner = scope.emitter.register(ValueType::Player);
            scope.emitter.require(Capability::OwnerQuery);
            scope.emitter.push(Operation::Query {
                out: owner,
                kind: vizier_rules::QueryKind::ObjectOwner,
                inputs: vec![card],
            });
            scope.emitter.push(Operation::AsTarget {
                out: target,
                input: card,
            });
            scope.graveyard_successor = EventBinding::AuraRead { target, owner };
            Ok(target)
        }
        // Index zero of the singleton event destination in its actual
        // zone is the captured card.
        ir::ObjectRef::Query { objects, index: 0 }
            if let Some(kind) =
                super::event_successor::card_zone(scope.event_successor_zone, objects) =>
        {
            super::event_successor::read(lowering, scope, object, Some(kind))
        }
        // "That card" without a named zone is the captured card wherever
        // the event put it.
        ir::ObjectRef::Discarded if scope.discarded_card.is_some() => {
            super::event_successor::read(lowering, scope, object, None)
        }
        ir::ObjectRef::EventDestination if scope.event_successor_zone.is_some() => {
            super::event_successor::read(lowering, scope, object, None)
        }
        // The damage event retains its recipient even when the Aura
        // moves to a different creature before the trigger resolves.
        ir::ObjectRef::Damage(ir::DamageSubject::Recipient)
            if scope.subject_role == super::event_subject::Role::DamageRecipient =>
        {
            let recipient = *scope
                .subject_reference
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
            Ok(as_target(scope, recipient))
        }
        ir::ObjectRef::EventSubject if lowering.replaced_actor => {
            let actor = *scope
                .event_subject
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Target));
            Ok(actor)
        }
        ir::ObjectRef::EventSubject | ir::ObjectRef::Damage(ir::DamageSubject::Recipient)
            if lowering.replaced_recipient =>
        {
            let recipient = *scope
                .replaced_object
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
            Ok(as_target(scope, recipient))
        }
        ir::ObjectRef::Damage(ir::DamageSubject::Source) if lowering.replaced_source => {
            let source = super::receipt_value::dealer(lowering, scope);
            Ok(as_target(scope, source))
        }
        ir::ObjectRef::EventSubject | ir::ObjectRef::Damage(..) if is_source(scope, object) => {
            lower_object(lowering, scope, &ir::ObjectRef::Source)
        }
        // The spell that a cast trigger observed (rules 603.2 and 608.2h).
        ir::ObjectRef::EventSubject if scope.subject_role.observes_spell() => {
            let spell = super::event_subject::cast_spell(scope);
            Ok(as_target(scope, spell))
        }
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventOther | ir::ObjectRef::Damage(..)
            if super::event_subject::names_permanent(scope, object) =>
        {
            super::event_subject::permanent_operand(lowering, scope, object)
        }
        // "A creature blocks or becomes blocked by this creature": one
        // observer of both directions, whose subject is the other creature
        // of the pair (rules 509.3a and 509.3d).
        ir::ObjectRef::EventSubject
            if scope.pair == Some(crate::TriggerSubject::Any)
                && scope.event_subject.is_none()
                && let Some(other) = pair_object(scope, &ir::BlockRole::Other) =>
        {
            Ok(as_target(scope, other))
        }
        // Every event of the trigger happens to the source, so "it" is the
        // source where no observation binds another object.
        ir::ObjectRef::EventSubject
            if scope.event_is_source
                && scope.event_subject.is_none()
                && scope.observed_permanent.is_none_or(|observed| {
                    observed == super::event_subject::ObservedPermanent::Other
                }) =>
        {
            lower_object(lowering, scope, &ir::ObjectRef::Source)
        }
        ir::ObjectRef::EventSubject
            if scope.extent == Extent::Whole
                || (scope.extent == Extent::Step && scope.step_host_payment_branch) =>
        {
            if scope.observed_permanent == Some(super::event_subject::ObservedPermanent::StepHost)
                && scope.event_subject.is_none()
            {
                scope.event_subject = Some(scope.emitter.parameter(ValueType::Target));
            }
            let target = scope.event_subject.ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("the object of this event at its observer"),
                )
            })?;
            scope.event_subject_read = true;
            Ok(target)
        }
        // The spell or ability that chose the target (rule 603.2). It can
        // be gone when the ability resolves, so it is read as a target.
        ir::ObjectRef::EventStackObject if scope.subject_role.observes_targeting() => {
            let observed = *scope
                .targeting_stack
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
            Ok(as_target(scope, observed))
        }
        ir::ObjectRef::SoleTargetOf(spell)
            if super::stack_target::names_cast_spell(scope.subject_role, spell) =>
        {
            let targets = super::references::sole_target(scope, spell).ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("sole target of another spell"),
                )
            })?;
            let target = sole(scope, targets);
            Ok(as_target(scope, target))
        }
        ir::ObjectRef::Primitive { .. }
        | ir::ObjectRef::AbilityHolder
        | ir::ObjectRef::Discarded
        | ir::ObjectRef::Damage(..)
        | ir::ObjectRef::Query { .. }
        | ir::ObjectRef::Candidate
        | ir::ObjectRef::Affected
        | ir::ObjectRef::EventSubject
        | ir::ObjectRef::EventDestination
        | ir::ObjectRef::Chosen
        | ir::ObjectRef::Bound(..)
        | ir::ObjectRef::Result { .. }
        | ir::ObjectRef::EventStackObject
        | ir::ObjectRef::RecipientObject { .. }
        | ir::ObjectRef::EventOther
        | ir::ObjectRef::MadeHere
        | ir::ObjectRef::ChosenBy { .. }
        | ir::ObjectRef::GrantingObject
        | ir::ObjectRef::PairedWith(..)
        | ir::ObjectRef::SoleTargetOf(..)
        | ir::ObjectRef::Recorded { .. }
        | ir::ObjectRef::Earlier { .. }
        | ir::ObjectRef::SourceOf(..)
        | ir::ObjectRef::Scoped
        | ir::ObjectRef::RingBearer(..)
        | ir::ObjectRef::HauntedBy(..)
        | ir::ObjectRef::NthChosen { .. }
        | ir::ObjectRef::TheOther { .. }
        | ir::ObjectRef::AtEnd { .. }
        | ir::ObjectRef::AuraAfterEnchantedLeft { .. }
        | ir::ObjectRef::MoveArrivalAt { .. }
        | ir::ObjectRef::MoveArrivalFrom { .. }
        | ir::ObjectRef::CurrentCard(..)
        | ir::ObjectRef::PermanentFromCast(..)
        | ir::ObjectRef::LastLinkedExile { .. } => {
            // An action on an earlier or paid object takes it as a target
            // value, so it does nothing once the object is gone (rule 400.7).
            if matches!(
                object,
                ir::ObjectRef::Result { .. }
                    | ir::ObjectRef::Recorded { .. }
                    | ir::ObjectRef::Query { .. }
                    | ir::ObjectRef::Earlier { .. }
            ) && let Some(earlier) = super::references::object(lowering, scope, object)
            {
                return earlier.map(|earlier| as_target(scope, earlier));
            }
            Err(lowering.refuse("ObjectRef", object, gap_in(scope, object)))
        }
    }
}

/// The object of the current visit of a loop over objects, if `object` names
/// it.
pub(super) fn visited_object(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    let ir::ObjectRef::Bound(id) = object else {
        return None;
    };
    scope
        .loop_object
        .and_then(|(binding, item)| (binding == id.0).then_some(item))
}

/// The object that `object` names, as an object value. A value, a comparison
/// or a copy reads this and never loses last known information.
pub(super) fn known(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    if let Some(item) = visited_object(scope, object) {
        return Ok(item);
    }
    if matches!(object, ir::ObjectRef::Affected)
        && let Some(item) = scope.affected_item
    {
        return Ok(item);
    }
    if let Some(subject) = super::references::object(lowering, scope, object) {
        return subject;
    }
    if matches!(object, ir::ObjectRef::GrantingObject)
        && let Some(origin) = granting_object(scope)
    {
        return Ok(origin);
    }
    // A condition of an event reads the event's object by its role.
    if matches!(object, ir::ObjectRef::EventSubject)
        && scope.condition_object
        && !scope.subject_role.observes_spell()
        && !is_source(scope, object)
    {
        return Ok(super::condition_frame::event_object(scope));
    }
    if is_source(scope, object) {
        // A resolving spell reads the object of itself on the stack.
        return scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .or_else(|| scope.spell_source_count())
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    object,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            });
    }
    if let ir::ObjectRef::BlockPair(role) = object
        && scope.scheduled_pair.is_none()
        && let Some(other) = pair_object(scope, role)
    {
        return Ok(other);
    }
    if let ir::ObjectRef::BlockPair(role) = object
        && own_pair_role(scope, role)
    {
        return known(lowering, scope, &ir::ObjectRef::Source);
    }
    if let ir::ObjectRef::AttachedTo(attachment)
    | ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object
        && matches!(attachment.as_ref(), ir::ObjectRef::Source)
    {
        return super::attachment::attached_host_object(lowering, scope, object, attachment);
    }
    // A target slot can also take a player, which names no object.
    if let ir::ObjectRef::Target { slot, index } = object
        && !scope.bindings.target(slot.0, *index).is_some_and(|target| {
            target.permanent
                || scope.bindings.card_targets.contains(&target.register)
                || scope.bindings.spell_targets.contains(&target.register)
        })
    {
        let gap = NodeCapability::Engine("the object of a target that can be a player");
        return Err(lowering.refuse("ObjectRef", object, gap));
    }
    let operand = lower_object(lowering, scope, object)?;
    Ok(object_of(scope, operand))
}

/// A permanent target as a target value. "Up to one target" is bound as a
/// set of at most one, whose member is absent when none was chosen.
pub(super) fn permanent_target(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    // "Goad it" after a move names the new object that the move made (rule
    // 400.7j). It is absent when the move did not happen (rule 609.3).
    if let ir::ObjectRef::Result { .. } = object {
        let named = super::result_objects::one(scope, object)?;
        let permanent = if named.value_type == ValueType::ObjectSet {
            sole(scope, named)
        } else {
            named
        };
        return Some(as_target(scope, permanent));
    }
    let ir::ObjectRef::Target { slot, index } = object else {
        return None;
    };
    if let Some(binding) = scope.bindings.target(slot.0, *index) {
        return binding.permanent.then_some(binding.register);
    }
    let group = scope
        .bindings
        .group(slot.0)
        .filter(|group| *index == 0 && group.permanent && group.maximum == 1)?;
    let permanent = sole(scope, group.objects);
    Some(as_target(scope, permanent))
}

/// The only member of a set, which is absent when the set is empty.
pub(super) fn sole(scope: &mut Scope, set: Register) -> Register {
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out,
        kind: vizier_rules::QueryKind::SoleObject,
        inputs: vec![set],
    });
    out
}

/// The object of a target value, read before an earlier instruction moves it.
pub(super) fn object_of(scope: &mut Scope, operand: Register) -> Register {
    if operand.value_type != ValueType::Target {
        return operand;
    }
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Object);
    scope.emitter.read_property(
        operand,
        Operation::Query {
            out,
            kind: QueryKind::TargetObject,
            inputs: vec![operand],
        },
    );
    out
}

/// The captured target value of a delayed body for `object`.
pub(super) fn scheduled(scope: &Scope, object: &ir::ObjectRef) -> Option<Register> {
    let (named, captured) = scope.scheduled_object.as_ref()?;
    named.names(object).then_some(*captured)
}

/// The event's object that `object` names, as the event left it: a parameter
/// that keeps last known information (rules 603.10a and 608.2h). `None` if
/// `object` names no such object or the frame binds none.
pub(super) fn event_object(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    if matches!(object, ir::ObjectRef::EventSubject) {
        return super::event_subject::observed_object(scope);
    }
    if matches!(object, ir::ObjectRef::EventOther) {
        return super::event_subject::second_object(scope);
    }
    let ir::ObjectRef::Damage(side) = object else {
        return None;
    };
    if let Some(stored) = super::event_subject::damage_object(scope, object, *side) {
        return Some(stored);
    }
    if *side == ir::DamageSubject::Recipient
        && scope.subject_role == super::event_subject::Role::DamageRecipient
    {
        return Some(
            *scope
                .subject_reference
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object)),
        );
    }
    None
}

/// The permanent that grants an ability, as a reference that keeps last known
/// information (rules 113.7a and 608.2h): its own cost can take it
/// off the battlefield. Each use queries the one parameter, which tells the
/// engine which parameter to bind.
pub(super) fn granting_object(scope: &mut Scope) -> Option<Register> {
    if !scope.granting_object_available
        || !matches!(
            scope.resolution,
            Resolution::Activated | Resolution::Triggered
        )
    {
        return None;
    }
    let parameter = *scope
        .granting_object
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
    let out = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::GrantingObject,
        inputs: vec![parameter],
    });
    Some(out)
}

/// The other creature of a block pair. The collector captures it when the
/// event occurs, as a reference that keeps last known information.
pub(super) fn pair_object(scope: &mut Scope, role: &ir::BlockRole) -> Option<Register> {
    // Each step of the body reads the one captured creature.
    if scope.extent == Extent::Branch {
        return None;
    }
    let Some(
        subject @ (crate::TriggerSubject::Any
        | crate::TriggerSubject::CombatAttacker
        | crate::TriggerSubject::CombatBlocker
        | crate::TriggerSubject::EachBlockedAttacker { .. }
        | crate::TriggerSubject::EachBlockingCreature { .. }
        | crate::TriggerSubject::AttachedObject),
    ) = scope.pair
    else {
        return None;
    };
    // The observer of one side knows which side the other creature has. An
    // observer of both sides, or of an attached creature, must keep the
    // attacker and the blocker to name one of them.
    let named = !super::event_pair::opposite(subject, role);
    if named
        && !matches!(
            subject,
            crate::TriggerSubject::Any | crate::TriggerSubject::AttachedObject
        )
        && !subject.observes_block_pairs()
    {
        return None;
    }
    let other = *scope
        .pair_object
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
    if !named {
        return Some(other);
    }
    let [attacker, blocker] = *scope.pair_members.get_or_insert_with(|| {
        [
            scope.emitter.parameter(ValueType::Object),
            scope.emitter.parameter(ValueType::Object),
        ]
    });
    match role {
        ir::BlockRole::Attacker => Some(attacker),
        ir::BlockRole::Blocker => Some(blocker),
        ir::BlockRole::Other => Some(other),
    }
}

/// Whether `role` names the source itself: the creature whose block or
/// whose being blocked the ability observes (rules 509.3a and 509.3d).
fn own_pair_role(scope: &Scope, role: &ir::BlockRole) -> bool {
    use crate::TriggerSubject as Subject;
    scope.extent != Extent::Branch
        && scope.scheduled_pair.is_none()
        && matches!(
            scope.pair,
            Some(subject @ (Subject::CombatAttacker | Subject::CombatBlocker))
                if !super::event_pair::opposite(subject, role)
        )
}

/// The part that no operand supplies for "that card".
pub(super) fn queried_gap(objects: &ir::ObjectSet) -> NodeCapability {
    use NodeCapability::Engine;
    if let ir::ObjectSet::InZone { objects, .. } = objects
        && matches!(
            objects.as_ref(),
            ir::ObjectSet::One(ir::ObjectRef::EventDestination | ir::ObjectRef::Discarded)
        )
    {
        // A capture takes the card of one zone change only.
        Engine("capture of the card that this trigger's event made")
    } else if super::objects::cards_exiled_with_source(objects) {
        // No selector reads the records of a linked exile.
        Engine("read of a linked exiled card")
    } else if matches!(objects, ir::ObjectSet::ExileUntilMatches(_)) {
        Engine("card that an exile-until instruction stops at")
    } else if matches!(objects, ir::ObjectSet::CostObjects { .. }) {
        // A payment keeps each object as it was chosen.
        Engine("new object that a cost payment made")
    } else if matches!(objects, ir::ObjectSet::Observed(_)) {
        // A look or a reveal keeps a set, not the one card as an operand.
        Engine("no operand for the one card that an instruction looked at")
    } else if matches!(objects, ir::ObjectSet::Matching { .. }) {
        Engine("no operand for the one matching card of an earlier instruction")
    } else if matches!(
        objects,
        ir::ObjectSet::Transition {
            phase: ir::ObjectPhase::Before,
            ..
        }
    ) {
        Engine("no record of a moved card as it was before the move")
    } else if matches!(objects, ir::ObjectSet::Transition { .. }) {
        // Only a zone move reports its arrivals.
        Engine("arrival of a destroyed or library card")
    } else {
        Engine("object named by a query that no capture keeps")
    }
}

/// The gap of a reference, which names what the earlier instruction did not
/// record when the reference is to its result.
pub(super) fn gap_in(scope: &Scope, object: &ir::ObjectRef) -> NodeCapability {
    if let ir::ObjectRef::Result { result, .. } = object {
        return NodeCapability::Engine(super::receipt::unread(scope, result.0));
    }
    gap(object)
}

/// What a frame or the engine lacks for a reference that no owner arm binds.
pub(super) fn gap(object: &ir::ObjectRef) -> NodeCapability {
    use NodeCapability::{Binding, Engine};
    match object {
        ir::ObjectRef::Primitive { .. } => Engine("rules-defined primitive object"),
        ir::ObjectRef::AbilityHolder => Engine("holder of a keyword ability"),
        ir::ObjectRef::Discarded => Engine("receipt of a discarded card"),
        ir::ObjectRef::Damage(..) => Engine("an object of this damage event at its observer"),
        ir::ObjectRef::Query { objects, .. } => queried_gap(objects),
        ir::ObjectRef::Candidate => Binding("filter candidate"),
        ir::ObjectRef::Source => Engine("the source as an object in this frame"),
        ir::ObjectRef::AttachedTo(..) | ir::ObjectRef::AttachedToCurrentOrLastKnown(..) => {
            Engine("attached permanent as an operand in this frame")
        }
        ir::ObjectRef::Affected => Engine("each affected object as an operand"),
        ir::ObjectRef::Target { .. } => Engine("a target that this frame does not hold"),
        ir::ObjectRef::EventSubject => Engine("the object of this event in this frame"),
        ir::ObjectRef::BlockPair(..) => {
            Engine("no record of the opposite creature of a block pair")
        }
        ir::ObjectRef::EventDestination => {
            Engine("the card of an event that is not a move into a graveyard or into exile")
        }
        ir::ObjectRef::Chosen => Engine("object chosen by a linked ability"),
        ir::ObjectRef::Bound(..) => Binding("loop object"),
        ir::ObjectRef::Result { .. } => Engine("one object of an earlier instruction's receipt"),
        ir::ObjectRef::EventStackObject => Engine("stack object of a targeting event"),
        ir::ObjectRef::RecipientObject { .. } => Engine("the damaged object at its observer"),
        ir::ObjectRef::EventOther => Engine("the second object of this event at its observer"),
        ir::ObjectRef::MadeHere => Engine("object that a linked ability made"),
        ir::ObjectRef::ChosenBy { .. } => Engine("object that one player chose in a loop"),
        ir::ObjectRef::GrantingObject => Engine("object that granted the ability"),
        ir::ObjectRef::PairedWith(..) => {
            Engine("paired creature outside a single permanent target frame")
        }
        ir::ObjectRef::SoleTargetOf(..) => Engine("sole target of another spell"),
        ir::ObjectRef::Recorded { .. } => Engine("object recorded by an earlier instruction"),
        ir::ObjectRef::Earlier { .. } => Engine("record of an earlier object"),
        ir::ObjectRef::SourceOf(..) => Engine("source of an ability on the stack"),
        ir::ObjectRef::Scoped => Binding("scoped object"),
        ir::ObjectRef::RingBearer(..) => Engine("ring-bearer as an operand"),
        ir::ObjectRef::HauntedBy(..) => Engine("haunted creature"),
        ir::ObjectRef::NthChosen { .. } => Engine("nth chosen object"),
        ir::ObjectRef::TheOther { .. } => Engine("the other of two objects"),
        ir::ObjectRef::AtEnd { .. } => Engine("end of an ordered set"),
        ir::ObjectRef::AuraAfterEnchantedLeft { .. } => {
            Engine("the Aura card beside other instructions or in a later program")
        }
        ir::ObjectRef::MoveArrivalAt { .. } | ir::ObjectRef::MoveArrivalFrom { .. } => {
            Engine("one arrival picked by its place or its origin")
        }
        ir::ObjectRef::CurrentCard(..) => Engine("current card of an object"),
        ir::ObjectRef::PermanentFromCast(..) => Engine("permanent that a cast spell became"),
        ir::ObjectRef::LastLinkedExile { .. } => Engine("last linked exiled card"),
    }
}
