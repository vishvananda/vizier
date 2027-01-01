//! Battlefield arrivals that carry entry state. Counters, the tapped status,
//! the shown face and an attachment are part of the entry itself (rules
//! 122.6a, 303.4i, 614.1c and 712.14a), so one action commits them with the
//! move. Every other modified arrival is left to the caller, which refuses it.
//!
//! The work is constant for each moved object.

use oracle_ir::counter::CounterKind;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, AttachedAuraReturnKind, Capability, DecisionKind, Operation, QueryKind, RegionKind,
    Register, ValueType,
};

use super::super::bindings::{EventBinding, Scope};
use super::super::context::{Host, Lowered, Lowering, NodeCapability};
use super::resolve_region;

/// Whether a set of at most one object is lowered as that one object: a
/// library position has no batch form, and one countered or attacking
/// arrival needs none.
pub(super) fn moves_one_at_a_time(destination: &ir::MovementDestination) -> bool {
    matches!(destination, ir::MovementDestination::Library { .. })
        || matches!(destination, ir::MovementDestination::Battlefield { arrival, .. }
            if attacking(arrival) || attacked_player(arrival).is_some())
        || matches!(destination, ir::MovementDestination::Battlefield { arrival, .. }
            if !arrival.counters.is_empty())
        || matches!(destination, ir::MovementDestination::Exile { arrival, .. }
            if !arrival.counters.is_empty())
}

/// "Exile it with a ... counter on it": one object goes to exile with one
/// counter kind, and the counters are part of the move (rule 122.1).
pub(super) fn exiled_with_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    batch: bool,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Exile {
        visibility: ir::ExileVisibility::FaceUp,
        arrival,
    } = destination
    else {
        return None;
    };
    if batch || !arrival.states.is_empty() || object.value_type != ValueType::Target {
        return None;
    }
    let (counter, count) = match counter_entry(lowering, scope, &arrival.counters)? {
        Ok(entry) => entry,
        Err(refusal) => return Some(Err(refusal)),
    };
    let ability = scope.ability();
    let region = resolve_region(scope, RegionKind::Exile, None);
    let controller = scope.controller();
    countered(
        scope,
        [object, region, controller, ability],
        (counter, count),
        false,
    );
    Some(Ok(()))
}

/// Name the engine gap for an exile move that no operand here can hold.
pub(super) fn exile_refusal(
    visibility: ir::ExileVisibility,
    arrival: &ir::ExileArrival,
) -> NodeCapability {
    use ir::ExileState as State;
    match visibility {
        ir::ExileVisibility::FaceDown => {
            return NodeCapability::Engine("face down exile by a resolving move");
        }
        ir::ExileVisibility::FaceUp => {}
    }
    let Some(state) = arrival.states.first() else {
        return NodeCapability::Engine("counters on a moved set in exile");
    };
    NodeCapability::Engine(match state {
        State::FaceDown => "face down exile by a resolving move",
        State::Changes(..) | State::ChangesUntil { .. } | State::Perpetual(..) => {
            "exiled card characteristics"
        }
        State::When { .. } => "entry state decided by the arriving object",
        State::ExilePile { .. } => "exile pile",
        State::Optional { .. } => "entry choice by a resolving move",
        State::ExiledFor(..) | State::ExiledForWith { .. } => "exile until a duration",
    })
}

