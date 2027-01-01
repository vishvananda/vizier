//! Lower damage recipients, division and source captures.
use super::super::{choose_domain, targets};
use super::{
    Capability, Damage, DamageSource, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability,
    Operation, ProposalKind, Register, Scope, ValueType, attached_current, ir, objects, players,
    propose, protected_damage, values,
};
use crate::gather::Gather as _;
use vizier_rules::SelectorKind;

mod unpreventable;
pub(in super::super) use unpreventable::{branches as unpreventable_branches, deals_damage};

fn damage_after_payment(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    damage: &Damage<'_>,
) -> Lowered<()> {
    let (result, payer, _) = scope.variable_payment.ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("payment result"),
        )
    })?;
    let ir::Expr::Constant(amount @ 1..) = damage.amount else {
        return Err(lowering.refuse(
            "Expr",
            damage.amount,
            NodeCapability::Slot("variable payment damage amount"),
        ));
    };
    if !scope.final_step
        || !scope.emitter.body_is_empty()
        || !matches!(damage.source, ir::ObjectRef::Source)
        || !matches!(
            damage.recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        )
        || !matches!(damage.rider, Some(ir::DamageRider::Prevented(ir::Expr::Performed(id))) if id.0 == result)
        || !damage.preventable
        || !damage.additional.is_empty()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("variable payment damage"),
        ));
    }
    let recipient = players::lower_single_player(
        lowering,
        scope,
        if let ir::Recipients::Players(players) = damage.recipients {
            players
        } else {
            unreachable!()
        },
    )?;
    if recipient != payer {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("payment recipient"),
        ));
    }
    let Some(ir::DamageRider::Prevented(prevented)) = damage.rider else {
        unreachable!("validated prevention rider")
    };
    let paid = lowering.field("rider", |lowering| {
        values::lower_int(lowering, scope, prevented)
    })?;
    let total = scope.emitter.constant(*amount);
    let remaining = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: remaining,
        left: total,
        right: paid,
    });
    propose(
        scope,
        ProposalKind::Damage,
        Capability::DamageProposal,
        &[recipient, remaining],
    );
    scope.payment_alternate = Some(crate::compiler_effects::player_effect_trigger(
        *amount,
        false,
        ProposalKind::Damage,
    ));
    scope.variable_payment = None;
    Ok(())
}

/// The engine looks up the announced share by legal target. Never
/// redistribute an illegal target's share among the remaining targets.
fn divided_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &Damage<'_>,
    slot: &ir::TargetSlot,
) -> Lowered<()> {
    let from_source = names_source(scope, damage.source);
    let Some(division) = scope.bindings.division.as_mut().filter(|d| {
        !d.consumed
            && slot.0 == 0
            && damage.additional.is_empty()
            && from_source
            && match damage.recipients {
                ir::Recipients::Targets(group) => !d.objects && group.0 == slot.0,
                ir::Recipients::Objects(ir::ObjectSet::Targets(group)) => {
                    d.objects && group.0 == slot.0
                }
                ir::Recipients::Objects(..)
                | ir::Recipients::Players(..)
                | ir::Recipients::Union(..)
                | ir::Recipients::AttackedBy(..)
                | ir::Recipients::Target { .. }
                | ir::Recipients::Chosen
                | ir::Recipients::DamagedByEvent => false,
            }
    }) else {
        return Err(lowering.refuse(
            "Expr",
            damage.amount,
            NodeCapability::Binding("damage division"),
        ));
    };
    division.consumed = true;
    let target = scope.emitter.register(ValueType::Target);
    scope.emitter.require(Capability::DamageProposal);
    scope.emitter.push(Operation::Simultaneous {
        maximum: MAXIMUM_BOUNDED_ITEMS,
        operations: vec![Operation::ForEach {
            collection: division.targets,
            item: target,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, division.ability, division.group, division.total],
            }],
        }],
    });
    Ok(())
}

fn sacrifice_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    subtype: &'static str,
) -> Lowered<()> {
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    if !scope.final_step
        || !scope.emitter.body_is_empty()
        || !matches!(source, ir::ObjectRef::Source)
        || !matches!(
            recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !matches!(amount, ir::Expr::Constant(1..))
        || !*preventable
        || rider.is_some()
        || !additional.is_empty()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("sacrifice subtype damage"),
        ));
    }
    let ir::Expr::Constant(amount) = amount else {
        unreachable!()
    };
    scope.controller();
    scope.emitter.parameter(ValueType::ObjectSet);
    let program = crate::compiler_resolution_object::conditional_player_change(
        subtype,
        ProposalKind::Damage,
        *amount,
    );
    if !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("sacrifice subtype program"),
        ));
    }
    scope.sacrifice_subtype_used = true;
    Ok(())
}

