//! Bind the actor and the objects of a sacrifice instruction.
use super::{
    ActionKind, Extent, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, Scope, apply, ir,
    objects, players, vocabulary,
};
use crate::oracle_node::each_player_choice::{self, CountBound};
use crate::oracle_node::{filter, object_refs};
use vizier_rules::{Capability, ChoosingPlayers, ObjectPredicate, Operation, QueryKind, ValueType};

pub(super) fn sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Sacrifice {
        players,
        objects,
        choose,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("sacrifice operands"),
        ));
    };
    let choose = choose.as_ref();
    // Each player already chose. All the chosen permanents, or all the
    // others, are sacrificed together (rules 608.2e and 701.21a).
    if matches!(players, ir::PlayerSet::All)
        && choose.is_none()
        && scope.loop_player.is_none()
        && let Some(set) = jointly_chosen(scope, objects)
    {
        apply(
            scope,
            ActionKind::BatchSacrifice,
            vec![set],
            MAXIMUM_BOUNDED_ITEMS,
        );
        return Ok(());
    }
    // Bind the sacrifice receipt independently of the later shortfall test.
    // The deployed selection continuation consumes this fact only as a whole
    // damage-triggered body.
    if scope.resolution == super::super::bindings::Resolution::Triggered
        && scope.extent == Extent::Step
        && scope.whole_step
        && !scope.final_step
        && scope.emitter.program_is_empty()
        && scope.damage_sacrifice.is_none()
        && matches!(
            scope.damage_amount,
            super::super::bindings::EventAmount::Available
        )
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(objects, ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::Not(filter),
        } if matches!(filter.as_ref(), ir::ObjectFilter::Token))
        && matches!(choose, Some(ir::Count::AsManyAsCan(ir::Expr::EventAmount)))
        && let Some(result) = scope.result
        && result != u32::MAX
    {
        scope.damage_sacrifice = Some(result);
        return Ok(());
    }
    if scope.subject_role == crate::oracle_node::event_subject::Role::StateGroup
        && matches!(objects, ir::ObjectSet::EventGroup)
        && choose.is_none()
        && matches!(players, ir::PlayerSet::All)
        && scope.extent == Extent::Whole
    {
        scope.emitter.parameter(vizier_rules::ValueType::ObjectSet);
        if scope
            .emitter
            .emit_sole_program(vizier_content_magic::captured_set_sacrifice::program())
        {
            return Ok(());
        }
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Binding("captured sacrifice members"),
        ));
    }
    if scope.spell_permanent.is_some() && spell_cleanup(players, objects, choose) {
        return sacrifice_spell_permanent(lowering, scope, operation);
    }
    if let Some(captured) = scope.departure_payload
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && choose.is_none()
        && let ir::ObjectSet::One(object) = objects
    {
        let actual = lowering.field("objects", |lowering| {
            objects::lower_object(lowering, scope, object)
        })?;
        if actual != captured || scope.departure_controller_sacrifice {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("departure sacrifice incarnation"),
            ));
        }
        scope.departure_controller_sacrifice = true;
        return Ok(());
    }
    let Some(count) = choose else {
        // A captured object can have left, or changed controller, before the
        // delayed trigger resolves (rules 603.7c and 701.21a).
        if !scope.delayed_captured
            && let ir::ObjectSet::One(object) = objects
            && matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            )
            && objects::is_source(scope, object)
        {
            return sacrifice_source(lowering, scope, operation);
        }
        return sacrifice_named(lowering, scope, operation, players, objects);
    };
    sacrifice_chosen(lowering, scope, operation, players, objects, count)
}

/// A resolution-created sacrifice can name the permanent that the spell became
/// through two different references.
fn spell_cleanup(
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    choose: Option<&ir::Count>,
) -> bool {
    choose.is_none()
        && matches!(
            (players, objects),
            (
                ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controlled)),
                ir::ObjectSet::One(object),
            ) if !object_refs::same(controlled, object)
        )
}

/// A sacrifice with no decision: every named permanent that its player
/// controls (rule 701.21a). It needs no whole-program validation, so a branch
/// of any program can hold it.
pub(in crate::oracle_node) fn without_choice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Sacrifice {
        players,
        objects,
        choose: None,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("decision within a branch"),
        ));
    };
    sacrifice_named(lowering, scope, operation, players, objects)
}

/// The named objects, by the named players. The objects come from the shared
/// reader, so the position of the instruction does not matter.
fn sacrifice_named(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    if let Some(gap) = delayed_gap(scope, objects) {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    let ir::ObjectSet::One(object) = objects else {
        return sacrifice_every(lowering, scope, players, objects);
    };
    // The entry frame reads an attachment snapshot, not the current host.
    if matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(_))
        && (scope.source_entry || scope.attachment_source_entry)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("entry attachment snapshot"),
        ));
    }
    // "Its controller sacrifices it": the current controller always controls
    // the permanent, so only an object that left does nothing (400.7).
    if let ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controlled)) = players
        && object_refs::same(controlled, object)
    {
        return sacrifice_by_controller(lowering, scope, object);
    }
    sacrifice_if_controlled(lowering, scope, operation, players, object)
}

