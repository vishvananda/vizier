//! Owners of `ir::PlayerRef` and `ir::PlayerSet`.

/// The controller of the object which supplied the event, not the ability's
/// controller. A mana activation binds this player when it is performed.
pub(super) fn event_subject_controller(player: &oracle_ir_grammar::model::ir::PlayerRef) -> bool {
    use oracle_ir_grammar::model::ir;
    matches!(player, ir::PlayerRef::ControllerOf(object)
        if matches!(object.as_ref(), ir::ObjectRef::EventSubject))
}

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, DecisionKind, IterationAuthority, MAXIMUM_BOUNDED_ITEMS, Operation,
    QueryKind, Register, SelectorKind, ValueType,
};

use super::bindings::{EventPlayer, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};
use super::performed;

pub(super) fn toward_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    action: ir::PlayerPairAction,
    actor: &ir::PlayerSet,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    match action {
        ir::PlayerPairAction::ExchangeLife => {
            let actor = lowering.field("actor", |lowering| {
                lower_single_player(lowering, scope, actor)
            })?;
            let player =
                lowering.field("player", |lowering| lower_player(lowering, scope, player))?;
            super::operation::exchange_life_totals(scope, actor, player);
            Ok(())
        }
        ir::PlayerPairAction::Heist => {
            super::heist::lower(lowering, scope, operation, actor, player)
        }
        // Rule 723: the control waits for the named turn or combat phase.
        ir::PlayerPairAction::ControlNextTurn | ir::PlayerPairAction::ControlNextCombat => {
            let actor = lowering.field("actor", |lowering| {
                lower_single_player(lowering, scope, actor)
            })?;
            let player =
                lowering.field("player", |lowering| lower_player(lowering, scope, player))?;
            let kind = if matches!(action, ir::PlayerPairAction::ControlNextCombat) {
                ActionKind::ControlPlayerNextCombat
            } else {
                ActionKind::ControlPlayerNextTurn
            };
            super::operation::apply(scope, kind, vec![actor, player], 1);
            Ok(())
        }
    }
}

/// A player selected by the predicate must be the same player whose attack
/// was recorded in the current turn.
pub(super) fn attacked_this_turn(players: &ir::PlayerSet) -> bool {
    let ir::PlayerSet::Matching { binding, condition } = players else {
        return false;
    };
    matches!(super::turn_history::history_at_least_one(condition),
        Some(ir::EventSpec::Player {
            event: ir::PlayerEvent::Attacks,
            players: ir::PlayerSet::One(ir::PlayerRef::Bound(attacker)),
            objects: None,
        }) if attacker.0 == binding.0)
}

#[cfg(test)]
mod history_tests {
    use super::*;

    #[test]
    fn attack_target_requires_the_bound_player_and_this_turn() {
        let mut value = serde_json::json!({"kind":"Matching","args":{
            "binding":0,"condition":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{
                    "event":{"Player":{"event":"Attacks","objects":null,
                        "players":{"kind":"One","args":{"kind":"Bound","args":0}}}},
                    "measure":"Occurrences","window":"ThisTurn"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual",
                    "value":{"kind":"Constant","args":1}}}}}}});
        let parse = |value| serde_json::from_value::<ir::PlayerSet>(value).unwrap();
        assert!(attacked_this_turn(&parse(value.clone())));
        value["args"]["condition"]["args"]["left"]["args"]["window"] = "ThisGame".into();
        assert!(!attacked_this_turn(&parse(value.clone())));
        value["args"]["condition"]["args"]["left"]["args"]["window"] = "ThisTurn".into();
        value["args"]["condition"]["args"]["left"]["args"]["event"]["Player"]["players"]["args"]
            ["args"] = 1.into();
        assert!(!attacked_this_turn(&parse(value)));
    }
}

/// Opponents whose bound player identity is the historical recipient.
pub(super) fn opponents_damaged_by_source(players: &ir::PlayerSet) -> bool {
    let ir::PlayerSet::Intersection(sets) = players else {
        return false;
    };
    let ([
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        ir::PlayerSet::Matching { binding, condition },
    ]
    | [
        ir::PlayerSet::Matching { binding, condition },
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
    ]) = sets.as_slice()
    else {
        return false;
    };
    matches!(super::turn_history::source_damage_this_game(condition),
        Some(ir::DamageRecipients::Players(ir::PlayerSet::One(ir::PlayerRef::Bound(player)))) if player.0 == binding.0)
}

/// Whether a set denotes exactly the ability controller.
pub(super) fn is_controller(players: &ir::PlayerSet) -> bool {
    matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    )
}

/// Whether two references name a player in the same way. The IR types have no
/// equality of their own.
pub(super) fn same_player(left: &ir::PlayerRef, right: &ir::PlayerRef) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

/// Whether two sets name their players in the same way.
pub(super) fn same_set(left: &ir::PlayerSet, right: &ir::PlayerSet) -> bool {
    serde_json::to_value(left).ok() == serde_json::to_value(right).ok()
}

/// A replacement subscription for the controller binds its event subject
/// to that same player.
pub(super) fn is_controller_or_event_subject(players: &ir::PlayerSet) -> bool {
    is_controller(players) || matches!(players, ir::PlayerSet::One(ir::PlayerRef::EventSubject))
}

/// The current controller of the object attached to this ability's source.
pub(super) fn attached_controller(players: &ir::PlayerSet) -> bool {
    matches!(players, ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
        if super::objects::is_attached_to_source(object))
}

/// Returns whether the opponent acts first. Exactly one role is
/// delegated to a single opponent of the controller.
pub(super) fn controller_and_opponent(
    first: &ir::PlayerRef,
    second: &ir::PlayerRef,
) -> Option<bool> {
    let opponent = |player: &ir::PlayerRef| {
        matches!(player, ir::PlayerRef::OneOf(set)
        if matches!(set.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
    };
    match (first, second) {
        (player, ir::PlayerRef::AbilityController) if opponent(player) => Some(true),
        (ir::PlayerRef::AbilityController, player) if opponent(player) => Some(false),
        _ => None,
    }
}

/// The active player as fixed when a delayed trigger is registered.
pub(super) fn active_at_registration(player: &ir::PlayerRef) -> bool {
    matches!(player, ir::PlayerRef::AsOf { moment, player }
        if matches!(moment.as_ref(), ir::Moment::DelayedRegistration)
            && matches!(player.as_ref(), ir::PlayerRef::Active))
}

fn lower_event_subject_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    match scope.event_player {
        EventPlayer::Unavailable
        | EventPlayer::DiscardCause(_)
        | EventPlayer::Defender(_)
        | EventPlayer::GroupDefender(_) => Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("the player of this event at its observer"),
        )),
        EventPlayer::Available
        | EventPlayer::ManaActivator { .. }
        | EventPlayer::TurnPlayer
        | EventPlayer::SpellCaster(_)
        | EventPlayer::EntryActor
        | EventPlayer::CaptureOnRead
        | EventPlayer::Requested => {
            let register = scope.emitter.parameter(ValueType::Player);
            scope.event_player = EventPlayer::Read(register);
            Ok(register)
        }
        EventPlayer::GroupAttacked(_) => lower_player(lowering, scope, &ir::PlayerRef::Active),
        EventPlayer::Read(register) | EventPlayer::ManaRecipient(register) => Ok(register),
    }
}