/// Lower one object's arrival with one counter kind, or the return of
/// a captured graveyard card with its back face up.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    batch: bool,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if batch || arrival.controller.is_some() {
        return None;
    }
    if attacking(arrival) && matches!(object.value_type, ValueType::Target | ValueType::Object) {
        return Some(enter_attacking(
            lowering,
            scope,
            object,
            destination,
            controller,
        ));
    }
    if let Some(player) = attacked_player(arrival)
        && matches!(object.value_type, ValueType::Target | ValueType::Object)
    {
        return Some(enter_attacking_player(
            lowering,
            scope,
            object,
            destination,
            controller,
            player,
        ));
    }
    if object.value_type != ValueType::Target {
        return None;
    }
    let successor_owner = if let EventBinding::Read { target, owner } = scope.graveyard_successor
        && target == object
    {
        Some(owner)
    } else {
        None
    };
    if arrival.states.is_empty()
        && let Some(entry) = counter_entry(lowering, scope, &arrival.counters)
    {
        let (counter, count) = match entry {
            Ok(entry) => entry,
            Err(refusal) => return Some(Err(refusal)),
        };
        let ability = scope.ability();
        let region = resolve_region(scope, RegionKind::Battlefield, None);
        let controller = match entry_controller(lowering, scope, controller, object) {
            Ok(controller) => controller,
            Err(refusal) => return Some(Err(refusal)),
        };
        countered(
            scope,
            [object, region, controller, ability],
            (counter, count),
            arrival.tapped,
        );
        return Some(Ok(()));
    }
    // Only the captured graveyard card has a known zone to return from.
    if arrival.counters.is_empty()
        && let Some(host) = transformed_host(&arrival.states)
        && let Some(owner) = successor_owner
    {
        let host = match announced_host(lowering, scope, host) {
            Ok(host) => host,
            Err(refusal) => return Some(Err(refusal)),
        };
        let controller = if under_owner(controller)? {
            owner
        } else {
            scope.controller()
        };
        let tapped = constant_bool(scope, arrival.tapped);
        scope.keyword_actions.insert("Transform");
        scope.emitter.mark_departure(object);
        super::super::operation::apply(
            scope,
            ActionKind::ReturnCardTransformed,
            [object, controller, tapped]
                .into_iter()
                .chain(host)
                .collect(),
            1,
        );
        return Some(Ok(()));
    }
    None
}

/// The announced object or player that a transformed card enters attached to,
/// if there is one.
#[derive(Clone, Copy)]
enum CardHost<'a> {
    Nothing,
    Object(&'a ir::ObjectRef),
    Player(&'a ir::PlayerRef),
}

/// "Transformed", alone or attached to one announced target.
fn transformed_host(states: &[ir::BattlefieldState]) -> Option<CardHost<'_>> {
    use ir::BattlefieldState as State;
    let [State::Transformed, rest @ ..] = states else {
        return None;
    };
    if rest.is_empty() {
        return Some(CardHost::Nothing);
    }
    if let [State::AttachedTo(host @ ir::ObjectRef::Target { .. })] = rest {
        return Some(CardHost::Object(host));
    }
    if let [State::AttachedToPlayer(host @ ir::PlayerRef::Target { .. })] = rest {
        return Some(CardHost::Player(host));
    }
    None
}

fn announced_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    host: CardHost<'_>,
) -> Lowered<Option<Register>> {
    let host = match host {
        CardHost::Nothing => return Ok(None),
        CardHost::Object(host) => super::super::objects::lower_object(lowering, scope, host)?,
        CardHost::Player(host) => super::super::players::lower_player(lowering, scope, host)?,
    };
    Ok(Some(super::super::objects::as_target(scope, host)))
}

/// "Tapped and attacking" with no player or permanent that the effect names:
/// the controller of the creature chooses it (rule 508.4). The creature can
/// enter with counters of one kind.
fn attacking(arrival: &ir::BattlefieldArrival) -> bool {
    arrival.tapped
        && arrival.counters.len() <= 1
        && matches!(
            arrival.states.as_slice(),
            [ir::BattlefieldState::Attacking { player: None, .. }]
        )
}

/// The one player of "tapped and attacking that player". A planeswalker of
/// that player is a choice that this entry does not make.
fn attacked_player(arrival: &ir::BattlefieldArrival) -> Option<&ir::PlayerRef> {
    if !arrival.tapped || !arrival.counters.is_empty() {
        return None;
    }
    let [
        ir::BattlefieldState::Attacking {
            player: Some(player),
            or_planeswalker: false,
        },
    ] = arrival.states.as_slice()
    else {
        return None;
    };
    Some(player)
}

/// The effect names the attacked player, so the entry asks nothing.
fn enter_attacking_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    controller: &ir::EntryController,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    if scope.loop_player.is_some()
        || scope.repeated_choice.is_some()
        || scope.coin_process.is_some()
        || scope.life_loss_repeat.is_some()
    {
        return Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine("attacking entry inside a loop"),
        ));
    }
    let controller = entry_controller(lowering, scope, controller, object)?;
    let player = super::super::players::lower_player(lowering, scope, player)?;
    let target = if object.value_type == ValueType::Target {
        object
    } else {
        super::super::objects::as_target(scope, object)
    };
    let region = resolve_region(scope, RegionKind::Battlefield, None);
    scope.emitter.mark_departure(object);
    super::super::operation::apply(
        scope,
        ActionKind::PutAttackingPlayer,
        vec![target, region, controller, player],
        1,
    );
    Ok(())
}