pub(super) fn deal_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if scope.emitter.reads_spell_damage() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("damage after a rule about the creatures dealt damage this way"),
        ));
    }
    if let Some(result) = unpreventable::lower(lowering, scope, operation) {
        return result;
    }
    if scope.tapped_basic_lands.is_some() {
        return tapped_land_damage(lowering, scope, operation);
    }
    if scope.attached_destroy_pending {
        return destroyed_host(lowering, scope, operation);
    }
    if let Some(result) = other_bound_damage(lowering, scope, operation) {
        return result;
    }
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    let damage = &Damage {
        source,
        recipients,
        amount,
        rider: rider.as_ref(),
        additional,
        preventable: *preventable,
    };
    if scope.chosen_recipient.is_some() {
        return super::super::chosen_recipient::consume(lowering, scope, operation);
    }
    if std::mem::take(&mut scope.creature_damage_protection) {
        return protected_damage::consume(lowering, scope, operation, damage);
    }
    if scope.variable_payment.is_some() {
        return damage_after_payment(lowering, scope, operation, damage);
    }
    if let Some(result) = super::super::attached_damage::lower(lowering, scope, operation) {
        return result;
    }
    let (evenly, restriction) = division_and_restriction(damage);
    if let Some(gap) = restriction {
        return Err(lowering.refuse("Operation", operation, gap));
    }
    if matches!(
        scope.reattachment,
        Some(super::super::reattach::Reattachment::Destroyed)
    ) && matches!(damage.source, ir::ObjectRef::Source)
        && let ir::Recipients::Players(ir::PlayerSet::One(player)) = damage.recipients
        && super::super::reattach::controller(player)
        && let ir::Expr::Constant(amount @ 1..) = damage.amount
        && damage.additional.is_empty()
        && damage.rider.is_none()
    {
        scope.reattachment = Some(super::super::reattach::Reattachment::Choosing {
            damage: Some(*amount),
        });
        return Ok(());
    }
    let dealer = if names_source(scope, damage.source) {
        // A capture persists for following proposals. Switching back to
        // the resolving source would require explicitly rebinding it.
        if scope.damage_source == DamageSource::Explicit {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine(
                    "damage from the resolving source after damage from another source",
                ),
            ));
        }
        scope.damage_source = DamageSource::Implicit;
        None
    } else {
        let dealer = lowering.field("source", |lowering| {
            dealing_object(lowering, scope, damage.source)
        })?;
        // Once a program declares the damage capture, every proposal must
        // read it. Seed it before the first hit, even in a nested block.
        if scope.damage_source == DamageSource::Implicit {
            let source = scope.source_object().ok_or_else(|| {
                lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Slot("initial damage source"),
                )
            })?;
            scope.emitter.push_prelude(Operation::Capture {
                capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE,
                value: source,
            });
        }
        capture_damage_source(scope, dealer);
        scope.damage_source = DamageSource::Explicit;
        Some(dealer)
    };
    if let Some(ir::DamageRider::ExcessTo(player)) = damage.rider {
        return excess_damage(lowering, scope, operation, damage, (player, dealer));
    }
    if evenly {
        return evenly_divided_damage(lowering, scope, operation, damage);
    }
    if let ir::Expr::DistributedShare(slot) = damage.amount {
        return divided_damage(lowering, scope, damage, slot);
    }
    if !damage.additional.is_empty() {
        let additional = damage
            .additional
            .iter()
            .map(|part| (&part.recipients, &part.amount));
        let parts = std::iter::once((damage.recipients, damage.amount)).chain(additional);
        return damage_parts(lowering, scope, operation, damage, parts.gather());
    }
    // "N damage to target creature and N damage to you" is two parts.
    if let ir::Recipients::Union(parts) = damage.recipients
        && !objects::historical_damage_union(parts)
    {
        let parts = if let Some([first, second]) = target_and_controller(parts) {
            vec![(first, damage.amount), (second, damage.amount)]
        } else {
            vec![(damage.recipients, damage.amount)]
        };
        return damage_parts(lowering, scope, operation, damage, parts);
    }
    let amount = |lowering: &mut Lowering, scope: &mut Scope| {
        lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, damage.amount)
        })
    };
    let emit = |scope: &mut Scope, recipient, amount| {
        propose(
            scope,
            ProposalKind::Damage,
            Capability::DamageProposal,
            &[recipient, amount],
        );
    };
    // Source-entry resolutions receive the current attachment as a target.
    if scope.source_entry
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && matches!(damage.source, ir::ObjectRef::Source)
        && matches!(damage.recipients, ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(source))) if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        scope.uses_attached_object = true;
        let recipient = *scope
            .entry_attached_target
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Target));
        let amount = amount(lowering, scope)?;
        emit(scope, recipient, amount);
        return Ok(());
    }
    // Read the original dealer and the total from the same damage event,
    // even if the Aura enchants another creature by resolution (603.2).
    if scope.observed_permanent == Some(super::super::event_subject::ObservedPermanent::DealingHost)
        && let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)) =
            damage.recipients
        && let Some(subject) = super::super::event_subject::observed_object(scope)
    {
        let amount = amount(lowering, scope)?;
        let recipient = objects::as_target(scope, subject);
        emit(scope, recipient, amount);
        return Ok(());
    }
    if let ir::Recipients::Players(ir::PlayerSet::One(player @ ir::PlayerRef::ControllerOf(object))) =
        damage.recipients
        && matches!(object.as_ref(), ir::ObjectRef::EventSubject)
        && (matches!(
            scope.subject_role,
            super::super::event_subject::Role::DamageDealer
                | super::super::event_subject::Role::TappedOrActivated
        ) || scope.attached_payment_player.is_some())
    {
        let player = super::super::players::lower_player(lowering, scope, player)?;
        let amount = amount(lowering, scope)?;
        emit(scope, player, amount);
        return Ok(());
    }
    // A step event's subject is the active player. The deployed
    // source-relative count reads that same player at resolution; querying
    // it avoids introducing a second implicit trigger parameter.
    if matches!(
        damage.recipients,
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
    ) && matches!(
        scope.event_player,
        super::super::bindings::EventPlayer::TurnPlayer
    ) && matches!(damage.amount, ir::Expr::CountObjects(objects) if super::super::objects::active_player_chosen_color_nontokens(objects))
        && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
    {
        let amount = amount(lowering, scope)?;
        if scope.active_chosen_color_count != Some(amount) {
            return Err(lowering.refuse(
                "Expr",
                damage.amount,
                NodeCapability::Binding("active player chosen color count"),
            ));
        }
        let player = scope.emitter.register(ValueType::Player);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: player,
            kind: vizier_rules::QueryKind::ActivePlayer,
            inputs: Vec::new(),
        });
        emit(scope, player, amount);
        return Ok(());
    }
    // Damage accepts a player directly. A mana ability and a trigger's
    // resolution payment both bind the controller this way.
    if let ir::Recipients::Players(ir::PlayerSet::One(
        player @ (ir::PlayerRef::AbilityController
        | ir::PlayerRef::EventSubject
        | ir::PlayerRef::Bound(_)),
    )) = damage.recipients
    {
        let player = super::super::players::lower_player(lowering, scope, player)?;
        let amount = amount(lowering, scope)?;
        emit(scope, player, amount);
        return Ok(());
    }
    objects::each_recipient(lowering, scope, damage.recipients, amount, emit)?;
    if scope.extent == super::super::bindings::Extent::Step
        && let Some(result) = scope.result.filter(|id| *id != u32::MAX)
        && let ir::Expr::Constant(amount) = damage.amount
        && matches!(damage.recipients, ir::Recipients::Targets(_))
        && matches!(damage.source, ir::ObjectRef::Source)
    {
        scope.damage_receipt = Some((result, *amount));
    }
    Ok(())
}