/// The register holding one referenced player.
pub fn lower_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    // A countered spell is no longer on the stack. Its controller is the
    // player who cast it, whom the event of a cast names (rule 608.2h).
    if event_subject_controller(player)
        && matches!(
            scope.event_player,
            EventPlayer::CaptureOnRead | EventPlayer::Requested | EventPlayer::SpellCaster(_)
        )
        && countered(scope)
    {
        return lower_event_subject_player(lowering, scope, &ir::PlayerRef::EventSubject);
    }
    match player {
        ir::PlayerRef::Prior(ir::PriorPlayer::Remembered) => {
            super::player_link::read(lowering, scope, player)
        }
        ir::PlayerRef::AbilityController => Ok(scope.controller()),
        ir::PlayerRef::Affected if let Some(player) = scope.affected_player => Ok(player),
        ir::PlayerRef::AsOf { moment, player: of }
            if matches!(moment.as_ref(), ir::Moment::ThisSpellCast)
                && matches!(
                    of.as_ref(),
                    ir::PlayerRef::ControllerOf(object)
                        if matches!(object.as_ref(), ir::ObjectRef::Target { .. })
                ) =>
        {
            target_controller_before_effects(lowering, scope, of)
        }
        // The other player of an observed attack is the one attacked.
        ir::PlayerRef::EventOtherPlayer
            if matches!(scope.event_player, EventPlayer::Defender(..)) =>
        {
            let EventPlayer::Defender(defender) = scope.event_player else {
                return Err(lowering.refuse("PlayerRef", player, NodeCapability::Lowering));
            };
            let player = defender.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = EventPlayer::Defender(Some(player));
            Ok(player)
        }
        ir::PlayerRef::EventOtherPlayer
            if let EventPlayer::GroupAttacked(attacked) = scope.event_player =>
        {
            let player = attacked.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = EventPlayer::GroupAttacked(Some(player));
            Ok(player)
        }
        // "The player to your right" (rule 103.1).
        ir::PlayerRef::Seat {
            of,
            side: side @ (ir::SeatSide::Left | ir::SeatSide::Right),
        } => {
            let of = lower_player(lowering, scope, of)?;
            Ok(seated(scope, of, matches!(side, ir::SeatSide::Left)))
        }
        // "The next player in that direction". The step is known since the
        // start of the visits.
        ir::PlayerRef::InChosenDirection {
            from: Some(from),
            among: None,
        } if let Some(step) = scope.direction_step => {
            let from = lower_player(lowering, scope, from)?;
            Ok(seated_by(scope, from, step))
        }
        ir::PlayerRef::Acting => scope.acting_player.ok_or_else(|| {
            lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Engine("record of the player who acted"),
            )
        }),
        ir::PlayerRef::Bound(binding) => {
            if let Some((id, member)) = scope.loop_player
                && id == binding.0
            {
                return Ok(member);
            }
            Err(lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Engine("the player of a loop outside its visit"),
            ))
        }
        ir::PlayerRef::GiftedPlayer => scope.gift_recipient.ok_or_else(|| {
            lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Binding("gift recipient"),
            )
        }),
        // The turn supplies this player, even when an opponent controls
        // the resolving ability (rule 102.1).
        ir::PlayerRef::Active => {
            let out = scope.emitter.register(ValueType::Player);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.push(Operation::Query {
                out,
                kind: QueryKind::ActivePlayer,
                inputs: Vec::new(),
            });
            Ok(out)
        }
        // Rule 506.2: the attacking player is the active player. A trigger
        // of a combat event resolves in that turn.
        ir::PlayerRef::AttackingPlayer
            if scope.resolution == super::bindings::Resolution::Triggered =>
        {
            lower_player(lowering, scope, &ir::PlayerRef::Active)
        }
        ir::PlayerRef::DefendingPlayerOf(attacker)
            if matches!(attacker.as_ref(), ir::ObjectRef::Source)
                && let EventPlayer::Defender(defender) = scope.event_player =>
        {
            let player = defender.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = EventPlayer::Defender(Some(player));
            Ok(player)
        }
        ir::PlayerRef::DefendingPlayerOf(attacker) => lowering
            .field("DefendingPlayerOf", |lowering| {
                related_player(lowering, scope, attacker, QueryKind::DefendingPlayer)
            }),
        ir::PlayerRef::EnchantedBy(aura) => lowering.field("EnchantedBy", |lowering| {
            related_player(lowering, scope, aura, QueryKind::AttachedPlayer)
        }),
        // "The chosen player" is the player that this resolution chose, or the
        // player chosen for the source.
        ir::PlayerRef::Chosen if scope.resolution_player.is_some() => scope
            .resolution_player
            .ok_or_else(|| lowering.refuse("PlayerRef", player, NodeCapability::Lowering)),
        ir::PlayerRef::Chosen if lowering.chooses_player => Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("record of a player chosen as an ability resolved"),
        )),
        ir::PlayerRef::Chosen => related_player(
            lowering,
            scope,
            &ir::ObjectRef::Source,
            QueryKind::ChosenPlayer,
        ),
        ir::PlayerRef::EventSubject | ir::PlayerRef::EventOtherPlayer
            if let EventPlayer::GroupDefender(defender) = scope.event_player =>
        {
            let player = defender.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = EventPlayer::GroupDefender(Some(player));
            Ok(player)
        }
        ir::PlayerRef::EventSubject => lower_event_subject_player(lowering, scope, player),
        ir::PlayerRef::Target { slot, .. }
            if let Some(kept) = super::held_target::player(scope, slot.0) =>
        {
            Ok(kept)
        }
        ir::PlayerRef::Target { slot, index } => match scope.bindings.target(slot.0, *index) {
            Some(target) if target.register.value_type == ValueType::Player => Ok(target.register),
            Some(_) => Err(lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Engine("a player read from a target that can be a permanent"),
            )),
            None => Err(lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Engine("one player of a group of targets"),
            )),
        },
        // The query returns a player target unchanged and reads the
        // current controller for a targeted permanent (rules 115.4, 608.2h).
        ir::PlayerRef::PlayerOrControllerOf(recipients)
            if matches!(
                recipients.as_ref(),
                ir::Recipients::Targets(_) | ir::Recipients::Target { .. }
            ) =>
        {
            let target = lowering.field("PlayerOrControllerOf", |lowering| {
                super::objects::lower_single_recipient(lowering, scope, recipients)
            })?;
            Ok(query_player(
                scope,
                QueryKind::TargetController,
                Capability::StateQuery,
                target,
            ))
        }
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)
                && scope.subject_role == super::event_subject::Role::AttachedCombatDealer =>
        {
            // The hit retains the object. Query its
            // controller on resolution, including last known information.
            let subject = *scope
                .subject_reference
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Object));
            Ok(query_player(
                scope,
                QueryKind::Controller,
                Capability::ControllerQuery,
                subject,
            ))
        }
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)
                && scope.attached_payment_player.is_some() =>
        {
            Ok(scope
                .attached_payment_player
                .expect("attached payment player"))
        }
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)
                && matches!(
                    scope.subject_role,
                    super::event_subject::Role::DamageDealer
                        | super::event_subject::Role::TappedOrActivated
                ) =>
        {
            // Both tap and non-tap activation capture the permanent's
            // controller. Grouped damage also captures the amount.
            if scope.event_player == EventPlayer::Unavailable {
                scope.event_player = EventPlayer::Available;
            }
            lower_player(lowering, scope, &ir::PlayerRef::EventSubject)
        }
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)
                && matches!(scope.event_player, EventPlayer::ManaActivator { .. }) =>
        {
            // The activation already locked the player who tapped the
            // land. A live controller query would read it at the wrong time.
            lower_player(lowering, scope, &ir::PlayerRef::EventSubject)
        }
        ir::PlayerRef::ControllerOf(object)
            if scope.entering_source && matches!(object.as_ref(), ir::ObjectRef::EventSubject) =>
        {
            Ok(scope.controller())
        }
        // The observer of a departure stores the controller that the
        // permanent last had, for a frame that names the player by role
        // (rules 603.10a and 608.2h).
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventSubject)
                && scope.observed_permanent
                    == Some(super::event_subject::ObservedPermanent::Departure)
                && matches!(
                    scope.event_player,
                    EventPlayer::Requested | EventPlayer::Read(_)
                ) =>
        {
            lower_player(lowering, scope, &ir::PlayerRef::EventSubject)
        }
        // A forced discard names the controller of its cause explicitly.
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventStackObject)
                && let EventPlayer::DiscardCause(cause) = scope.event_player =>
        {
            let cause = cause.unwrap_or_else(|| scope.emitter.parameter(ValueType::Player));
            scope.event_player = EventPlayer::DiscardCause(Some(cause));
            Ok(cause)
        }
        // The controller of the spell or ability that caused the event is
        // the player of a targeting or activation event.
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::EventStackObject)
                && matches!(
                    scope.event_player,
                    EventPlayer::Requested | EventPlayer::Read(_)
                ) =>
        {
            lower_player(lowering, scope, &ir::PlayerRef::EventSubject)
        }
        ir::PlayerRef::ControllerOf(object) | ir::PlayerRef::OwnerOf(object)
            if visited_player(scope, object).is_some() =>
        {
            let (controller, owner) = visited_player(scope, object).expect("visited object");
            Ok(if matches!(player, ir::PlayerRef::OwnerOf(..)) {
                owner
            } else {
                controller
            })
        }
        // The one source of prevented damage can have left its zone, as a
        // spell does. Its controller is then its last known one (rule
        // 608.2h), which a target query does not give.
        ir::PlayerRef::ControllerOf(object)
            if lowering.replaced_source && is_damage_source(object) =>
        {
            Ok(dealer_controller(lowering, scope))
        }
        ir::PlayerRef::ControllerOf(object)
            if matches!(object.as_ref(), ir::ObjectRef::Affected)
                && scope.affected_item.is_some() =>
        {
            let item = scope.affected_item.expect("affected item");
            Ok(query_player(
                scope,
                QueryKind::Controller,
                Capability::ControllerQuery,
                item,
            ))
        }
        // A static value or a live condition names the permanent that the
        // source is attached to now. The object query is one that a static
        // guard can ask, as a target query is not.
        ir::PlayerRef::ControllerOf(object)
            if (scope.static_value || scope.live_condition)
                && matches!(object.as_ref(), ir::ObjectRef::AttachedTo(attachment)
                    if matches!(attachment.as_ref(), ir::ObjectRef::Source)) =>
        {
            controller_of_live_host(lowering, scope, object)
        }
        ir::PlayerRef::ControllerOf(object) => controller_of(lowering, scope, object),
        ir::PlayerRef::OwnerOf(object) => owner_of(lowering, scope, object),
        // Each player in turn order makes the choice until one does it (rule
        // 101.4). Only the offer itself has a player that this names.
        ir::PlayerRef::FirstWilling(..) => scope.willing.ok_or_else(|| {
            lowering.refuse(
                "PlayerRef",
                player,
                NodeCapability::Engine("the player who accepted an offer in turn order"),
            )
        }),
        // The announcement of a spell records the player who chose its mode.
        ir::PlayerRef::ModeChooser if scope.spell_mode => Ok(mode_chooser(scope)),
        ir::PlayerRef::ModeChooser => Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("the player who chose modes outside a spell mode"),
        )),
        // A set that names one player alone leaves no choice.
        ir::PlayerRef::OneOf(players) if matches!(players.as_ref(), ir::PlayerSet::One(_)) => {
            let ir::PlayerSet::One(member) = players.as_ref() else {
                return Err(lowering.refuse("PlayerRef", player, NodeCapability::Lowering));
            };
            lower_player(lowering, scope, member)
        }
        // The controller names the opponent as an instruction resolves (rule
        // 608.2d). Outside an instruction there is no point to ask.
        ir::PlayerRef::OneOf(players)
            if scope.result.is_some()
                && matches!(
                    players.as_ref(),
                    ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
                ) =>
        {
            super::chosen::one_opponent(lowering, scope, player)
        }
        ir::PlayerRef::Prior(ir::PriorPlayer::WinningBidder)
            if let Some((winner, _)) = scope.winning_bid =>
        {
            Ok(winner)
        }
        ir::PlayerRef::ClashOpponent if let Some(opponent) = scope.clash_opponent => Ok(opponent),
        ir::PlayerRef::Named { index, .. }
            if let Some(&named) = scope.named_players.get(usize::from(*index)) =>
        {
            Ok(named)
        }
        ir::PlayerRef::Performer(..)
        | ir::PlayerRef::EventOtherPlayer
        | ir::PlayerRef::OneOf(..)
        | ir::PlayerRef::Seat { .. }
        | ir::PlayerRef::InChosenDirection { .. }
        | ir::PlayerRef::AttackingPlayer
        | ir::PlayerRef::Holder(..)
        | ir::PlayerRef::Extreme { .. }
        | ir::PlayerRef::Named { .. }
        | ir::PlayerRef::Prior(..)
        | ir::PlayerRef::NotedFor(..)
        | ir::PlayerRef::OtherChosen(..)
        | ir::PlayerRef::Primitive { .. }
        | ir::PlayerRef::WardPayer
        | ir::PlayerRef::Affected
        | ir::PlayerRef::DeclaringPlayer
        | ir::PlayerRef::CasterOf(..)
        | ir::PlayerRef::PlayerOrControllerOf(..)
        | ir::PlayerRef::ClashOpponent
        | ir::PlayerRef::DefendingPlayer
        | ir::PlayerRef::SoleTargetOf(..)
        | ir::PlayerRef::AsOf { .. }
        | ir::PlayerRef::ClashWinner => Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine(missing_player(player)),
        )),
    }
}