/// Put one card onto the battlefield tapped and attacking. The entry asks its
/// controller what it attacks. A recipient root rebuilds that question from
/// the start of the program, or from the recorded cards of one choice of
/// objects, so every other earlier wait is refused.
fn enter_attacking(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: Register,
    destination: &ir::MovementDestination,
    controller: &ir::EntryController,
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering, gap| {
        Err(lowering.refuse(
            "MovementDestination",
            destination,
            NodeCapability::Engine(gap),
        ))
    };
    if scope.loop_player.is_some()
        || scope.repeated_choice.is_some()
        || scope.coin_process.is_some()
        || scope.life_loss_repeat.is_some()
    {
        return refuse(lowering, "attacking entry inside a loop");
    }
    let (mut selections, mut answers, mut others) = (0_u32, 0_u32, 0_u32);
    for operation in scope.emitter.effects() {
        count_waits(operation, [&mut selections, &mut answers, &mut others]);
    }
    // The record of a choice of objects also stands for the "may" before it.
    if others > 0 || selections > 1 || (answers > 0 && selections == 0) {
        return refuse(lowering, "attacking entry after another decision");
    }
    let controller = entry_controller(lowering, scope, controller, object)?;
    let counters = if let ir::MovementDestination::Battlefield { arrival, .. } = destination {
        arrival.counters.as_slice()
    } else {
        &[]
    };
    let counters = counter_entry(lowering, scope, counters).transpose()?;
    let target = if object.value_type == ValueType::Target {
        object
    } else {
        super::super::objects::as_target(scope, object)
    };
    let region = resolve_region(scope, RegionKind::Battlefield, None);
    let mut inputs = vec![target, region, controller];
    if let Some((counter, count)) = counters {
        inputs.extend([scope.emitter.constant(counter), count]);
        scope.emitter.require(Capability::CounterChangeProposal);
    }
    scope.emitter.mark_departure(object);
    super::super::operation::apply(scope, ActionKind::PutAttackingWithChoice, inputs, 1);
    Ok(())
}

/// Count the waits of an operation and of the operations inside it: choices
/// of objects, "may" answers and every other decision. The work is linear in
/// the program.
fn count_waits(operation: &Operation, [selections, answers, others]: [&mut u32; 3]) {
    let blocks = vizier_rules::register_flow::blocks(operation);
    if blocks.is_empty() {
        if matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                ..
            }
        ) || *answers == 0
            && matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::BindLibrarySelection,
                    ..
                }
            )
        {
            // A choice among looked-at cards stands for no earlier answer,
            // so after one it is another decision.
            *selections += 1;
        } else if matches!(
            operation,
            Operation::Choose {
                kind: DecisionKind::Boolean,
                ..
            }
        ) {
            *answers += 1;
        } else if vizier_rules::choice_prefix::suspends(operation)
            // A second attacking entry asks its own question.
            || matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::PutAttackingWithChoice,
                    ..
                }
            )
        {
            *others += 1;
        }
        return;
    }
    for inner in blocks.into_iter().flatten() {
        count_waits(inner, [&mut *selections, &mut *answers, &mut *others]);
    }
}

/// One counter kind with any number of counters.
/// The result is the runtime tag of the kind and the number, which is read
/// once, before the move (rule 608.2h). A number below zero is zero (rule
/// 107.1b).
pub(super) fn counter_entry(
    lowering: &mut Lowering,
    scope: &mut Scope,
    counters: &[(CounterKind, ir::Expr)],
) -> Option<Lowered<(i64, Register)>> {
    let [(kind, amount)] = counters else {
        return None;
    };
    Some(
        super::super::vocabulary::counter_kind(lowering, kind).and_then(|counter| {
            let count = super::super::values::nonnegative(lowering, scope, amount)?;
            Ok((counter.runtime_tag(), count))
        }),
    )
}