/// A delayed body can read only what its creator captured: one target, the
/// event's object or the source. A trigger made after a move cannot capture
/// the object that the move made, and it holds no set of objects.
fn delayed_gap(scope: &Scope, objects: &ir::ObjectSet) -> Option<&'static str> {
    if !scope.delayed_boundary_payload {
        return None;
    }
    if let ir::ObjectSet::One(object @ ir::ObjectRef::Result { result, .. }) = objects
        && !scope.transitions_after.contains_key(&result.0)
        && object_refs::scheduled(scope, object).is_none()
    {
        return Some("delayed trigger of an object after a move");
    }
    let unbound = if let ir::ObjectSet::Transition { result, .. } = objects {
        !scope.transitions_after.contains_key(&result.0)
    } else if let ir::ObjectSet::Targets(slot) = objects {
        scope.bindings.group(slot.0).is_none() && scope.bindings.sole_target(slot.0).is_none()
    } else {
        false
    };
    unbound.then_some("delayed trigger of a set of objects")
}

fn sacrifice_by_controller(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let target = lowering.field("objects", |lowering| {
        objects::lower_object(lowering, scope, object)
    })?;
    apply(scope, ActionKind::SacrificeObject, vec![target], 1);
    Ok(())
}

fn sacrifice_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let Some(crate::oracle_node::bindings::SourceCounterRemoval::Checked(counter)) =
        scope.source_counter_removal
    {
        if scope.final_step && scope.extent == Extent::Whole && scope.emitter.program_is_empty() {
            scope.source_counter_removal = None;
            if scope.emitter.install_unbound_sole_program(
                crate::compiler_source_counters::counter_removal_then_sacrifice_program(counter),
            ) {
                return Ok(());
            }
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("removed source counter sacrifice"),
        ));
    }
    if let Some(crate::oracle_node::bindings::AttachedCounter::Checked(threshold)) =
        scope.attached_counter
    {
        scope.attached_counter = None;
        if scope.subject_role != crate::oracle_node::event_subject::Role::AttachedAttacker
            || !scope.final_step
            || scope.extent != Extent::Whole
            || !scope.emitter.program_is_empty()
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("attached counter sacrifice"),
            ));
        }
        scope.emitter.parameter(vizier_rules::ValueType::Object);
        scope.emitter.parameter(vizier_rules::ValueType::Object);
        if !scope.emitter.emit_sole_program(
            vizier_content_magic::attached_counter_threshold::program(threshold),
        ) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("attached counter program"),
            ));
        }
        return Ok(());
    }
    // An ability of one instruction can validate the source as a whole. Any
    // other position selects the source among the controlled permanents.
    if let Some(source) = scope.controlled_source() {
        apply(scope, ActionKind::SacrificeObject, vec![source], 1);
        return Ok(());
    }
    sacrifice_if_controlled(
        lowering,
        scope,
        operation,
        &ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        &ir::ObjectRef::Source,
    )
}

/// Sacrifice `object` if one of the named players controls it (rule 701.21a).
fn sacrifice_if_controlled(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    let same = ir::ObjectFilter::SameObject(object.clone());
    let filter = if matches!(players, ir::PlayerSet::All) {
        same
    } else {
        ir::ObjectFilter::AllOf(vec![ir::ObjectFilter::ControlledBy(players.clone()), same])
    };
    let controlled = ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    };
    let objects::Objects::Set(set, maximum) = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, &controlled)
    })?
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice of a set that is not a set"),
        ));
    };
    apply(scope, ActionKind::BatchSacrifice, vec![set], maximum);
    Ok(())
}

/// A resolution-created sacrifice follows the permanent the spell became.
/// Its current controller sacrifices it even if another player cast it.
fn sacrifice_spell_permanent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::ControllerOf(controlled)),
        objects: objects @ ir::ObjectSet::One(_),
        choose: None,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("cleanup sacrifice"),
        ));
    };
    let controlled_object = lowering.field("players", |lowering| {
        objects::lower_object(lowering, scope, controlled)
    })?;
    let permanent = lowering.field("objects", |lowering| {
        objects::lower_single_object(lowering, scope, objects)
    })?;
    // The action asks this permanent's current controller (701.21a).
    if Some(permanent) != scope.spell_permanent || controlled_object != permanent {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("sacrificing controller"),
        ));
    }
    apply(scope, ActionKind::SacrificeObject, vec![permanent], 1);
    Ok(())
}