/// "That opponent" after a change of control: the controller of a target
/// is read before the first effect of the spell, not where the text reads
/// it. A target that the spell's own effect takes over keeps the player who
/// controlled it.
fn target_controller_before_effects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    let ir::PlayerRef::ControllerOf(object) = player else {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine(missing_player(player)),
        ));
    };
    let target = lowering.field("AsOf", |lowering| {
        super::objects::lower_object(lowering, scope, object)
    })?;
    let out = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push_prelude(Operation::Query {
        out,
        kind: QueryKind::TargetController,
        inputs: vec![target],
    });
    Ok(out)
}

/// The controller of the permanent that the source is attached to now.
fn controller_of_live_host(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    let host = lowering.field("ControllerOf", |lowering| {
        super::attachment::attached_host_object(lowering, scope, object, &ir::ObjectRef::Source)
    })?;
    scope.reads_attached_value |= scope.static_value;
    Ok(query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        host,
    ))
}

/// The controller of the object that `object` names.
fn controller_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    if let Some(subject) = super::references::object(lowering, scope, object) {
        return Ok(query_player(
            scope,
            QueryKind::Controller,
            Capability::ControllerQuery,
            subject?,
        ));
    }
    // The source can leave before the ability resolves. Its controller is
    // then the last one that it had (rules 113.7a and 608.2h).
    if matches!(object, ir::ObjectRef::Source)
        && let Some(source) = scope.source_information_target()
    {
        return Ok(query_player(
            scope,
            QueryKind::TargetController,
            Capability::StateQuery,
            source,
        ));
    }
    // "Enchanted permanent's controller sacrifices a permanent, then that
    // player loses 1 life": the host can be what leaves. The second mention
    // is the player that the first one read (rules 608.2c and 608.2h).
    let of_host = matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(aura)
        if matches!(aura.as_ref(), ir::ObjectRef::Source))
        && scope.emitter.depth() == 0;
    if of_host && let Some(player) = scope.host_controller {
        return Ok(player);
    }
    let object = lowering.field("ControllerOf", |lowering| {
        super::objects::lower_object(lowering, scope, object)
    })?;
    let player = query_player(
        scope,
        QueryKind::TargetController,
        Capability::StateQuery,
        object,
    );
    if of_host {
        scope.host_controller = Some(player);
    }
    Ok(player)
}