/// The player under whose control one object enters (rule 110.2a): its
/// owner, or the player that the destination names.
pub(in crate::oracle_node) fn entry_controller(
    lowering: &mut Lowering,
    scope: &mut Scope,
    controller: &ir::EntryController,
    object: Register,
) -> Lowered<Register> {
    match controller {
        ir::EntryController::Owner => {
            if let EventBinding::Read { target, owner } = scope.graveyard_successor
                && target == object
            {
                return Ok(owner);
            }
            Ok(super::super::players::query_player(
                scope,
                QueryKind::Owner,
                Capability::OwnerQuery,
                object,
            ))
        }
        ir::EntryController::Player(player) => lowering.field("controller", |lowering| {
            super::super::players::lower_player(lowering, scope, player)
        }),
    }
}

/// A triggered mode can name an opponent to receive the cards of an
/// earlier exile (rules 400.7 and 608.2d). Ask once for the whole entry,
/// outside the simultaneous batch, and only if the zone filter found cards.
pub(super) fn under_chosen_opponent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    bound: u16,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Battlefield {
        controller: ir::EntryController::Player(ir::PlayerRef::OneOf(players)),
        arrival,
    } = destination
    else {
        return None;
    };
    if !scope.triggered_mode
        || !scope.final_step
        || !scope.emitter.at_root()
        || scope.loop_player.is_some()
        || scope.choice.is_some()
        || !matches!(
            players.as_ref(),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
        || arrival.tapped
        || arrival.controller.is_some()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
    {
        return None;
    }
    let present = super::super::receipt::not_empty(scope, set);
    scope.emitter.open_block();
    let player = super::super::chosen::fresh_opponent(scope);
    let battlefield = resolve_region(scope, RegionKind::Battlefield, None);
    let entry = super::move_batch(
        lowering,
        scope,
        super::super::objects::Objects::Set(set, bound),
        battlefield,
        player,
    );
    let operations = scope.emitter.close_block();
    scope.emitter.push(super::super::flow::conditional(
        present,
        false,
        operations,
        Vec::new(),
    ));
    Some(entry)
}

/// Whether the arrival is under its owner's control, or else under the
/// ability controller's. A set entry has no operand for another player.
pub(super) fn under_owner(controller: &ir::EntryController) -> Option<bool> {
    match controller {
        ir::EntryController::Owner => Some(true),
        ir::EntryController::Player(player) => {
            matches!(player, ir::PlayerRef::AbilityController).then_some(false)
        }
    }
}

/// A set of cards that enters together with counters (rule 608.2h). The one
/// action commits every entry in one batch; a simultaneous block cannot hold
/// it, so the set form replaces the per-object effects.
pub(super) fn countered_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: Register,
    bound: u16,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    if arrival.controller.is_some() {
        return None;
    }
    let Some(owners) = under_owner(controller) else {
        return (!arrival.counters.is_empty()).then(|| {
            Err(lowering.refuse(
                "MovementDestination",
                destination,
                NodeCapability::Engine("set entry with counters under another player"),
            ))
        });
    };
    if !arrival.states.is_empty() {
        return None;
    }
    let (counter, count) = match counter_entry(lowering, scope, &arrival.counters)? {
        Ok(entry) => entry,
        Err(refusal) => return Some(Err(refusal)),
    };
    let owners = constant_bool(scope, owners);
    let tapped = constant_bool(scope, arrival.tapped);
    let counter = scope.emitter.constant(counter);
    require_countered(scope);
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CounteredObjectRelocation,
        inputs: vec![set, owners, tapped, counter, count],
        continuation_slot: None,
        item_bound: bound,
    });
    Some(Ok(()))
}

/// "Return this card from your graveyard to the battlefield attached to" a
/// target or the entering permanent. The engine checks that the card is
/// still there and that the host is legal (rule 303.4i).
pub(super) fn graveyard_aura(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
) -> Option<Lowered<()>> {
    let ir::MovementDestination::Battlefield {
        controller,
        arrival,
    } = destination
    else {
        return None;
    };
    let [ir::BattlefieldState::AttachedTo(host)] = arrival.states.as_slice() else {
        return None;
    };
    // A card in a graveyard is controlled by its owner, so both readings of
    // the controller name the same player.
    under_owner(controller)?;
    if !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        || lowering.zones.as_deref() != Some(&[crate::AbilityZone::Graveyard])
        || arrival.controller.is_some()
        || arrival.tapped
        || !arrival.counters.is_empty()
    {
        return None;
    }
    Some(attach(lowering, scope, host))
}