/// Whether a filter keeps only permanents that the named players control.
fn limited_to_controller(filter: &ir::ObjectFilter, players: &ir::PlayerSet) -> bool {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    let named = |filter: &ObjectFilter| {
        matches!(
            (filter, players),
            (
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                PlayerSet::One(PlayerRef::AbilityController),
            ) | (
                ObjectFilter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
                PlayerSet::OpponentsOf(PlayerRef::AbilityController),
            )
        )
    };
    if let ObjectFilter::AllOf(filters) = filter {
        filters.iter().any(named)
    } else {
        named(filter)
    }
}

/// Rule 701.21a. Each named player sacrifices every named permanent that they
/// control, so nothing is chosen. All the moves are one event (603.10a). The
/// set is read once, and a narrower actor adds one pass for each of its
/// players.
fn sacrifice_every(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    // Every controller is already among all players, and a filter can name
    // the actor itself.
    let unlimited = matches!(players, ir::PlayerSet::All)
        || matches!(objects, ir::ObjectSet::Zone { filter, .. }
            if limited_to_controller(filter, players));
    let (set, maximum) = sacrificed_set(lowering, scope, objects)?;
    let set = if unlimited {
        set
    } else {
        controlled_by(lowering, scope, players, set, maximum)?
    };
    apply(scope, ActionKind::BatchSacrifice, vec![set], maximum);
    Ok(())
}

/// The named objects as one set. Only a permanent can be sacrificed, so a
/// zone that the printed set names must be the battlefield.
pub(in crate::oracle_node) fn sacrificed_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
) -> Lowered<(super::Register, u16)> {
    if let ir::ObjectSet::Zone { scope: zone, .. } = objects
        && !matches!(zone, ir::ZoneScope::Shared(ir::EventZone::Battlefield))
    {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("sacrifice outside the battlefield"),
        ));
    }
    match lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, objects)
    })? {
        objects::Objects::Set(set, maximum) => Ok((set, maximum)),
        objects::Objects::One(object) => {
            if object.value_type != vizier_rules::ValueType::Object {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Engine("set of one target value"),
                ));
            }
            let set = scope.emitter.register(vizier_rules::ValueType::ObjectSet);
            scope.emitter.push(vizier_rules::Operation::AsObjectSet {
                out: set,
                input: object,
            });
            Ok((set, 1))
        }
    }
}

/// The members of `set` that one of the named players controls.
fn controlled_by(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    set: super::Register,
    maximum: u16,
) -> Lowered<super::Register> {
    if let ir::PlayerSet::One(player) = players {
        let player = lowering.field("players", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        return under_control(lowering, scope, player, (set, maximum));
    }
    if !matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        // One pass over the named permanents for each member.
        return each_player_choice::gather_by_player(
            lowering,
            scope,
            players,
            |lowering, scope, member| under_control(lowering, scope, member, (set, maximum)),
        );
    }
    let controlled = filter::Filter {
        predicate: Some(ObjectPredicate::ControlledByOpponentOf(0)),
        inputs: vec![filter::Input::Register(scope.controller())],
        zone: None,
    };
    objects::select_matching(lowering, scope, set, maximum, controlled)
}

/// A sacrifice of permanents that the player chooses. A printed number over
/// the battlefield keeps its own continuations. Every other count is a pair of
/// bounds on the one joint choice.
fn sacrifice_chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    count: &ir::Count,
) -> Lowered<()> {
    if let ir::Count::AsManyAsCan(ir::Expr::Constant(count))
    | ir::Count::Exactly(ir::Expr::Constant(count)) = count
        && let ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter,
        } = objects
    {
        // A lone sacrifice keeps its own continuations. Each player is the
        // simultaneous action's chooser for any count.
        if *count == 1 && !matches!(players, ir::PlayerSet::All) {
            return choose_sacrifice(lowering, scope, operation, players, objects, filter);
        }
        return counted_sacrifice(lowering, scope, operation, players, objects, filter, *count);
    }
    // One joint choice gives every chooser the same bounds.
    let Some(bounds) = each_player_choice::count_bounds(count) else {
        return Err(lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("a different count for each chooser"),
        ));
    };
    chosen_sacrifice(lowering, scope, operation, players, objects, bounds)
}

/// The bounds of a sacrifice of exactly one permanent.
const ONE: (CountBound<'static>, CountBound<'static>) =
    (CountBound::Fixed(1), CountBound::Fixed(1));