/// The owner of the object that `object` names (rule 108.3).
fn owner_of(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    if matches!(object, ir::ObjectRef::EventSubject)
        && let Some(card) = super::event_successor::arrived_card(scope)
    {
        return Ok(query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            card,
        ));
    }
    if matches!(object, ir::ObjectRef::Affected)
        && let Some(item) = scope.affected_item
    {
        return Ok(query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            item,
        ));
    }
    // "That player": the cards that a search found all have the owner of the
    // zones that it looked through.
    if let ir::ObjectRef::Result { result, .. } = object
        && let Some(owner) = scope.searched_owners.get(&result.0).cloned()
    {
        return lower_player(lowering, scope, &owner);
    }
    // Ownership is a property of the source's last-known incarnation,
    // including when the source itself caused a departure trigger. The object
    // of that event is then the source.
    if matches!(object, ir::ObjectRef::Source | ir::ObjectRef::EventSubject)
        && scope.bindings.source_departed()
        && let Some(source) = scope.bindings.source_characteristics(&mut scope.emitter)
    {
        return Ok(query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            source,
        ));
    }
    if let ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment) = object {
        if scope.source_entry || scope.attachment_source_entry {
            return Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("record of the attachment as the source entered"),
            ));
        }
        let host = lowering.field("OwnerOf", |lowering| {
            super::attachment::attached_host_object(lowering, scope, object, attachment)
        })?;
        return Ok(query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            host,
        ));
    }
    if let Some(subject) = super::references::object(lowering, scope, object) {
        return Ok(query_player(
            scope,
            QueryKind::ObjectOwner,
            Capability::OwnerQuery,
            subject?,
        ));
    }
    let object = lowering.field("OwnerOf", |lowering| {
        super::objects::lower_object(lowering, scope, object)
    })?;
    Ok(query_player(
        scope,
        QueryKind::Owner,
        Capability::OwnerQuery,
        object,
    ))
}

/// The step from seat to seat in the direction that this resolution chose. The
/// choice numbers the printed order, left and right.
pub(super) fn direction_step(scope: &mut Scope) -> Option<Register> {
    if scope.direction_step.is_none() {
        let chosen = scope.chosen_direction.take()?;
        super::listed_choice::read(scope, chosen);
        let (one, two) = (scope.emitter.constant(1), scope.emitter.constant(2));
        let twice = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedMultiply {
            out: twice,
            left: chosen,
            right: two,
        });
        let step = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtract {
            out: step,
            left: one,
            right: twice,
        });
        scope.direction_step = Some(step);
    }
    scope.direction_step
}

/// The player next to `of` in seat order: turn order goes to the left.
pub(super) fn seated(scope: &mut Scope, of: Register, left: bool) -> Register {
    let seats = scope.emitter.constant(if left { 1 } else { -1 });
    seated_by(scope, of, seats)
}

/// The player that many seats after `of`.
fn seated_by(scope: &mut Scope, of: Register, seats: Register) -> Register {
    let player = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: player,
        kind: QueryKind::PlayerSeatedAfter,
        inputs: vec![of, seats],
    });
    player
}

/// "An opponent" or "another player" of an instruction that gives something
/// to that player: the controller chooses as the instruction is performed
/// (rule 608.2d). Only an ability or spell on the stack can ask.
pub(super) fn chosen(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    let resolves = match scope.resolution {
        Resolution::Spell | Resolution::Triggered => true,
        Resolution::Activated => lowering.stack_activation || scope.bindings.announces(),
        Resolution::Other => false,
    };
    let controller = scope.controller();
    let domain = if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some((SelectorKind::OpponentChoiceOptions, Vec::new()))
    } else if matches!(
        players,
        ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
    ) {
        Some((SelectorKind::PlayerChoiceOptions, vec![controller]))
    } else if matches!(players, ir::PlayerSet::All) {
        Some((SelectorKind::PlayerChoiceOptions, Vec::new()))
    } else {
        None
    };
    // A described set, such as the players with the lowest life total.
    let described = matches!(
        players,
        ir::PlayerSet::Matching { .. } | ir::PlayerSet::Intersection(..)
    );
    if described && resolves && scope.loop_player.is_none() {
        return super::chosen::ask_among(lowering, scope, ("PlayerRef", player), players);
    }
    let Some((selector, inputs)) = domain.filter(|_| resolves && scope.loop_player.is_none())
    else {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("choice of one player from a set on resolution"),
        ));
    };
    let options = scope.emitter.register(ValueType::DecisionOptionSet);
    let chosen = scope.emitter.register(ValueType::Player);
    let continuation_slot = scope.emitter.continuation();
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope.emitter.push(Operation::Select {
        out: options,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    scope.emitter.push(Operation::Choose {
        out: chosen,
        player: controller,
        options,
        kind: DecisionKind::Player,
        continuation_slot,
        maximum: 1,
    });
    Ok(chosen)
}

/// What the engine does not keep or ask for a player that a text names in
/// one of these ways.
fn missing_player(player: &ir::PlayerRef) -> &'static str {
    match player {
        ir::PlayerRef::Performer(..) => "record of the player who performed a choice",
        ir::PlayerRef::EventOtherPlayer => "second player of the observed event",
        ir::PlayerRef::OneOf(..) => "choice of one player from a set on resolution",
        ir::PlayerRef::Seat { .. } | ir::PlayerRef::InChosenDirection { .. } => {
            "seating order between players"
        }
        ir::PlayerRef::AttackingPlayer => "attacking player of the observed combat",
        ir::PlayerRef::Holder(..) => "selector of the player who holds a designation",
        ir::PlayerRef::Extreme { .. } => "selector of the one player with the most of a number",
        ir::PlayerRef::Named { .. }
        | ir::PlayerRef::Prior(..)
        | ir::PlayerRef::NotedFor(..)
        | ir::PlayerRef::OtherChosen(..) => "memory of a player that an earlier part named",
        ir::PlayerRef::ClashOpponent => "opponent of a clash",
        ir::PlayerRef::ClashWinner => "winner of a clash",
        ir::PlayerRef::CasterOf(..) => "record of the player who cast an object",
        ir::PlayerRef::AsOf { .. } => "player read at an earlier moment",
        ir::PlayerRef::SoleTargetOf(..) => "player that is the sole target of another object",
        ir::PlayerRef::AbilityController
        | ir::PlayerRef::ModeChooser
        | ir::PlayerRef::Acting
        | ir::PlayerRef::Active
        | ir::PlayerRef::Affected
        | ir::PlayerRef::Bound(..)
        | ir::PlayerRef::Chosen
        | ir::PlayerRef::ControllerOf(..)
        | ir::PlayerRef::DeclaringPlayer
        | ir::PlayerRef::DefendingPlayer
        | ir::PlayerRef::DefendingPlayerOf(..)
        | ir::PlayerRef::EnchantedBy(..)
        | ir::PlayerRef::EventSubject
        | ir::PlayerRef::FirstWilling(..)
        | ir::PlayerRef::GiftedPlayer
        | ir::PlayerRef::OwnerOf(..)
        | ir::PlayerRef::PlayerOrControllerOf(..)
        | ir::PlayerRef::Primitive { .. }
        | ir::PlayerRef::Target { .. }
        | ir::PlayerRef::WardPayer => "this player reference",
    }
}