fn attach(lowering: &mut Lowering, scope: &mut Scope, host: &ir::ObjectRef) -> Lowered<()> {
    // Only a card that enchants a permanent has a host type here. An
    // Equipment has one too, but the engine returns only an Aura this way.
    if matches!(lowering.host, None | Some(Host::EquippedCreature))
        || !matches!(
            host,
            ir::ObjectRef::Target { .. } | ir::ObjectRef::EventSubject
        )
    {
        return Err(lowering.refuse(
            "ObjectRef",
            host,
            NodeCapability::Engine("entry attached to this host"),
        ));
    }
    let target = super::super::objects::lower_object(lowering, scope, host)?;
    scope.emitter.require(Capability::StateQuery);
    let object = scope.emitter.register(ValueType::Object);
    scope.emitter.push(Operation::Query {
        out: object,
        kind: QueryKind::TargetObject,
        inputs: vec![target],
    });
    let policy = scope
        .emitter
        .constant(AttachedAuraReturnKind::SourceAuraToBattlefieldAttached.tag());
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::AuraReturn));
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::AuraReturn,
        inputs: vec![object, policy],
        continuation_slot: None,
        item_bound: 1,
    });
    Ok(())
}

/// Name the engine gap for the first part of an arrival that no move here
/// can hold.
pub(super) fn refusal(arrival: &ir::BattlefieldArrival) -> NodeCapability {
    use ir::BattlefieldState as State;
    let Some(state) = arrival.states.first() else {
        return NodeCapability::Engine(if arrival.controller.is_some() {
            "second entry controller"
        } else {
            "several counter kinds on one entry"
        });
    };
    NodeCapability::Engine(match state {
        State::FaceDown
        | State::FaceDownAs(..)
        | State::FaceDownWith { .. }
        | State::FaceDownLand(..) => "face down entry by a resolving move",
        State::Attacking { player: None, .. } => {
            "attacking entry of several cards or with more state"
        }
        State::Attacking {
            player: Some(..), ..
        } => "attacking entry with a player that the effect names",
        State::Blocking(..) => "blocking entry",
        State::CopyOf { .. } => "entry as a copy",
        State::Changes(..)
        | State::ChangesUntil { .. }
        | State::Perpetual(..)
        | State::NotAnAura => "entry characteristics",
        State::AttachedToChosen(..)
        | State::ChooseChanges(..)
        | State::CountersOfChoice { .. }
        | State::Optional { .. } => "entry choice by a resolving move",
        State::AttachedTo(..) | State::AttachedToPlayer(..) => "attached entry to this host",
        State::When { .. } => "entry state decided by the arriving object",
        State::Transformed | State::Flipped | State::Prepared => "entry face by a resolving move",
        State::CountersOf { .. } | State::NotedCounters => "entry counters of another object",
        State::LinkExiledCards(..) => "entry exile link",
    })
}

fn require_countered(scope: &mut Scope) {
    scope.emitter.require(Capability::ZoneMoveProposal);
    scope.emitter.require(Capability::CounterChangeProposal);
    scope.emitter.require(Capability::CoreAction(
        ActionKind::CounteredObjectRelocation,
    ));
}

/// The relocation commits the counters before the new permanent can be
/// observed by entry triggers. A tapped entry adds the optional operand.
fn countered(
    scope: &mut Scope,
    [object, region, controller, ability]: [Register; 4],
    (counter, count): (i64, Register),
    tapped: bool,
) {
    let ordinal = scope.emitter.constant(0);
    let disabled = constant_bool(scope, false);
    let counter = scope.emitter.constant(counter);
    let enabled = constant_bool(scope, true);
    let mut inputs = vec![
        object, region, controller, ability, ordinal, disabled, disabled, counter, count, enabled,
    ];
    if tapped {
        inputs.push(constant_bool(scope, true));
    }
    require_countered(scope);
    scope.emitter.mark_departure(object);
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::CounteredObjectRelocation,
        inputs,
        continuation_slot: None,
        item_bound: 1,
    });
}

pub(super) fn constant_bool(scope: &mut Scope, value: bool) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool { out, value });
    out
}