/// The permanent kinds that one choice domain of the simultaneous sacrifice
/// can name.
fn sacrifice_domain(
    filter: &ir::ObjectFilter,
) -> Option<vizier_content_magic::simultaneous_sacrifice::SacrificeDomain> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::simultaneous_sacrifice::SacrificeDomain;
    if matches!(filter, ir::ObjectFilter::Any) {
        Some(SacrificeDomain::Permanent)
    } else if let ir::ObjectFilter::CardType(CardType::Creature) = filter {
        Some(SacrificeDomain::Creature)
    } else if let ir::ObjectFilter::CardType(CardType::Artifact) = filter {
        Some(SacrificeDomain::Artifact)
    } else if let ir::ObjectFilter::CardType(CardType::Land) = filter {
        Some(SacrificeDomain::Land)
    } else if matches!(filter, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::CardType(CardType::Land)))
    {
        Some(SacrificeDomain::Nonland)
    } else {
        None
    }
}

/// Rules 101.4 and 701.21a. Each named player chooses the printed number of
/// their own permanents in APNAP order, then all of them are sacrificed at
/// once. A player with fewer permanents sacrifices all of them (609.3).
fn counted_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
    count: i64,
) -> Lowered<()> {
    use super::super::bindings::Resolution;
    use vizier_content_magic::simultaneous_sacrifice::{
        self, SacrificeDomain, SacrificePair, SacrificeScope,
    };
    // The action of the closed domains is rebuilt from the program of the
    // whole ability. A mode asks by the players' selection, which a recipient
    // rebuilds from the program of the mode that waits.
    if scope.spell_mode || scope.triggered_mode {
        let Some(count) = u16::try_from(count).ok().filter(|count| *count > 0) else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("sacrifice count"),
            ));
        };
        let bounds = (CountBound::Fixed(count), CountBound::Fixed(count));
        return chosen_sacrifice(lowering, scope, operation, players, objects, bounds);
    }
    if scope.optional_resolution || scope.payment.is_some() || scope.resolution == Resolution::Other
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice within a sequence"),
        ));
    }
    if scope.sacrifice_unless.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("conditional sacrifice operands"),
        ));
    }
    if scope.controller_sacrifice.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("one sacrifice decision"),
        ));
    }
    let Some(count) = u8::try_from(count).ok().filter(|count| *count > 0) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("sacrifice count"),
        ));
    };
    let Some(domain) = sacrifice_domain(filter) else {
        let count = u16::from(count);
        let bounds = (CountBound::Fixed(count), CountBound::Fixed(count));
        return chosen_sacrifice(lowering, scope, operation, players, objects, bounds);
    };
    let (mode, chooser) = if let ir::PlayerSet::One(player) = players {
        (SacrificeScope::Player, Some(player))
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        (SacrificeScope::Opponents, None)
    } else if matches!(players, ir::PlayerSet::All) {
        (SacrificeScope::Players, None)
    } else {
        let count = u16::from(count);
        let bounds = (CountBound::Fixed(count), CountBound::Fixed(count));
        return chosen_sacrifice(lowering, scope, operation, players, objects, bounds);
    };
    let pair = SacrificePair {
        scope: mode,
        domains: [domain, SacrificeDomain::Absent],
        count,
    };
    if matches!(chooser, None | Some(ir::PlayerRef::AbilityController))
        && scope.extent == Extent::Whole
        && !scope.bindings.announces()
    {
        scope.controller();
        let program = if scope.resolution == Resolution::Triggered {
            simultaneous_sacrifice::trigger_program(pair)
        } else {
            simultaneous_sacrifice::program(pair, None)
        };
        if scope.emitter.emit_sole_program(program) {
            return Ok(());
        }
    }
    let player = match chooser {
        Some(player) => players::lower_player(lowering, scope, player)?,
        None => scope.controller(),
    };
    simultaneous(scope, player, pair);
    Ok(())
}

/// What one joint choice and one batch need of their place.
pub(in crate::oracle_node) fn may_choose_jointly(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
) -> Lowered<()> {
    use super::super::bindings::Resolution;
    // A recipient rebuilds the choice from the program of the ability, or of
    // the mode that waits. Another body without a frame has neither.
    if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("modal object choice"),
        ));
    }
    if scope.optional_resolution || scope.payment.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice within a sequence"),
        ));
    }
    if scope.sacrifice_unless.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("conditional sacrifice operands"),
        ));
    }
    if scope.controller_sacrifice.is_some() || scope.life_loss_repeat.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("one sacrifice decision"),
        ));
    }
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("the player of a loop outside its visit"),
        ));
    }
    Ok(())
}