/// The player that a relation of one object names. The object is read as it
/// is, or as it last existed (rule 608.2h).
fn related_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
    kind: QueryKind,
) -> Lowered<Register> {
    let object = super::object_refs::known(lowering, scope, object)?;
    let out = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![object],
    });
    Ok(out)
}

/// Whether an instruction so far counters an object on the stack.
fn countered(scope: &Scope) -> bool {
    scope.emitter.effects().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::CounterStackObject,
                ..
            }
        )
    })
}

/// The player a query of one object returns. Keep the early read for a
/// target that an earlier instruction moves (rule 608.2h).
pub fn query_player(
    scope: &mut Scope,
    kind: QueryKind,
    capability: Capability,
    object: Register,
) -> Register {
    let out = scope.emitter.register(ValueType::Player);
    scope.emitter.require(capability);
    // A spell still on the stack supplies its controller at this instruction.
    // In particular, a payment after token creation must rebuild the payer
    // from the state after creation. An explicit AsOf has its own early read.
    let read_here = matches!(kind, QueryKind::Controller | QueryKind::TargetController)
        && !scope.emitter.departed(object)
        && (scope.emitter.created_effect()
            || (scope.bindings.spell_targets.contains(&object)
                && !scope.countered_spell_targets.contains(&object)
                && !scope.emitter.changes_nothing_yet()));
    if !read_here && scope.bindings.is_target(object) && object.value_type == ValueType::Target {
        scope.emitter.push_prelude(Operation::Query {
            out,
            kind,
            inputs: vec![object],
        });
        return out;
    }
    // An object query can read last known information. Converting its
    // input to a target would discard that reference.
    let object = if read_here || matches!(kind, QueryKind::Controller | QueryKind::ObjectOwner) {
        object
    } else {
        super::objects::as_target(scope, object)
    };
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![object],
    });
    out
}

/// A linked card may be gone, or the same entry ability may have
/// exiled several cards (607.2a, 607.3). The subject is the set of their
/// owners. Each player acts once, even if they own several of the cards.
pub(super) fn linked_owners(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
) -> Option<Lowered<Register>> {
    if let ir::PlayerSet::One(ir::PlayerRef::OwnerOf(object)) = actor
        && let ir::ObjectRef::Query { objects, index: 0 } = object.as_ref()
        && super::objects::cards_exiled_with_source(objects)
        && scope.bindings.source_departed()
        && scope.resolution == Resolution::Triggered
        && scope.extent == super::bindings::Extent::Whole
        && scope.final_step
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
    {
        lowering.exile.read_owner();
        return super::exile_record::read(lowering, scope, objects);
    }
    None
}

/// A player set that names exactly one player.
pub fn lower_single_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    match players {
        ir::PlayerSet::One(player) => {
            lowering.field("One", |lowering| lower_player(lowering, scope, player))
        }
        ir::PlayerSet::Targets(slot) => scope
            .bindings
            .sole_target(slot.0)
            .filter(|target| target.register.value_type == ValueType::Player)
            .map(|target| target.register)
            .ok_or_else(|| {
                lowering.refuse(
                    "PlayerSet",
                    players,
                    NodeCapability::Engine("one action by each player of a group of targets"),
                )
            }),
        ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::All
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. } => Err(several(
            lowering,
            players,
            "several players for this instruction",
        )),
        ir::PlayerSet::DamageRecipients | ir::PlayerSet::DamagedBy(..) => Err(several(
            lowering,
            players,
            "players that an object damaged, for this instruction",
        )),
        ir::PlayerSet::GainedLifeBy(..) => Err(several(
            lowering,
            players,
            "players who gained life, for this instruction",
        )),
        ir::PlayerSet::PlaneAffiliation { .. } | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            Err(several(lowering, players, "plane affiliation of players"))
        }
        ir::PlayerSet::SuggestedIn(..) => Err(several(
            lowering,
            players,
            "players that a choice suggested",
        )),
    }
}

/// The refusal of a set where the instruction takes one player.
fn several(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    gap: &'static str,
) -> super::context::Refused {
    lowering.refuse("PlayerSet", players, NodeCapability::Engine(gap))
}

/// The players an effect is performed for.
pub(super) enum Visited {
    One(Register),
    LegalTarget(Register),
    Each(Membership),
}

impl Visited {
    /// Every player of a set that the caller gives as the order.
    pub(super) const fn gathered() -> Self {
        Self::Each(Membership::AllOf {
            member: None,
            tests: Vec::new(),
        })
    }
}

pub(super) enum Membership {
    /// A conjunction of zero or more filters, tested in one turn-order loop.
    AllOf {
        /// The register that names the member inside the tests that read
        /// what the member has.
        member: Option<Register>,
        tests: Vec<PlayerTest>,
    },
    Union([Register; 2]),
    /// The players among the legal targets of one announced group.
    Targeted {
        targets: Register,
        maximum: u16,
    },
}

pub(super) enum PlayerTest {
    Same(Register),
    Opponent(Register),
    /// The first player declared an attack on the member this turn.
    AttackedThisTurnBy(Register),
    Other(Register),
    /// The member is in this set of players.
    Among(Register),
    /// A printed test of the member, lowered once and placed in the loop.
    Holds {
        reads: Vec<Operation>,
        holds: Register,
        /// The member passes when the printed test is false.
        negated: bool,
    },
}