/// Damage beyond lethal damage goes to a player instead, in the same event
/// (rule 120.4a). One recipient has one excess. Work is constant.
fn excess_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    damage: &Damage<'_>,
    (player, dealer): (&ir::PlayerRef, Option<Register>),
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)))
    };
    if !damage.additional.is_empty() {
        return refuse(lowering, "excess damage of several damage parts");
    }
    // A spell is the source of its own damage, and no register names it.
    let source = dealer.or_else(|| scope.source_object());
    if source.is_none() && scope.resolution != super::super::bindings::Resolution::Spell {
        return refuse(lowering, "excess damage of a source without an object");
    }
    let recipients = lowering.field("recipients", |lowering| {
        objects::lower_recipients(lowering, scope, damage.recipients)
    })?;
    if matches!(recipients, objects::Objects::Set(_, maximum) if maximum > 1) {
        return refuse(lowering, "excess damage of several recipients");
    }
    // The two parts are one block of their own, so "up to one" recipient
    // takes no block around them.
    let hit = |lowering: &mut Lowering, scope: &mut Scope, recipient| {
        let recipient = objects::as_target(scope, recipient);
        let amount = lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, damage.amount)
        })?;
        let player = lowering.field("rider", |lowering| {
            super::super::players::lower_player(lowering, scope, player)
        })?;
        let lethal = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        let (kind, inputs) = match source {
            Some(source) => (
                vizier_rules::QueryKind::DamageUntilLethal,
                vec![recipient, source],
            ),
            None => (
                vizier_rules::QueryKind::DamageUntilLethalFromResolving,
                vec![recipient],
            ),
        };
        scope.emitter.push(Operation::Query {
            out: lethal,
            kind,
            inputs,
        });
        let excess = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtractFloorZero {
            out: excess,
            left: amount,
            right: lethal,
        });
        let dealt = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: dealt,
            left: amount,
            right: excess,
        });
        scope.emitter.open_block();
        for inputs in [[recipient, dealt], [player, excess]] {
            propose(
                scope,
                ProposalKind::Damage,
                Capability::DamageProposal,
                &inputs,
            );
        }
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::Simultaneous {
            maximum: 2,
            operations,
        });
        Ok(())
    };
    match recipients {
        objects::Objects::One(recipient) => hit(lowering, scope, recipient),
        objects::Objects::Set(set, _) => objects::each_optional(lowering, scope, set, hit),
    }
}