/// Rules 101.4 and 608.2e. A sacrifice that a loop makes each of its players
/// perform, told per player: each player's permanents are read in that
/// player's visit, so a value such as "the greatest mana value among creatures
/// they control" is that player's own. One joint choice and one batch follow.
/// `None` is another body.
///
/// Work: one scan of the battlefield in each visit, and one pass over the
/// chosen permanents.
pub(in super::super) fn each_players_own(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    if let Some(lowered) = named_players_own(lowering, scope, domain, binding, body) {
        return Some(lowered);
    }
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::PayCost {
                    player: ir::PlayerRef::Bound(payer),
                    cost,
                    optional: false,
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::CostPart::Sacrifice {
            objects,
            choose: Some(count),
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    // Each player gives up only permanents of their own (rule 701.21a).
    if payer.0 != binding || !each_player_choice::names_own_permanents(objects, binding) {
        return None;
    }
    Some(gather_and_sacrifice(
        lowering, scope, operation, domain, binding, objects, count,
    ))
}

/// The same for a set of players that no domain of the engine names, such as
/// announced targets or those who lost life, when "they" is part of what each
/// one sacrifices. Only a player of the set has candidates, so only those
/// players are asked. `None` is another body.
fn named_players_own(
    lowering: &mut Lowering,
    scope: &mut Scope,
    domain: &ir::PlayerSet,
    binding: u32,
    body: &ir::Program,
) -> Option<Lowered<()>> {
    let [
        ir::Instruction::Effect {
            operation:
                operation @ ir::Operation::Sacrifice {
                    players: ir::PlayerSet::One(ir::PlayerRef::Bound(member)),
                    objects,
                    choose: Some(choose),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if member.0 != binding
        || each_player_choice::choosing_players(domain).is_some()
        || !each_player_choice::reads_player(objects, binding)
        || each_player_choice::names_own_permanents(objects, binding)
    {
        return None;
    }
    let (minimum, maximum) = each_player_choice::count_bounds(choose)?;
    let lowered = may_choose_jointly(lowering, scope, operation, domain).and_then(|()| {
        let bounds = each_player_choice::bound_operands(lowering, scope, minimum, maximum)?;
        let candidates = each_player_choice::gather_by_player(
            lowering,
            scope,
            domain,
            |lowering, scope, item| {
                let own = each_player_choice::visit_set(lowering, scope, (binding, item), objects)?;
                under_control(lowering, scope, item, (own, MAXIMUM_BOUNDED_ITEMS))
            },
        )?;
        let chooser = scope.controller();
        let (chosen, _) = each_player_choice::select_by_players_bounded(
            scope,
            chooser,
            ChoosingPlayers::All,
            candidates,
            false,
            bounds,
        );
        apply(
            scope,
            ActionKind::BatchSacrifice,
            vec![chosen],
            MAXIMUM_BOUNDED_ITEMS,
        );
        Ok(())
    });
    Some(lowered)
}

fn gather_and_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    domain: &ir::PlayerSet,
    binding: u32,
    objects: &ir::ObjectSet,
    count: &ir::Count,
) -> Lowered<()> {
    let Some(group) = each_player_choice::choosing_players(domain) else {
        return Err(lowering.refuse(
            "PlayerSet",
            domain,
            NodeCapability::Slot("sacrifice chooser"),
        ));
    };
    may_choose_jointly(lowering, scope, operation, domain)?;
    let Some(bounds) = each_player_choice::count_bounds(count) else {
        return Err(lowering.refuse(
            "Count",
            count,
            NodeCapability::Engine("a different count for each chooser"),
        ));
    };
    let bounds = each_player_choice::bound_operands(lowering, scope, bounds.0, bounds.1)?;
    let candidates =
        each_player_choice::gather_by_player(lowering, scope, domain, |lowering, scope, item| {
            each_player_choice::visit_set(lowering, scope, (binding, item), objects)
        })?;
    let chooser = scope.controller();
    let (chosen, _) = each_player_choice::select_by_players_bounded(
        scope, chooser, group, candidates, false, bounds,
    );
    apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// Rules 101.4, 608.2d and 701.21a. Each named player chooses a number of
/// their own permanents among those that the shared predicate
/// matches, in APNAP order, and then all chosen permanents are sacrificed at
/// once. A player with fewer takes all of them (609.3), and a player with none
/// is not asked. This reads every filter that the closed domains cannot name.
///
/// Work: one scan of the battlefield, one test for each permanent, and for
/// each answer one pass over the matching permanents.
fn chosen_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    bounds: (CountBound<'_>, CountBound<'_>),
) -> Lowered<()> {
    may_choose_jointly(lowering, scope, operation, players)?;
    // One player is asked alone: only that player's permanents are candidates.
    // The players of any other set are asked in turn order.
    let (chooser, group) = if of_shared_targets(scope, players, objects) {
        // Only the player who controls the targets has a candidate.
        (scope.controller(), Some(ChoosingPlayers::All))
    } else if let ir::PlayerSet::One(player) = players {
        let chooser = lowering.field("players", |lowering| {
            players::lower_player(lowering, scope, player)
        })?;
        (chooser, None)
    } else if let Some(group) = each_player_choice::choosing_players(players) {
        (scope.controller(), Some(group))
    } else {
        return described_sacrifice(lowering, scope, players, objects, bounds);
    };
    let (matching, maximum) = sacrificed_set(lowering, scope, objects)?;
    // Rule 701.21a. A player sacrifices only a permanent they control, and a
    // player with none is not asked.
    let candidates = if group.is_some() {
        sacrificeable(scope, matching)
    } else {
        under_control(lowering, scope, chooser, (matching, maximum))?
    };
    let bounds = each_player_choice::bound_operands(lowering, scope, bounds.0, bounds.1)?;
    let (chosen, _) = each_player_choice::select_by_players_bounded(
        scope,
        chooser,
        group.unwrap_or(ChoosingPlayers::All),
        candidates,
        false,
        bounds,
    );
    apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// "Their controller chooses and sacrifices one of them": the player is the
/// controller of targets that must share one (rule 608.2b).
fn of_shared_targets(scope: &Scope, players: &ir::PlayerSet, objects: &ir::ObjectSet) -> bool {
    matches!(
        (players, objects),
        (
            ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)),
            ir::ObjectSet::Targets(slot),
        ) if matches!(
            object.as_ref(),
            ir::ObjectRef::Target { slot: named, .. } if named.0 == slot.0
        ) && scope.bindings.shared_controller_groups.contains(&slot.0)
    )
}

/// The members of the matching set that one player controls.
pub(in crate::oracle_node) fn under_control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: super::Register,
    (matching, maximum): (super::Register, u16),
) -> Lowered<super::Register> {
    let controlled = filter::Filter {
        predicate: Some(ObjectPredicate::ControlledBy(0)),
        inputs: vec![filter::Input::Register(player)],
        zone: None,
    };
    let able = sacrificeable(scope, matching);
    objects::select_matching(lowering, scope, able, maximum, controlled)
}

/// The members that the resolving spell or ability can make their
/// controllers sacrifice. A permanent that can't be sacrificed is no choice
/// (rule 101.2).
pub(in crate::oracle_node) fn sacrificeable(
    scope: &mut Scope,
    objects: super::Register,
) -> super::Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SacrificeableObjects,
        inputs: vec![objects],
    });
    out
}