pub(super) fn visited_players(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Lowered<Visited> {
    match players {
        ir::PlayerSet::One(ir::PlayerRef::Target { slot, index: 0 })
            if let Some((id, set)) = scope.bindings.player_group
                && id == slot.0 =>
        {
            Ok(Visited::LegalTarget(set))
        }
        ir::PlayerSet::Targets(slot)
            if let Some((id, targets, maximum)) = scope.bindings.player_targets
                && id == slot.0 =>
        {
            Ok(Visited::Each(Membership::Targeted { targets, maximum }))
        }
        // Legality is read before the first effect (rule 608.2b).
        ir::PlayerSet::Targets(slot)
            if scope.bindings.player_pair(slot.0) && scope.emitter.reading_initial_state() =>
        {
            let targets = super::targets::legal_targets(scope, 1, 2).1;
            Ok(Visited::Each(Membership::Targeted {
                targets,
                maximum: 2,
            }))
        }
        ir::PlayerSet::Union(sets) if sets.len() == 2 => {
            let members = lowering.each("Union", sets, |lowering, set| {
                lower_single_player(lowering, scope, set)
            })?;
            Ok(Visited::Each(Membership::Union([members[0], members[1]])))
        }
        ir::PlayerSet::Intersection(sets)
            if !sets.is_empty() && sets.len() < vizier_rules::MAXIMUM_OPERATION_DEPTH =>
        {
            let (mut member, mut tests) = (None, Vec::new());
            lowering.each("Intersection", sets, |lowering, set| {
                player_test(lowering, scope, set, &mut member, &mut tests)
            })?;
            Ok(Visited::Each(Membership::AllOf { member, tests }))
        }
        ir::PlayerSet::All
        | ir::PlayerSet::OpponentsOf(..)
        | ir::PlayerSet::OthersThan(..)
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::DamagedBy(..)
        | ir::PlayerSet::GainedLifeBy(..)
        | ir::PlayerSet::Matching { .. } => {
            let (mut member, mut tests) = (None, Vec::new());
            player_test(lowering, scope, players, &mut member, &mut tests)?;
            Ok(Visited::Each(Membership::AllOf { member, tests }))
        }
        ir::PlayerSet::One(..)
        | ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(..)
        | ir::PlayerSet::Union(..)
        | ir::PlayerSet::Targets(..)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::AtAnnouncement(..)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(..)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => {
            lower_single_player(lowering, scope, players).map(Visited::One)
        }
    }
}

/// The players that an earlier instruction of this resolution damaged, or
/// that gained life by it (rule 608.2c).
pub(super) fn affected(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    let read = if let ir::PlayerSet::DamagedBy(result) = players {
        performed::affected_players(scope, result.0, performed::AffectedPlayers::Damaged)
    } else if let ir::PlayerSet::GainedLifeBy(result) = players {
        performed::affected_players(scope, result.0, performed::AffectedPlayers::GainedLife)
    } else {
        None
    };
    read.ok_or_else(|| {
        let gap = if matches!(players, ir::PlayerSet::GainedLifeBy(..)) {
            "players who gained life, for this instruction"
        } else {
            "players that an object damaged, for this instruction"
        };
        lowering.refuse("PlayerSet", players, NodeCapability::Engine(gap))
    })
}

/// The register of one test of `item`, and whether the player passes when it
/// is false.
fn test_of(scope: &mut Scope, test: PlayerTest, item: Register) -> (Register, bool) {
    match test {
        PlayerTest::Same(player) => (compare(scope, QueryKind::SamePlayer, player, item), false),
        PlayerTest::Opponent(player) => (
            compare(scope, QueryKind::PlayersAreOpponents, player, item),
            false,
        ),
        PlayerTest::AttackedThisTurnBy(player) => (
            compare(scope, QueryKind::PlayerAttackedPlayerThisTurn, player, item),
            false,
        ),
        PlayerTest::Other(player) => (compare(scope, QueryKind::SamePlayer, player, item), true),
        PlayerTest::Among(players) => {
            (compare(scope, QueryKind::PlayerInSet, item, players), false)
        }
        PlayerTest::Holds {
            reads,
            holds,
            negated,
        } => {
            for operation in reads {
                scope.emitter.push(operation);
            }
            (holds, negated)
        }
    }
}

/// Open one guard for each test of `item`. The code that follows runs for a
/// player who passes all of them.
fn open_tests(scope: &mut Scope, tests: Vec<PlayerTest>, item: Register) -> Vec<(Register, bool)> {
    let mut guards = Vec::with_capacity(tests.len());
    for test in tests {
        guards.push(test_of(scope, test, item));
        scope.emitter.open_block();
    }
    guards
}

fn close_tests(scope: &mut Scope, guards: Vec<(Register, bool)>) {
    for (condition, exclude) in guards.into_iter().rev() {
        let effect = scope.emitter.close_block();
        let (then_operations, else_operations) = if exclude {
            (Vec::new(), effect)
        } else {
            (effect, Vec::new())
        };
        scope.emitter.push(Operation::If {
            condition,
            then_operations,
            else_operations,
        });
    }
}

/// Refuse the program unless `player` is a member of `players`. A program
/// that completes accepts the player.
pub(super) fn require(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    player: Register,
) -> Lowered<()> {
    let (mut member, mut tests) = (Some(player), Vec::new());
    player_test(lowering, scope, players, &mut member, &mut tests)?;
    for test in tests {
        let (holds, negated) = test_of(scope, test, player);
        scope.emitter.push(super::flow::conditional(
            holds,
            negated,
            Vec::new(),
            vec![Operation::Fail { code: 1 }],
        ));
    }
    Ok(())
}

/// Resolve reference players before entering the loop. "All" adds no test.
fn player_test(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    member: &mut Option<Register>,
    tests: &mut Vec<PlayerTest>,
) -> Lowered<()> {
    if let ir::PlayerSet::All = players {
        return Ok(());
    }
    // A player is in an intersection that holds another when they are in
    // every part of both.
    if let ir::PlayerSet::Intersection(sets) = players
        && !sets.is_empty()
        && sets.len() < vizier_rules::MAXIMUM_OPERATION_DEPTH
    {
        return lowering
            .each("Intersection", sets, |lowering, set| {
                player_test(lowering, scope, set, member, tests)
            })
            .map(|_| ());
    }
    if let ir::PlayerSet::Matching { binding, condition } = players {
        let member = *member.get_or_insert_with(|| scope.emitter.register(ValueType::Player));
        return lowering.field("Matching", |lowering| {
            member_tests(
                lowering,
                scope,
                (binding.0, member),
                (condition.as_ref(), false),
                tests,
            )
        });
    }
    if matches!(
        players,
        ir::PlayerSet::DamagedBy(..) | ir::PlayerSet::GainedLifeBy(..)
    ) {
        tests.push(PlayerTest::Among(affected(lowering, scope, players)?));
        return Ok(());
    }
    let test = if let ir::PlayerSet::OpponentsAttackedBy { attacker, window } = players {
        if !matches!(window, ir::HistoryWindow::ThisTurn) {
            return Err(lowering.refuse(
                "PlayerSet",
                players,
                NodeCapability::Engine("record of the attacked players of this window"),
            ));
        }
        PlayerTest::AttackedThisTurnBy(lowering.field("OpponentsAttackedBy", |lowering| {
            lower_player(lowering, scope, attacker)
        })?)
    } else if let ir::PlayerSet::OpponentsOf(player) = players {
        PlayerTest::Opponent(lowering.field("OpponentsOf", |lowering| {
            lower_player(lowering, scope, player)
        })?)
    } else if let ir::PlayerSet::OthersThan(player) = players {
        PlayerTest::Other(lowering.field("OthersThan", |lowering| {
            lower_player(lowering, scope, player)
        })?)
    } else {
        PlayerTest::Same(lower_single_player(lowering, scope, players)?)
    };
    tests.push(test);
    Ok(())
}

/// The members of `base` who fail the printed test, so that "each player
/// has ..." holds when this set is empty.
pub(super) fn failing_players(
    lowering: &mut Lowering,
    scope: &mut Scope,
    base: &ir::PlayerSet,
    (binding, condition): (u32, &ir::Condition),
) -> Lowered<Visited> {
    let (mut member, mut tests) = (None, Vec::new());
    player_test(lowering, scope, base, &mut member, &mut tests)?;
    let item = *member.get_or_insert_with(|| scope.emitter.register(ValueType::Player));
    lowering.field("Matching", |lowering| {
        member_tests(
            lowering,
            scope,
            (binding, item),
            (condition, true),
            &mut tests,
        )
    })?;
    Ok(Visited::Each(Membership::AllOf { member, tests }))
}

/// "Who ...": the printed test of one member, with the member as the loop
/// player (rule 608.2c). Each conjunct is one guard.
///
/// A resolving loop commits one member's effect before it tests the next
/// one. A comparison with a fixed number reads only what the test names, so
/// an effect on an earlier member cannot move its threshold.
///
/// Work: each test is one pass over what it reads, for each player.
fn member_tests(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (binding, member): (u32, Register),
    (condition, negated): (&ir::Condition, bool),
    tests: &mut Vec<PlayerTest>,
) -> Lowered<()> {
    if let ir::Condition::Not(inner) = condition {
        return lowering.field("Not", |lowering| {
            member_tests(
                lowering,
                scope,
                (binding, member),
                (inner.as_ref(), !negated),
                tests,
            )
        });
    }
    if let ir::Condition::AllOf(parts) = condition
        && !negated
        && !parts.is_empty()
        && parts.len() < vizier_rules::MAXIMUM_OPERATION_DEPTH
    {
        return lowering
            .each("AllOf", parts, |lowering, part| {
                member_tests(lowering, scope, (binding, member), (part, false), tests)
            })
            .map(|_| ());
    }
    // An extra vote may put a player in both sets. The negative comparison
    // asks for a vote outside the controller's choices, never a complement.
    if let ir::Condition::VotedAs {
        player: ir::PlayerRef::Bound(voter),
        other: ir::PlayerRef::AbilityController,
        same,
    } = condition
        && !negated
        && voter.0 == binding
        && let Some(sets) = &mut scope.voter_sets
    {
        let role = vizier_content_magic::completed_vote::Comparison::from_same(*same);
        let players = *sets[usize::from(*same)].get_or_insert_with(|| {
            let value = scope.emitter.parameter(ValueType::PlayerSet);
            let spec = role.capture();
            scope.emitter.capture(spec);
            scope.emitter.push_prelude(Operation::Capture {
                capture_tag: spec.tag,
                value,
            });
            value
        });
        tests.push(PlayerTest::Among(players));
        return Ok(());
    }
    if let ir::Condition::VotedFor {
        player: ir::PlayerRef::Bound(voter),
        option,
    } = condition
        && voter.0 == binding
        && let Some(friends) = scope.friends
        && let Some(friend) = super::friend_or_foe::word(option)
    {
        let test = friends.test(scope, member);
        tests.push(PlayerTest::Holds {
            reads: test.reads,
            holds: test.holds,
            negated: negated == friend,
        });
        return Ok(());
    }
    // An effect on an earlier member could move a computed threshold, so
    // it is read once, before the loop (rule 608.2h). It cannot name the
    // member: that binding is not yet the loop player.
    let fixed = if let ir::Condition::Compare {
        left,
        test: ir::NumberTest::Compare { comparison, value },
    } = condition
        && !scope.emitter.reads_only()
        && !matches!(value, ir::Expr::Constant(_))
    {
        let comparison = super::filter::fixed_comparison(lowering, comparison)?;
        let threshold = lowering.field("test", |lowering| {
            lowering.field("value", |lowering| {
                super::values::lower_int(lowering, scope, value)
            })
        })?;
        Some((left, comparison, threshold))
    } else {
        None
    };
    let computed = matches!(
        condition,
        ir::Condition::Compare { test, .. } if !matches!(
            test,
            ir::NumberTest::Compare {
                value: ir::Expr::Constant(_),
                ..
            }
        )
    );
    if computed && fixed.is_none() && !scope.emitter.reads_only() {
        return Err(lowering.refuse(
            "Condition",
            condition,
            NodeCapability::Engine("player test against a range of computed numbers"),
        ));
    }
    let outer = scope.loop_player.replace((binding, member));
    scope.emitter.open_block();
    let holds = match fixed {
        Some((left, comparison, threshold)) => lowering
            .field("left", |lowering| {
                super::values::lower_int(lowering, scope, left)
            })
            .map(|left| {
                let holds = scope.emitter.register(ValueType::Bool);
                scope.emitter.push(Operation::CompareInt {
                    out: holds,
                    left,
                    right: threshold,
                    comparison,
                });
                holds
            }),
        None => super::flow::lower_condition(lowering, scope, condition),
    };
    let reads = scope.emitter.close_block();
    scope.loop_player = outer;
    let holds = holds?;
    if !reads.iter().all(vizier_rules::choice_prefix::read_only) {
        return Err(lowering.refuse("Condition", condition, NodeCapability::Slot("player test")));
    }
    tests.push(PlayerTest::Holds {
        reads,
        holds,
        negated,
    });
    Ok(())
}

/// A count over a set that holds one named player at most, compared with
/// one: "if you controlled that permanent", "if that player is you". The
/// Boolean says whether the named player is in the other set.
pub(super) fn named_member(
    lowering: &mut Lowering,
    scope: &mut Scope,
    condition: &ir::Condition,
) -> Option<Lowered<Register>> {
    let ir::Condition::Compare {
        left: ir::Expr::CountPlayers(ir::PlayerSet::Intersection(parts)),
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(value),
            },
    } = condition
    else {
        return None;
    };
    if !matches!(
        (comparison, value),
        (ir::Comparison::GreaterOrEqual, 1)
            | (ir::Comparison::Greater | ir::Comparison::NotEqual, 0)
    ) {
        return None;
    }
    let [first, second] = parts.as_slice() else {
        return None;
    };
    let (named, other) = if let ir::PlayerSet::One(named) = first {
        (named, second)
    } else if let ir::PlayerSet::One(named) = second {
        (named, first)
    } else {
        return None;
    };
    let (kind, reference) = if let ir::PlayerSet::One(reference) = other {
        (QueryKind::SamePlayer, reference)
    } else if let ir::PlayerSet::OpponentsOf(reference) = other {
        (QueryKind::PlayersAreOpponents, reference)
    } else {
        return None;
    };
    Some(lowering.field("left", |lowering| {
        lowering.field("CountPlayers", |lowering| {
            let member = lower_player(lowering, scope, named);
            let reference = lower_player(lowering, scope, reference);
            Ok(compare(scope, kind, reference?, member?))
        })
    }))
}