/// Divide a nonnegative amount over the selected objects, with one
/// simultaneous damage batch. An empty set must not reach division.
fn evenly_divided_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    damage: &Damage<'_>,
) -> Lowered<()> {
    if let ir::Recipients::Targets(slot) = damage.recipients
        && let Some((bound_slot, targets, maximum)) = scope.bindings.mixed_targets
        && slot.0 == bound_slot
        && damage.additional.is_empty()
    {
        let amount = values::nonnegative(lowering, scope, damage.amount)?;
        let count = scope.emitter.register(ValueType::Int);
        let zero = scope.emitter.constant(0);
        let nonempty = scope.emitter.register(ValueType::Bool);
        let share = scope.emitter.register(ValueType::Int);
        let target = scope.emitter.register(ValueType::Target);
        scope.emitter.require(Capability::DamageProposal);
        scope.emitter.push(Operation::Query {
            out: count,
            kind: vizier_rules::QueryKind::TargetSetSize,
            inputs: vec![targets],
        });
        scope.emitter.push(Operation::CompareInt {
            out: nonempty,
            left: count,
            right: zero,
            comparison: vizier_rules::IntegerComparison::GreaterThan,
        });
        scope.emitter.push(Operation::If {
            condition: nonempty,
            then_operations: vec![
                Operation::CheckedDivide {
                    out: share,
                    dividend: amount,
                    divisor: count,
                    rounding: vizier_rules::IntegerDivisionRounding::Floor,
                },
                Operation::Simultaneous {
                    maximum,
                    operations: vec![Operation::ForEach {
                        collection: targets,
                        item: target,
                        maximum,
                        authority: vizier_rules::IterationAuthority::FiniteCollection,
                        operations: vec![Operation::ProposeEvent {
                            kind: ProposalKind::Damage,
                            inputs: vec![target, share],
                        }],
                    }],
                },
            ],
            else_operations: Vec::new(),
        });
        return Ok(());
    }
    let ir::Recipients::Objects(objects) = damage.recipients else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("even damage object set"),
        ));
    };
    if !damage.additional.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("even damage parts"),
        ));
    }
    let objects::Objects::Set(set, maximum) = objects::lower_objects(lowering, scope, objects)?
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("even damage object set"),
        ));
    };
    let amount = values::nonnegative(lowering, scope, damage.amount)?;
    let count = scope.emitter.register(ValueType::Int);
    let zero = scope.emitter.constant(0);
    let nonempty = scope.emitter.register(ValueType::Bool);
    let share = scope.emitter.register(ValueType::Int);
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.require(Capability::DamageProposal);
    scope.emitter.push(Operation::Query {
        out: count,
        kind: vizier_rules::QueryKind::ObjectSetSize,
        inputs: vec![set],
    });
    scope.emitter.push(Operation::CompareInt {
        out: nonempty,
        left: count,
        right: zero,
        comparison: vizier_rules::IntegerComparison::GreaterThan,
    });
    scope.emitter.push(Operation::If {
        condition: nonempty,
        then_operations: vec![
            Operation::CheckedDivide {
                out: share,
                dividend: amount,
                divisor: count,
                rounding: vizier_rules::IntegerDivisionRounding::Floor,
            },
            Operation::Simultaneous {
                maximum,
                operations: vec![Operation::ForEach {
                    collection: set,
                    item: object,
                    maximum,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: vec![Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![object, share],
                    }],
                }],
            },
        ],
        else_operations: Vec::new(),
    });
    Ok(())
}

/// One instruction deals different amounts to individual recipients
/// at once (rule 120.4). Read all recipients and amounts before the batch.
/// A union of one targeted object and the ability's controller. An object
/// and a player are never the same recipient, so each takes its own damage.
fn target_and_controller(parts: &[ir::Recipients]) -> Option<[&ir::Recipients; 2]> {
    let [first, second] = parts else {
        return None;
    };
    let targeted = |part: &ir::Recipients| {
        matches!(
            part,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { .. }))
        )
    };
    let controller = |part: &ir::Recipients| {
        matches!(
            part,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
    };
    (targeted(first) && controller(second) || controller(first) && targeted(second))
        .then_some([first, second])
}

/// Each part is one recipient and its amount, all dealt at once.
/// Each union of recipients as its members, which all take the part's amount.
/// A player that the ability names and the targets of slots are each a
/// recipient of its own, also when a target is that player (rule 601.2c).
/// Elsewhere the damage is dealt once to each recipient, so a union lowers
/// only when no recipient can be in two members: at most one member is a set
/// of objects, and each other member names players. A target that can be a
/// permanent and a set of objects also lower: the set leaves the target out.
fn flattened<'parts>(
    lowering: &mut Lowering,
    scope: &Scope,
    parts: Vec<(&'parts ir::Recipients, &'parts ir::Expr)>,
) -> Lowered<Vec<Part<'parts>>> {
    let mut flat = Vec::new();
    for (recipients, amount) in parts {
        let ir::Recipients::Union(members) = recipients else {
            flat.push((recipients, amount, None));
            continue;
        };
        if let [
            target @ ir::Recipients::Targets(slot),
            objects @ ir::Recipients::Objects(_),
        ] = members.as_slice()
            && scope
                .bindings
                .sole_target(slot.0)
                .is_some_and(|bound| bound.register.value_type == ValueType::Target)
        {
            flat.push((target, amount, None));
            flat.push((objects, amount, Some(slot.0)));
            continue;
        }
        // The two-member form of a target and its player is proven already.
        let players = members
            .iter()
            .filter(|member| names_players(scope, member))
            .count();
        let objects = members
            .iter()
            .filter(|member| matches!(member, ir::Recipients::Objects(_)))
            .count();
        if !of_slots(members) && (players + objects != members.len() || players > 1 || objects > 1)
        {
            let gap = NodeCapability::Engine("one effect on a union of recipients");
            return Err(lowering.refuse("Recipients", recipients, gap));
        }
        for member in members {
            flat.push((member, amount, None));
        }
    }
    Ok(flat)
}

/// "To you and any target", "to each of up to one target creature, up to one
/// target player, and/or up to one target planeswalker": every member is the
/// targets of a slot or one named player, and one at least is a slot.
fn of_slots(members: &[ir::Recipients]) -> bool {
    let slot = |member: &ir::Recipients| {
        matches!(
            member,
            ir::Recipients::Targets(_)
                | ir::Recipients::Objects(ir::ObjectSet::Targets(_))
                | ir::Recipients::Players(ir::PlayerSet::Targets(_))
        )
    };
    members.iter().any(slot)
        && members.iter().all(|member| {
            slot(member) || matches!(member, ir::Recipients::Players(ir::PlayerSet::One(_)))
        })
}