/// The same choice and batch by a described set of players, such as those
/// who control the most lands. Each visit reads its player's own, and only a
/// player of the set has candidates, so only those players are asked.
///
/// Work: one scan of the battlefield in each visit, and one pass over the
/// chosen permanents.
fn described_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    bounds: (CountBound<'_>, CountBound<'_>),
) -> Lowered<()> {
    let bounds = each_player_choice::bound_operands(lowering, scope, bounds.0, bounds.1)?;
    let candidates =
        each_player_choice::gather_by_player(lowering, scope, players, |lowering, scope, item| {
            let (matching, maximum) = sacrificed_set(lowering, scope, objects)?;
            // Rule 701.21a. A player sacrifices only a permanent they control.
            under_control(lowering, scope, item, (matching, maximum))
        })?;
    let chooser = scope.controller();
    let (chosen, _) = each_player_choice::select_by_players_bounded(
        scope,
        chooser,
        ChoosingPlayers::All,
        candidates,
        false,
        bounds,
    );
    apply(
        scope,
        ActionKind::BatchSacrifice,
        vec![chosen],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// The permanents that this operand names of a choice by each player.
fn jointly_chosen(scope: &Scope, objects: &ir::ObjectSet) -> Option<super::Register> {
    if let ir::ObjectSet::Selected(result) = objects {
        scope
            .joint_choices
            .get(&result.0)
            .filter(|choice| choice.permanents.is_some())?;
        return scope.selections.get(&result.0).map(|&(set, _)| set);
    }
    if let ir::ObjectSet::Unselected(result) = objects {
        return scope
            .joint_choices
            .get(&result.0)
            .filter(|choice| choice.permanents.is_some())
            .and_then(|choice| choice.unchosen);
    }
    None
}

/// The action that asks each named player in turn order and then moves all the
/// chosen permanents at once (rules 101.4, 608.2e).
fn simultaneous(
    scope: &mut Scope,
    player: super::Register,
    pair: vizier_content_magic::simultaneous_sacrifice::SacrificePair,
) {
    let [domain, other] = pair.domains;
    let mode = scope.emitter.constant(pair.scope_operand());
    let first = scope.emitter.constant(domain.tag());
    let second = scope.emitter.constant(other.tag());
    apply(
        scope,
        ActionKind::SimultaneousSacrifice,
        vec![player, mode, first, second],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

/// Rule 701.21. The specified player chooses among permanents they control.
/// The creature or land is chosen on resolution and is never a target.
fn choose_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    objects: &ir::ObjectSet,
    filter: &ir::ObjectFilter,
) -> Lowered<()> {
    use super::super::bindings::EventPlayer;
    use super::super::bindings::{Extent, Resolution};
    use crate::TriggerPlayer;
    use vizier_content_magic::simultaneous_sacrifice::{
        self, SacrificeDomain, SacrificePair, SacrificeScope,
    };
    if scope.life_loss_repeat == Some(super::super::bindings::LifeLossRepeat::Start)
        && scope.resolution == Resolution::Triggered
        && scope.extent == Extent::Whole
        && scope.final_step
        && !scope.bindings.announces()
        && scope.controller_sacrifice.is_none()
        && matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        && matches!(filter, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
    {
        scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: crate::TargetSpecPredicate::PermanentTypes(
                crate::PermanentType::ALL.to_vec(),
            ),
            controller: TriggerPlayer::AbilityController,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: true,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Sacrificed,
        }));
        return Ok(());
    }
    if scope.optional_resolution || scope.payment.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice within a sequence"),
        ));
    }
    if scope.controller_sacrifice.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("one sacrifice decision"),
        ));
    }
    // A single controller answers with an object. An opponent batch
    // collects object lists in turn order before committing the moves.
    let controller = if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Some(TriggerPlayer::AbilityController)
    } else if matches!(players, ir::PlayerSet::One(ir::PlayerRef::EventSubject)) {
        match scope.event_player {
            EventPlayer::TurnPlayer => Some(TriggerPlayer::ActivePlayer),
            EventPlayer::Available => Some(TriggerPlayer::DefendingPlayer),
            EventPlayer::Unavailable
            | EventPlayer::ManaActivator { .. }
            | EventPlayer::ManaRecipient(_)
            | EventPlayer::SpellCaster(_)
            | EventPlayer::DiscardCause(_)
            | EventPlayer::CaptureOnRead
            | EventPlayer::Requested
            | EventPlayer::EntryActor
            | EventPlayer::Defender(_)
            | EventPlayer::GroupDefender(_)
            | EventPlayer::GroupAttacked(_)
            | EventPlayer::Read(_) => None,
        }
    } else if matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject))
    {
        Some(TriggerPlayer::SubjectController)
    } else {
        None
    };
    if scope.resolution == Resolution::Triggered
        && !scope.bindings.announces()
        && let Some(controller) = controller
        && let ir::ObjectFilter::CardType(kind) = filter
        && let Some(kind) = vocabulary::permanent_type(kind)
        // This continuation owns the whole resolution. In a sequence it keeps
        // only the land receipt that a following test reads; every other
        // sacrifice is a staged action.
        && (scope.extent == Extent::Whole
            || scope.extent == Extent::Step
                && scope.test_follows
                && controller == TriggerPlayer::AbilityController
                && kind == crate::PermanentType::Land
                && scope.emitter.body_is_empty())
    {
        // The conditional continuation is deployed for the controller's
        // choice of a creature at source entry only.
        if scope.sacrifice_unless.is_some()
            && (controller != TriggerPlayer::AbilityController
                || kind != crate::PermanentType::Creature
                || !scope.source_entry)
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("conditional sacrifice operands"),
            ));
        }
        if scope.extent == Extent::Step {
            scope.sacrifice_receipt = scope.result;
            if scope.sacrifice_receipt.is_none() {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Binding("sacrifice result"),
                ));
            }
        }
        scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: scope.sacrifice_unless.take(),
            predicate: crate::TargetSpecPredicate::PermanentTypes(vec![kind]),
            controller,
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: if controller == TriggerPlayer::ActivePlayer {
                crate::ResolutionSacrificeOutcome::Always
            } else {
                crate::ResolutionSacrificeOutcome::Sacrificed
            },
        }));
        return Ok(());
    }
    // The resolution choice excludes the object currently attached to the
    // source, including its last known attachment if the Aura has left.
    if scope.extent == Extent::Whole
        && scope.resolution == Resolution::Triggered
        && scope.source_entry
        && lowering.host_type() == Some(crate::PermanentType::Creature)
        && scope.bindings.single_player_target()
        && matches!(players, ir::PlayerSet::One(ir::PlayerRef::Target { slot, index: 0 }) if slot.0 == 0)
        && super::super::targets::creature_other_than_attached(filter)
    {
        scope.controller_sacrifice = Some(Box::new(crate::ResolutionSacrificeSpec {
            unless_opponent_counters: None,
            predicate: crate::TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                crate::PermanentType::Creature,
            ]),
            controller: TriggerPlayer::TargetPlayer { target_group: 1 },
            chooser: crate::ResolutionSacrificeChooser::Controller,
            exclude_source: false,
            source_only: false,
            minimum: 1,
            effect_on: crate::ResolutionSacrificeOutcome::Always,
        }));
        return Ok(());
    }
    let Some(domain) = sacrifice_domain(filter) else {
        return chosen_sacrifice(lowering, scope, operation, players, objects, ONE);
    };
    let targeted_spell = matches!(players, ir::PlayerSet::One(ir::PlayerRef::Target { .. }))
        && scope.resolution == Resolution::Spell;
    let group = if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Some(SacrificeScope::Player)
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(SacrificeScope::Opponents)
    } else {
        None
    };
    // The action of the closed domains is rebuilt from the program of the
    // whole ability. A mode asks by the players' selection, as a counted one
    // does, so each occurrence of a mode is rebuilt from its own program.
    if scope.resolution == Resolution::Other && (scope.spell_mode || scope.triggered_mode) {
        return chosen_sacrifice(lowering, scope, operation, players, objects, ONE);
    }
    // A lone sacrifice by the controller or the opponents has its own program.
    if scope.extent == Extent::Whole && !targeted_spell {
        if let Some(group) = group
            && !scope.bindings.announces()
            && matches!(scope.resolution, Resolution::Spell | Resolution::Triggered)
        {
            let pair = SacrificePair {
                scope: group,
                domains: [domain, SacrificeDomain::Absent],
                count: 1,
            };
            scope.controller();
            let program = if scope.resolution == Resolution::Triggered {
                simultaneous_sacrifice::trigger_program(pair)
            } else {
                simultaneous_sacrifice::program(pair, None)
            };
            if scope.emitter.emit_sole_program(program) {
                return Ok(());
            }
        }
        if scope.resolution == Resolution::Other {
            return Err(lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("sacrifice outside a resolution"),
            ));
        }
    }
    // Several players with no program of their own choose in one joint
    // choice (rules 101.4 and 701.21a).
    if group.is_none() && !matches!(players, ir::PlayerSet::One(_)) {
        return chosen_sacrifice(lowering, scope, operation, players, objects, ONE);
    }
    positioned_sacrifice(lowering, scope, operation, players, domain, group)
}