/// Drawing and life changes use turn order. Damage and counter proposals
/// for one instruction resolve as a single batch (rules 101.4 and 608.2h).
#[derive(Clone, Copy)]
pub enum Timing {
    TurnOrder,
    Simultaneous,
}

/// Visit the players in turn order (rule 101.4), after computing any
/// shared amount (rule 608.2h). Opponent checks use the chosen reference
/// player and the current member of the set.
pub(super) fn each_player<T>(
    scope: &mut Scope,
    visited: Visited,
    timing: Timing,
    emit: impl FnOnce(&mut Scope, Register) -> T,
) -> T {
    each_player_with_order(scope, visited, timing, None, emit)
}

/// Reuse a turn-order selection already evaluated before a proposal batch.
pub(super) fn each_player_with_order<T>(
    scope: &mut Scope,
    visited: Visited,
    timing: Timing,
    order: Option<Register>,
    emit: impl FnOnce(&mut Scope, Register) -> T,
) -> T {
    let membership = match visited {
        Visited::One(player) => return emit(scope, player),
        Visited::LegalTarget(collection) => {
            // One player announced after a group. Only this instruction
            // is skipped if the player is no longer a legal target.
            let item = scope.emitter.register(ValueType::Target);
            let player = scope.emitter.register(ValueType::Player);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.open_block();
            scope.emitter.push(Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs: vec![item],
            });
            let result = emit(scope, player);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
            return result;
        }
        Visited::Each(membership) => membership,
    };
    let set = order.unwrap_or_else(|| turn_order(scope));
    let member = if let Membership::AllOf { member, .. } = &membership {
        *member
    } else {
        None
    };
    let item = member.unwrap_or_else(|| scope.emitter.register(ValueType::Player));
    scope.emitter.open_block();
    let result;
    match membership {
        Membership::AllOf { tests, .. } => {
            let guards = open_tests(scope, tests, item);
            result = emit(scope, item);
            close_tests(scope, guards);
        }
        // Each player looks for itself among the targets, so the effects keep
        // turn order (rule 101.4). Work: players times targets.
        Membership::Targeted { targets, maximum } => {
            let target = scope.emitter.register(ValueType::Target);
            let chosen = scope.emitter.register(ValueType::Player);
            scope.emitter.require(Capability::StateQuery);
            scope.emitter.open_block();
            scope.emitter.push(Operation::Query {
                out: chosen,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            });
            let same = compare(scope, QueryKind::SamePlayer, chosen, item);
            scope.emitter.open_block();
            result = emit(scope, item);
            let then_operations = scope.emitter.close_block();
            scope.emitter.push(Operation::If {
                condition: same,
                then_operations,
                else_operations: Vec::new(),
            });
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection: targets,
                item: target,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
        Membership::Union([left, right]) => {
            // Apply the effect only once if both references name the same
            // player. The enclosing turn order controls the draw order (121.2c).
            let condition = compare(scope, QueryKind::SamePlayer, left, item);
            scope.emitter.open_block();
            result = emit(scope, item);
            let effect = scope.emitter.close_block();
            scope.emitter.open_block();
            let other = compare(scope, QueryKind::SamePlayer, right, item);
            scope.emitter.push(Operation::If {
                condition: other,
                then_operations: effect.clone(),
                else_operations: Vec::new(),
            });
            let else_operations = scope.emitter.close_block();
            scope.emitter.push(Operation::If {
                condition,
                then_operations: effect,
                else_operations,
            });
        }
    }
    let operations = scope.emitter.close_block();
    let each = Operation::ForEach {
        collection: set,
        item,
        maximum: MAXIMUM_BOUNDED_ITEMS,
        authority: IterationAuthority::FiniteCollection,
        operations,
    };
    scope.emitter.push(match timing {
        Timing::TurnOrder => each,
        Timing::Simultaneous => Operation::Simultaneous {
            maximum: MAXIMUM_BOUNDED_ITEMS,
            operations: vec![each],
        },
    });
    result
}