/// Whether the recipient can only be a player.
fn names_players(scope: &Scope, recipients: &ir::Recipients) -> bool {
    if let ir::Recipients::Target { slot, index } = recipients {
        return scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|target| target.register.value_type == ValueType::Player);
    }
    if let ir::Recipients::Targets(slot) = recipients {
        return scope
            .bindings
            .sole_target(slot.0)
            .is_some_and(|target| target.register.value_type == ValueType::Player);
    }
    matches!(recipients, ir::Recipients::Players(_))
}

fn damage_parts(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    damage: &Damage<'_>,
    parts: Vec<(&ir::Recipients, &ir::Expr)>,
) -> Lowered<()> {
    if scope.opponent_target_chooser
        && let ir::Recipients::Targets(first) = damage.recipients
        && let [second] = damage.additional
        && let ir::Recipients::Targets(second_slot) = &second.recipients
        && let (ir::Expr::Constant(amount @ 1..), ir::Expr::Constant(other)) =
            (damage.amount, &second.amount)
        && amount == other
        && let (Some(first), Some(second)) = (
            scope.bindings.sole_target(first.0),
            scope.bindings.sole_target(second_slot.0),
        )
        && scope
            .emitter
            .opponent_target_damage(first.register, second.register, *amount)
    {
        scope.opponent_target_damage = true;
        return Ok(());
    }
    let parts = flattened(lowering, scope, parts)?;
    let maximum = u16::try_from(parts.len())
        .ok()
        .filter(|n| *n <= MAXIMUM_BOUNDED_ITEMS)
        .ok_or_else(|| {
            lowering.refuse("Operation", operation, NodeCapability::Slot("damage parts"))
        })?;
    let mut amounts = Vec::new();
    for (recipients, amount, left_out) in parts {
        let mut recipient = lowering.field("recipients", |lowering| {
            part_recipient(lowering, scope, recipients)
        })?;
        if let Some(slot) = left_out
            && let PartRecipient::Objects(set, size) = recipient
        {
            let (_, targets) = targets::legal_targets(scope, u32::from(slot) + 1, 1);
            let targeted = scope.emitter.register(ValueType::ObjectSet);
            scope.emitter.push(Operation::Select {
                out: targeted,
                selector: SelectorKind::ObjectsFromTargets,
                inputs: vec![targets],
                maximum: 1,
            });
            let others = choose_domain::without(scope, set, targeted);
            recipient = PartRecipient::Objects(others, size);
        }
        amounts.push((recipient, amount));
    }
    let mut quantities = Vec::new();
    for (recipient, amount) in amounts {
        let quantity = lowering.field("amount", |lowering| {
            values::nonnegative(lowering, scope, amount)
        })?;
        quantities.push((recipient, quantity));
    }
    let order = quantities
        .iter()
        .any(|(recipient, _)| matches!(recipient, PartRecipient::Players(_)))
        .then(|| players::turn_order(scope));
    let mut operations = Vec::new();
    // A set adds its own bound to the one of each other part.
    let mut bound = if order.is_some() {
        MAXIMUM_BOUNDED_ITEMS
    } else {
        0
    };
    for (recipient, quantity) in quantities {
        let proposal = |recipient| Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![recipient, quantity],
        };
        match recipient {
            PartRecipient::One(recipient) => operations.push(proposal(recipient)),
            PartRecipient::Players(visited) => {
                scope.emitter.open_block();
                players::each_player_with_order(
                    scope,
                    visited,
                    players::Timing::TurnOrder,
                    order,
                    |scope, player| {
                        let recipient = objects::as_target(scope, player);
                        scope.emitter.push(proposal(recipient));
                    },
                );
                operations.extend(scope.emitter.close_block());
            }
            PartRecipient::Objects(set, size) => {
                let item = scope.emitter.register(ValueType::Object);
                scope.emitter.open_block();
                let recipient = objects::as_target(scope, item);
                scope.emitter.push(proposal(recipient));
                let body = scope.emitter.close_block();
                operations.push(Operation::ForEach {
                    collection: set,
                    item,
                    maximum: size,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: body,
                });
                bound = bound.saturating_add(size);
            }
            PartRecipient::Targets(set, size) => {
                let item = scope.emitter.register(ValueType::Target);
                operations.push(Operation::ForEach {
                    collection: set,
                    item,
                    maximum: size,
                    authority: vizier_rules::IterationAuthority::FiniteCollection,
                    operations: vec![proposal(item)],
                });
                bound = bound.saturating_add(size);
            }
        }
    }
    scope.emitter.require(Capability::DamageProposal);
    scope.emitter.push(Operation::Simultaneous {
        maximum: maximum.saturating_add(bound),
        operations,
    });
    Ok(())
}

/// One recipient and its amount, and the target slot that its set leaves out.
/// The announced groups count from one.
type Part<'parts> = (&'parts ir::Recipients, &'parts ir::Expr, Option<u16>);

/// The recipients of one part of a damage instruction.
enum PartRecipient {
    One(Register),
    Players(players::Visited),
    Objects(Register, u16),
    /// A group of "any targets", with its bound.
    Targets(Register, u16),
}