/// One chosen permanent at any other position is a staged action (rule
/// 608.2c). The frame admits it only where a recipient can rebuild it.
fn positioned_sacrifice(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    domain: vizier_content_magic::simultaneous_sacrifice::SacrificeDomain,
    group: Option<vizier_content_magic::simultaneous_sacrifice::SacrificeScope>,
) -> Lowered<()> {
    use super::super::bindings::Resolution;
    use vizier_content_magic::simultaneous_sacrifice::{
        SacrificeDomain, SacrificePair, SacrificeScope,
    };
    if scope.sacrifice_unless.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("conditional sacrifice operands"),
        ));
    }
    if scope.extent != Extent::Whole && scope.resolution == Resolution::Other {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("sacrifice within a sequence"),
        ));
    }
    let (mode, chooser) = if let ir::PlayerSet::One(player) = players {
        let chooser = players::lower_player(lowering, scope, player)?;
        (SacrificeScope::Player, chooser)
    } else if let Some(group) = group {
        (group, scope.controller())
    } else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("sacrifice by each player of a set that no register holds"),
        ));
    };
    let pair = SacrificePair {
        scope: mode,
        domains: [domain, SacrificeDomain::Absent],
        count: 1,
    };
    simultaneous(scope, chooser, pair);
    Ok(())
}