/// Rule 102.1. Priority and the identity of the active player are
/// independent, even for a spell cast in an opponent's main phase.
pub(super) fn is_active(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    let subject = lower_player(lowering, scope, player)?;
    let active = lower_player(lowering, scope, &ir::PlayerRef::Active)?;
    Ok(compare(scope, QueryKind::SamePlayer, subject, active))
}

/// Whether two references name one player.
pub(super) fn is_same(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    other: &ir::PlayerRef,
) -> Lowered<Register> {
    let player = lower_player(lowering, scope, player)?;
    let other = lower_player(lowering, scope, other)?;
    Ok(compare(scope, QueryKind::SamePlayer, player, other))
}

fn compare(scope: &mut Scope, kind: QueryKind, player: Register, item: Register) -> Register {
    let out = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![player, item],
    });
    out
}

/// Select all players whose own receipt records a declined payment.
/// All players, in the same order used to resolve effects on each player.
pub(super) fn turn_order(scope: &mut Scope) -> Register {
    let set = scope.emitter.register(ValueType::PlayerSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: set,
        selector: SelectorKind::PlayersInTurnOrder,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    set
}

/// Every player of the game, also one who has left.
pub(super) fn of_the_game(scope: &mut Scope) -> Register {
    let set = scope.emitter.register(ValueType::PlayerSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: set,
        selector: SelectorKind::PlayersOfTheGame,
        inputs: Vec::new(),
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    set
}

/// Whether the test of a player reads only what happened this turn.
pub(super) fn reads_history(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::Compare {
            left: ir::Expr::EventHistory { .. },
            ..
        }
    )
}

/// Whether a set names players only by what they did, or what was done to
/// them, this turn. Such a set keeps a player who has left the game (rule
/// 800.4i). "Opponents" beside such a test narrows it and reads nothing that
/// a departure takes away.
pub(super) fn remembers_the_departed(players: &ir::PlayerSet) -> bool {
    let history = |set: &ir::PlayerSet| {
        matches!(set, ir::PlayerSet::OpponentsAttackedBy { .. })
            || matches!(
                set,
                ir::PlayerSet::Matching { condition, .. } if reads_history(condition)
            )
    };
    let ir::PlayerSet::Intersection(sets) = players else {
        return history(players);
    };
    sets.iter().any(history)
        && sets
            .iter()
            .all(|set| history(set) || matches!(set, ir::PlayerSet::OpponentsOf(..)))
}

/// Select at most one player, only when the greatest number is unique.
pub(super) fn unique_greatest_life(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
) -> Lowered<Register> {
    if let ir::PlayerRef::Extreme {
        players,
        number,
        highest,
    } = player
        && matches!(players.as_ref(), ir::PlayerSet::All)
        && matches!(number, ir::PlayerNumber::Life)
        && *highest
    {
        let players = turn_order(scope);
        let leaders = scope.emitter.register(ValueType::PlayerSet);
        scope.emitter.push(Operation::Select {
            out: leaders,
            selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
            inputs: vec![players],
            maximum: 1,
        });
        return Ok(leaders);
    }
    if let Some(leader) = super::player_extreme::leader(lowering, scope, player) {
        return leader;
    }
    Err(lowering.refuse(
        "PlayerRef",
        player,
        NodeCapability::Engine("selector of the one player with the most of a number"),
    ))
}

#[test]
fn acting_player_is_local_to_the_current_life_change() {
    use super::operation::lower_operation;
    let mut scope = Scope::default();
    let mut lowering = Lowering::default();
    let amount = ir::Expr::Divide {
        numerator: Box::new(ir::Expr::PlayerNumber {
            player: ir::PlayerRef::Acting,
            number: ir::PlayerNumber::Life,
        }),
        denominator: Box::new(ir::Expr::Constant(3)),
        rounding: ir::Rounding::Up,
    };
    let loss = ir::Operation::LoseLife {
        players: ir::PlayerSet::All,
        amount,
    };
    lower_operation(&mut lowering, &mut scope, &loss).unwrap();
    assert!(scope.acting_player.is_none());
    assert!(lower_player(&mut lowering, &mut scope, &ir::PlayerRef::Acting).is_err());
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    let [
        Operation::Select {
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        },
        Operation::ForEach {
            item, operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("{program:?}")
    };
    assert!(matches!(operations.first(), Some(Operation::Query {
        kind: QueryKind::PlayerLifeTotal, inputs, ..
    }) if inputs.as_slice() == [*item]));
    assert!(matches!(operations.last(), Some(Operation::ProposeEvent {
        kind: vizier_rules::ProposalKind::LifeChange, inputs,
    }) if inputs.first() == Some(item)));
}

/// The controller and the owner of the visited object of a loop, if `object`
/// names it.
fn is_damage_source(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::Damage(ir::DamageSubject::Source))
}

/// The controller of the source of prevented damage, as the body receives it.
fn dealer_controller(lowering: &mut Lowering, scope: &mut Scope) -> Register {
    let source = super::receipt_value::dealer(lowering, scope);
    query_player(
        scope,
        QueryKind::Controller,
        Capability::ControllerQuery,
        source,
    )
}

fn mode_chooser(scope: &mut Scope) -> Register {
    let out = scope.emitter.register(ValueType::Player);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push_prelude(Operation::Query {
        out,
        kind: QueryKind::ModeChooser,
        inputs: vec![],
    });
    out
}

fn visited_player(scope: &Scope, object: &ir::ObjectRef) -> Option<(Register, Register)> {
    let ir::ObjectRef::Bound(id) = object else {
        return None;
    };
    scope
        .visited_players
        .and_then(|(binding, controller, owner)| (binding == id.0).then_some((controller, owner)))
}