fn part_recipient(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::Recipients,
) -> Lowered<PartRecipient> {
    // "Up to one target player": the announced player, or nothing.
    if let ir::Recipients::Players(ir::PlayerSet::Targets(slot)) = recipients
        && let Some((bound_slot, targets, maximum)) = scope.bindings.player_targets
        && slot.0 == bound_slot
    {
        return Ok(PartRecipient::Targets(targets, maximum));
    }
    if let ir::Recipients::Players(set) = recipients {
        if matches!(set, ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..)) {
            return players::lower_single_player(lowering, scope, set).map(PartRecipient::One);
        }
        let visited = lowering.field("Players", |lowering| {
            players::visited_players(lowering, scope, set)
        })?;
        return Ok(PartRecipient::Players(visited));
    }
    // Each legal member of a group of "any targets" takes the part.
    if let ir::Recipients::Targets(slot) = recipients
        && let Some((bound_slot, targets, maximum)) = scope.bindings.mixed_targets
        && slot.0 == bound_slot
    {
        return Ok(PartRecipient::Targets(targets, maximum));
    }
    // "Up to one target creature": each legal permanent of the announced
    // group takes the part (rule 608.2b).
    if let ir::Recipients::Targets(slot) | ir::Recipients::Objects(ir::ObjectSet::Targets(slot)) =
        recipients
        && let Some(group) = scope.bindings.group(slot.0)
        && group.permanent
    {
        return Ok(PartRecipient::Objects(group.objects, group.maximum));
    }
    if let ir::Recipients::Objects(set) = recipients
        && !matches!(set, ir::ObjectSet::One(_))
        && !matches!(set, ir::ObjectSet::Targets(slot) if scope.bindings.group(slot.0).is_none())
    {
        let lowered = lowering.field("Objects", |lowering| {
            objects::lower_objects(lowering, scope, set)
        })?;
        let objects::Objects::Set(members, size) = lowered else {
            return Err(lowering.refuse("ObjectSet", set, NodeCapability::Slot("recipient set")));
        };
        return Ok(PartRecipient::Objects(members, size));
    }
    objects::lower_single_recipient(lowering, scope, recipients).map(PartRecipient::One)
}

/// Whether `object` names the ability's source, which deals damage without
/// a capture (rule 113.7a).
fn names_source(scope: &Scope, object: &ir::ObjectRef) -> bool {
    use crate::TriggerSubject as Subject;
    // A block pair names the ability's own creature by the role it observes.
    let own_role = matches!(object, ir::ObjectRef::BlockPair(role)
        if matches!(scope.pair, Some(subject @ (Subject::CombatAttacker | Subject::CombatBlocker))
            if !super::super::event_pair::opposite(subject, role)));
    own_role
        || objects::is_source(scope, object)
        || scope.event_is_source
            && matches!(
                object,
                ir::ObjectRef::EventSubject | ir::ObjectRef::Discarded
            )
}

/// The object, other than the source, that deals the damage (rules 120.2b
/// and 609.7). A reference keeps last known information (rule 608.2h). One
/// binding and at most one read, whatever the object is.
fn dealing_object(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    // Keep the event's object as a reference: a target value of it would
    // lose last known information (rule 603.10a).
    if let Some(subject) = super::super::object_refs::event_object(scope, object) {
        return Ok(subject);
    }
    // The granting permanent can be a cost of this ability, so it too stays a
    // reference.
    if matches!(object, ir::ObjectRef::GrantingObject)
        && let Some(origin) = super::super::object_refs::granting_object(scope)
    {
        return Ok(origin);
    }
    if let ir::ObjectRef::Target { slot, index } = object
        && !scope
            .bindings
            .target(slot.0, *index)
            .is_some_and(|binding| binding.permanent)
    {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine(
                "damage dealt by a target that the program does not hold as a permanent",
            ),
        ));
    }
    let register = objects::lower_object(lowering, scope, object)?;
    // The other creature of a block pair is an object parameter. Its target
    // value is absent once it has left.
    if let ir::ObjectRef::BlockPair(role) = object
        && scope.scheduled_pair.is_none()
        && scope.pair_object.is_some()
        && let Some(creature) = super::super::object_refs::pair_object(scope, role)
    {
        return Ok(creature);
    }
    if register.value_type == ValueType::Object {
        Ok(register)
    } else if register.value_type == ValueType::Target {
        // An illegal target leaves the capture invalid, which suppresses
        // the proposal (rule 608.2b).
        let out = scope.emitter.register(ValueType::Object);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.read_property(
            register,
            Operation::Query {
                out,
                kind: vizier_rules::QueryKind::TargetObject,
                inputs: vec![register],
            },
        );
        Ok(out)
    } else {
        Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("damage dealt by a value that is not an object"),
        ))
    }
}

/// Record the dealer. Its identity is independent of both the resolving
/// spell and the amount. An invalid value suppresses the proposal.
fn capture_damage_source(scope: &mut Scope, dealer: Register) {
    use vizier_rules::{CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE};
    scope.emitter.capture(CaptureSpec {
        tag: DAMAGE_SOURCE_CAPTURE,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    });
    scope.emitter.push(Operation::Capture {
        capture_tag: DAMAGE_SOURCE_CAPTURE,
        value: dealer,
    });
}

fn attached_counter_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    threshold: u32,
) -> Lowered<()> {
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    if !scope.final_step
        && attached_current(source)
        && matches!(recipients, ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))) if attached_current(object))
        && matches!(amount, ir::Expr::ObjectProperty { object, property: ir::Property::Power, information: ir::Information::CurrentOrLastKnown } if attached_current(object))
        && *preventable
        && rider.is_none()
        && additional.is_empty()
    {
        scope.attached_counter = Some(super::super::bindings::AttachedCounter::HostDamaged(
            threshold,
        ));
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("attached counter damage"),
    ))
}