/// "Sacrifice it at the beginning of the next end step" for the tokens that
/// one creation of the same ability made (rule 603.7c).
pub(in crate::oracle_node) fn sacrifices_created_at_end(
    operation: &ir::Operation,
    created: u32,
) -> bool {
    let ir::Operation::CreateDelayedTrigger {
        event,
        start: ir::DelayedStart::Immediately,
        expires: None,
        intervening_if: None,
        body,
    } = operation
    else {
        return false;
    };
    matches!(
        event.as_ref(),
        ir::EventSpec::Turn {
            players: ir::PlayerSet::All,
            point: ir::TurnPoint::EndStepBegins
        }
    ) && matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect {
            operation: ir::Operation::Sacrifice {
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                objects: ir::ObjectSet::Created(receipt),
                choose: None,
            },
            ..
        }] if receipt.0 == created && created != u32::MAX
    )
}

/// The receipt consumed by a controller's sacrifice of a moved set.
pub(in crate::oracle_node) fn sacrificed_transition(operation: &ir::Operation) -> Option<u32> {
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::Transition {
                result,
                phase: ir::ObjectPhase::After,
            },
        choose: None,
    } = operation
    {
        Some(result.0)
    } else {
        None
    }
}

/// A singleton after-move result refers to the returned incarnation.
pub(in crate::oracle_node) fn sacrificed_single_result(operation: &ir::Operation) -> Option<u32> {
    if let ir::Operation::Sacrifice {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        objects:
            ir::ObjectSet::One(ir::ObjectRef::Result {
                result,
                phase: ir::ObjectPhase::After,
                index: 0,
            }),
        choose: None,
    } = operation
    {
        Some(result.0)
    } else {
        None
    }
}