fn division_and_restriction(damage: &Damage<'_>) -> (bool, Option<NodeCapability>) {
    let evenly = matches!(
        damage.rider,
        Some(ir::DamageRider::DividedEvenly(ir::Rounding::Down))
    );
    let excess = matches!(damage.rider, Some(ir::DamageRider::ExcessTo(_)));
    let restriction = if (damage.rider.is_some() && !evenly && !excess)
        || damage.additional.iter().any(|part| part.rider.is_some())
    {
        Some(NodeCapability::Engine(
            "a damage rider other than excess to a player",
        ))
    } else if !damage.preventable {
        Some(NodeCapability::Engine(
            "damage from one source that no effect can prevent",
        ))
    } else {
        None
    };
    (evenly, restriction)
}

fn payment_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    if scope
        .destruction_payment
        .as_ref()
        .is_some_and(|stage| stage.player.is_some())
    {
        let stage = scope
            .destruction_payment
            .take()
            .expect("checked payment stage");
        let Some((payment_result, payment)) = stage.payment else {
            return Some(Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("destroyed object payment"),
            )));
        };
        let Some(player) = stage.player else {
            unreachable!("checked player")
        };
        let ir::Expr::Multiply(factor, count) = amount else {
            return Some(Err(lowering.refuse(
                "Expr",
                amount,
                NodeCapability::Binding("unpaid object count"),
            )));
        };
        let ir::Expr::Constant(damage) = factor.as_ref() else {
            return Some(Err(lowering.refuse(
                "Expr",
                amount,
                NodeCapability::Slot("damage per unpaid object"),
            )));
        };
        let Some(damage) = u16::try_from(*damage).ok().filter(|value| *value > 0) else {
            return Some(Err(lowering.refuse(
                "Expr",
                amount,
                NodeCapability::Slot("damage per unpaid object"),
            )));
        };
        let valid_count = matches!(count.as_ref(), ir::Expr::CountObjects(objects)
            if matches!(objects.as_ref(), ir::ObjectSet::Matching { objects, filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Bound(controller))) }
                if controller.0 == player && matches!(objects.as_ref(), ir::ObjectSet::Unpaid(result) if result.0 == payment_result)));
        if !valid_count
            || !matches!(source, ir::ObjectRef::Source)
            || !matches!(recipients, ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(recipient))) if recipient.0 == player)
            || !*preventable
            || rider.is_some()
            || !additional.is_empty()
        {
            return Some(Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("unpaid object damage"),
            )));
        }
        let selector = crate::PermanentSelector::BasicLandTypes(vec![stage.land]);
        let program = crate::compiler_destruction_payment::destroy_all_then_damage_controllers_unless_paid_program(&selector, stage.regeneration, damage, payment);
        scope.emitter = super::super::emit::Emitter::default();
        if !scope.emitter.install_unbound_sole_program(program) {
            return Some(Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("destroyed object payment program"),
            )));
        }
        return Some(Ok(()));
    }
    if let ir::Expr::Aggregate {
        objects,
        property: ir::Property::Power,
        aggregation: ir::Aggregation::Sum,
    } = amount
        && super::super::payment_input::sacrifice_union(scope, objects, &ir::ObjectPhase::Before)
    {
        let valid = matches!(source, ir::ObjectRef::Source)
            && matches!(recipients, ir::Recipients::Targets(slot) if slot.0 == 0)
            && *preventable
            && rider.is_none()
            && additional.is_empty()
            && scope.extent == super::super::bindings::Extent::Step
            && scope.emitter.body_is_empty();
        let Some(target) = scope
            .bindings
            .single_target()
            .filter(|t| valid && scope.emitter.validated_target_prefix(t.register))
        else {
            return Some(Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("sacrifice power damage target"),
            )));
        };
        scope.sacrifice_power_damage = Some(target.register);
        return Some(Ok(()));
    }
    if let Some(subtype) = scope.sacrifice_subtype.take() {
        return Some(sacrifice_damage(lowering, scope, operation, subtype));
    }
    None
}

fn tapped_land_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    let (result, kind) = scope.tapped_basic_lands.expect("tap receipt");
    if !scope.final_step
        || !scope.whole_step
        || !scope.emitter.program_is_empty()
        || !matches!(source, ir::ObjectRef::Source)
        || !matches!(
            recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        )
        || !values::transition_before_count(amount, result)
        || !*preventable
        || rider.is_some()
        || !additional.is_empty()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("tapped land damage consumer"),
        ));
    }
    players::lower_single_player(
        lowering,
        scope,
        &ir::PlayerSet::One(ir::PlayerRef::EventSubject),
    )?;
    let program =
        crate::compiler_triggers::lowering::tap_untapped_basic_lands_and_deal_damage_program(kind);
    if !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("tapped land damage program"),
        ));
    }
    scope.tapped_basic_lands = None;
    Ok(())
}

fn destroyed_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DealDamage {
        source,
        recipients,
        amount,
        rider,
        additional,
        preventable,
    } = operation
    else {
        unreachable!("the damage owner requires a damage operation")
    };
    if scope.final_step
        && matches!(source, ir::ObjectRef::Source)
        && matches!(recipients, ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(host))) if matches!(host.as_ref(), ir::ObjectRef::AttachedToCurrentOrLastKnown(aura) if matches!(aura.as_ref(), ir::ObjectRef::Source)))
        && let ir::Expr::Constant(amount @ 1..) = amount
        && rider.is_none()
        && additional.is_empty()
        && *preventable
        && scope.emitter.install_unbound_sole_program(
            vizier_content_magic::attached_destroy_damage_program::build(*amount, false),
        )
    {
        scope.attached_destroy_pending = false;
        scope.attached_destroy_damage_complete = true;
        scope.uses_attached_object = true;
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("destroyed host controller damage"),
    ))
}
fn other_bound_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Option<Lowered<()>> {
    if let Some(result) = payment_damage(lowering, scope, operation) {
        return Some(result);
    }
    if let Some(super::super::bindings::AttachedCounter::HostChecked(threshold)) =
        scope.attached_counter
    {
        return Some(attached_counter_damage(
            lowering, scope, operation, threshold,
        ));
    }
    None
}

#[cfg(test)]
mod tapped_land_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ActionKind, QueryKind, SelectorKind};

    #[test]
    fn monsoon_taps_selected_lands_and_damages_the_turn_player() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"a86e7de8-8448-406c-b162-22c62bdc3813", "name":"Monsoon",
            "layout":"normal", "mana_cost":"{2}{R}{G}", "type_line":"Enchantment",
            "oracle_text":"At the beginning of each player's end step, tap all untapped Islands that player controls and this enchantment deals X damage to the player, where X is the number of Islands tapped this way."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[0];
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(trigger.event, crate::TriggerEventKind::StepOrPhase);
        let program = &ability.program;
        assert!(matches!(program.operations.as_slice(), [
            Operation::ResolveRegion { out: battlefield, .. },
            Operation::ConstInt { out: land, value },
            Operation::Select { out: lands, selector: SelectorKind::ObjectsInRegionByBasicLandType, inputs: land_inputs, .. },
            Operation::Select { out: controlled, selector: SelectorKind::ObjectsInSetControlledByPlayer, inputs: controller_inputs, .. },
            Operation::Select { out: untapped, selector: SelectorKind::ObjectsInSetUntapped, inputs: untapped_inputs, .. },
            Operation::Query { out: amount, kind: QueryKind::ObjectSetSize, inputs: count_inputs },
            Operation::ConstBool { out: tapped, value: true },
            Operation::ForEach { collection, item, operations, .. },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: damage_inputs },
            Operation::Return,
        ] if *value == i64::from(crate::BasicLandType::Island.runtime_bit())
            && land_inputs.as_slice() == [*battlefield, *land]
            && controller_inputs.as_slice() == [*lands, program.parameters[0]]
            && untapped_inputs.as_slice() == [*controlled]
            && count_inputs.as_slice() == [*untapped]
            && collection == untapped
            && damage_inputs.as_slice() == [program.parameters[0], *amount]
            && matches!(operations.as_slice(), [
                Operation::AsTarget { input, out: target },
                Operation::ApplyAction { kind: ActionKind::SetObjectTapped, inputs, .. }
            ] if input == item && inputs.as_slice() == [*target, *tapped])));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Select {
                selector: SelectorKind::ObjectsInSetUntapped,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::Query {
                kind: QueryKind::ObjectSetSize,
                ..
            }
        )));
        assert!(program.operations.iter().any(|op| matches!(op, Operation::ForEach { operations, .. } if operations.iter().any(|op| matches!(op, Operation::ApplyAction { kind: ActionKind::SetObjectTapped, .. })))));
        assert!(program.operations.iter().any(|op| matches!(
            op,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                ..
            }
        )));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn tapped_land_operands_refuse_wrong_result_and_extra_filter() {
        let mut objects: ir::ObjectSet = serde_json::from_value(serde_json::json!({
            "kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent","filter":{"kind":"AllOf","args":[
                {"kind":"Subtype","args":"Island"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}},
                {"kind":"Not","args":{"kind":"Tapped"}}
            ]}}
        })).unwrap();
        assert_eq!(
            crate::oracle_node::filter::untapped_event_player_basic_lands(&objects),
            Some(crate::BasicLandType::Island)
        );
        if let ir::ObjectSet::Zone {
            filter: ir::ObjectFilter::AllOf(filters),
            ..
        } = &mut objects
        {
            filters.push(ir::ObjectFilter::Token);
        } else {
            panic!("expected battlefield set");
        }
        assert!(crate::oracle_node::filter::untapped_event_player_basic_lands(&objects).is_none());
        let count: ir::Expr = serde_json::from_value(serde_json::json!({"kind":"CountObjects","args":{"kind":"Transition","args":{"result":7,"phase":"Before"}}})).unwrap();
        assert!(values::transition_before_count(&count, 7));
        assert!(!values::transition_before_count(&count, 8));
        let operation: ir::Operation = serde_json::from_value(serde_json::json!({"kind":"DealDamage","args":{
            "source":{"kind":"Source"},"recipients":{"kind":"Players","args":{"kind":"One","args":{"kind":"EventSubject"}}},
            "amount":{"kind":"CountObjects","args":{"kind":"Transition","args":{"result":8,"phase":"Before"}}},
            "preventable":true,"rider":null,"additional":[]
        }})).unwrap();
        let mut scope = Scope {
            tapped_basic_lands: Some((7, crate::BasicLandType::Island)),
            final_step: true,
            whole_step: true,
            ..Scope::default()
        };
        assert!(deal_damage(&mut Lowering::default(), &mut scope, &operation).is_err());
    }
}
