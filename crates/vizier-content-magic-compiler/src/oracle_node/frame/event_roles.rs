//! Each input of a trigger body has one role (CR 603.2, 608.2h).
//!
//! The engine reads the stored values of an event in order by type, and gives
//! a player or object parameter with no stored value the controller or the
//! source (rules 109.5 and 113.7a). That binds a body of event values, "you",
//! targets and definitions. A body that also reads its source as an object
//! names each event value by role, since the source could take the event's
//! object. The work is bounded by the program, not by the game.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::{EventRole, event_parameter, stored_event_values, tag_event_parameter};
use vizier_rules::{ActionKind, Operation, Register, ValueType};

use super::{Frame, Lowered, Lowering, NodeBody, NodeCapability, TYPE, bind_controller};
use crate::oracle_node::bindings::{EventAmount, EventPlayer, Scope};
use crate::oracle_node::event_subject::ObservedPermanent;
use crate::oracle_node::trigger::NodeTrigger;

/// What the frame bound for the event of one body.
#[derive(Clone, Copy)]
pub(super) struct Bound {
    player: EventPlayer,
    cancellable_payer: Option<Register>,
    object: Option<Register>,
    observed: Option<ObservedPermanent>,
    /// The spell of a cast trigger, if the body reads it.
    cast: Option<Register>,
    /// The card that the event moved, if the body reads it.
    card: Option<Register>,
    /// The spell or ability that chose the target, which the observer stores
    /// as the event's object.
    targeting_stack: Option<Register>,
    amount: Option<Register>,
    /// The one source of prevented damage, if the body reads it.
    dealer: Option<Register>,
    /// The object that would have received prevented damage, if the body
    /// reads it.
    replaced_object: Option<Register>,
    /// The announced target that a prevention body names.
    rider_target: Option<Register>,
    source_object: Option<Register>,
    source_information: Option<Register>,
    controller: Option<Register>,
    /// The object, the player and the number that the creator of a created
    /// ability kept.
    held: [Option<Register>; 3],
    /// The event stores its amount only for a program that names it.
    counted_amount: bool,
    /// The event of an entry actor stores only that player.
    stores_no_object: bool,
    /// The event stores its player only for a program that names it.
    requested_player: bool,
}

impl Bound {
    pub(super) fn read(scope: &Scope, frame: Frame) -> Self {
        Self {
            player: scope.event_player,
            cancellable_payer: scope.cancellable_payer,
            object: scope.observed_object,
            observed: scope.observed_permanent,
            // A copy of the observed spell reads it too. A cast trigger of
            // the source reads it as the source.
            cast: scope.cast_spell.or_else(|| {
                scope
                    .observed_stack_object
                    .filter(|spell| scope.bindings.bound_source_object() != Some(*spell))
            }),
            card: scope.event_card.parameter(),
            targeting_stack: scope.targeting_stack,
            dealer: scope.dealer,
            replaced_object: scope.replaced_object,
            rider_target: scope.rider_target,
            amount: match scope.damage_amount {
                EventAmount::Read(amount) | EventAmount::PlayerCount(amount) => Some(amount),
                EventAmount::Prevented { read, .. } => read,
                EventAmount::Unavailable
                | EventAmount::Available
                | EventAmount::Counted
                | EventAmount::SeveralPlayers
                | EventAmount::Unstored(_) => None,
            }
            .or(scope.clash_outcome.as_ref().and_then(|clash| clash.amount)),
            source_object: scope.bindings.bound_source_object(),
            source_information: scope.bindings.bound_information_target(),
            controller: scope.bindings.bound_controller(),
            held: [scope.held_object, scope.held_player, scope.kept_number],
            counted_amount: matches!(
                frame,
                Frame::Triggered {
                    damage_amount: EventAmount::Counted | EventAmount::Prevented { .. },
                    ..
                } | Frame::Triggered {
                    clash_outcome: true,
                    ..
                }
            ),
            stores_no_object: matches!(
                frame,
                Frame::Triggered {
                    event_player: EventPlayer::EntryActor,
                    ..
                }
            ),
            requested_player: matches!(
                frame,
                Frame::Triggered {
                    event_player: EventPlayer::Requested,
                    ..
                }
            ),
        }
    }
}

/// Bind the values that the body read of its event and of its creator.
pub(super) fn finish(
    lowering: &mut Lowering,
    program: &ir::Program,
    (bound, spell): (Bound, bool),
    body: &mut NodeBody,
) -> Lowered<()> {
    finish_event(lowering, program, (bound, spell), body)?;
    if bound.held.iter().all(Option::is_none) {
        return Ok(());
    }
    // A body that names one value by role names each of them so.
    let inputs = body.program.parameters.clone();
    for parameter in inputs {
        match classify(body, &bound, parameter) {
            Some(Input::Event(role)) => {
                tag_event_parameter(&mut body.program, role, parameter);
            }
            Some(Input::Own | Input::SourceObject) => {}
            Some(Input::Stored) | None => {
                let gap = NodeCapability::Engine("a kept value beside this input of a program");
                return Err(lowering.refuse("Program", program, gap));
            }
        }
    }
    for (role, kept) in EventRole::KEPT.into_iter().zip(bound.held) {
        if let Some(kept) = kept {
            tag_event_parameter(&mut body.program, role, kept);
        }
    }
    Ok(())
}

/// Bind the event values that the body read. Each input of such a body needs
/// one role that the engine can bind.
fn finish_event(
    lowering: &mut Lowering,
    program: &ir::Program,
    (bound, spell): (Bound, bool),
    body: &mut NodeBody,
) -> Lowered<()> {
    body.event_spell = bound.cast;
    // The body runs for the ability without its targets. A spell does so;
    // the body of a triggered ability with targets would ask for them again.
    let names_target = body
        .effect_body
        .as_ref()
        .is_some_and(|rider| rider.rider_target.is_some());
    if body.effect_body.is_some() && !body.targets.is_empty() && !names_target && !spell {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("no prevention body of an ability with targets"),
        ));
    }
    // The values of a prevention are its amount and the source. Every other
    // object input is the ability's source.
    let prevention = [
        (EventRole::Dealer, bound.dealer),
        (EventRole::Object, bound.replaced_object),
    ];
    if let Some((role, object)) = prevention
        .into_iter()
        .find_map(|(role, object)| Some((role, object?)))
    {
        tag_event_parameter(&mut body.program, role, object);
        if let Some(amount) = bound.amount {
            tag_event_parameter(&mut body.program, EventRole::Amount, amount);
        }
        return Ok(());
    }
    // The step stores player and host together. Its sacrifice reads the
    // captured object directly without allocating an announced target.
    if bound.observed == Some(ObservedPermanent::StepHost)
        && let (Some(host), EventPlayer::Read(player)) = (bound.object, bound.player)
        && body.payment.as_ref().is_some_and(|payment| {
            payment.payer == crate::TriggerPlayer::ActivePlayer
                && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
        })
        && crate::oracle_node::flow::payment::step_host_sacrifice(&body.program, player, host)
    {
        body.observed_permanent = bound.observed;
        body.uses_attached_object = true;
        body.event_player = Some(player);
        return Ok(());
    }
    let observed = bound.object.is_some();
    // The creator of a reflexive trigger reads this to capture the object.
    if observed && bound.observed == Some(ObservedPermanent::Inherited) {
        body.observed_permanent = bound.observed;
    }
    // An entry or a departure stores its object, and a player only when the
    // program names it by role.
    if observed
        && !bound.requested_player
        && matches!(
            bound.observed,
            Some(ObservedPermanent::Arrival | ObservedPermanent::Departure)
        )
        && matches!(bound.player, EventPlayer::Read(_))
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Engine("the player of an entry or a departure that no role names"),
        ));
    }
    if observed {
        crate::oracle_node::event_subject::bind_observed_permanent(
            lowering,
            program,
            body,
            bound.observed,
        )?;
    }
    let player_read = finish_event_player(
        lowering,
        program,
        bound.player,
        bound.cancellable_payer,
        body,
    )?;
    // A cast trigger stores its spell. The source that the body also reads as
    // an object would take it by order, so the spell is named by its role.
    // A source that tag 0 already marks keeps the program as it is.
    let cast_beside_source = bound.cast.is_some()
        && bound.source_object.is_some_and(|source| {
            !body.program.operations.iter().any(|operation| {
                matches!(operation, Operation::Capture { capture_tag: 0, value } if *value == source)
            })
        });
    let counted = bound.counted_amount && bound.amount.is_some();
    if !(observed || player_read || cast_beside_source || counted) {
        return Ok(());
    }
    // A created ability cannot take a captured "you", so such a creator
    // names its values by role instead.
    if !player_read && !creates_reflexive(body) && reads_you_beside_stored_player(&bound, body) {
        bind_controller(lowering, body)?;
    }
    let capability = if player_read {
        "event player"
    } else if observed {
        "observed permanent"
    } else {
        "cast spell beside the source"
    };
    bind(lowering, program, &bound, capability, body)
}

/// Name the event player of a body. The answer says whether the body read
/// it through a parameter, whose role the caller then checks.
fn finish_event_player(
    lowering: &mut Lowering,
    program: &ir::Program,
    event_player: EventPlayer,
    cancellable_payer: Option<vizier_rules::Register>,
    body: &mut NodeBody,
) -> Lowered<bool> {
    match event_player {
        EventPlayer::ManaRecipient(player) => {
            body.event_player = Some(player);
        }
        EventPlayer::SpellCaster(crate::ResolutionPaymentOutcome::Declined)
            if body.payment.as_ref().is_some_and(|payment| {
                payment.payer == crate::TriggerPlayer::SubjectController
            }) =>
        {
            bind_controller(lowering, body)?;
        }
        EventPlayer::Unavailable
        | EventPlayer::SpellCaster(_)
        | EventPlayer::DiscardCause(None)
        | EventPlayer::CaptureOnRead
        | EventPlayer::Requested
        | EventPlayer::EntryActor
        | EventPlayer::Defender(None)
        | EventPlayer::GroupDefender(None)
        | EventPlayer::GroupAttacked(None) => {}
        EventPlayer::Available | EventPlayer::TurnPlayer | EventPlayer::ManaActivator { .. } => {
            bind_controller(lowering, body)?;
        }
        EventPlayer::Read(player)
        | EventPlayer::DiscardCause(Some(player))
        | EventPlayer::Defender(Some(player))
        | EventPlayer::GroupDefender(Some(player))
        | EventPlayer::GroupAttacked(Some(player)) => {
            if body.observed_permanent == Some(ObservedPermanent::StepHost)
                && body.payment.as_ref().is_some_and(|payment| {
                    payment.payer == crate::TriggerPlayer::ActivePlayer
                        && payment.effect_on == crate::ResolutionPaymentOutcome::Declined
                })
                && crate::oracle_node::flow::payment::step_host_damage_and_tap(&body.program)
            {
                body.event_player = Some(player);
                return Ok(false);
            }
            // These two owners keep a resolution object choice beside the
            // event player.
            let selection = (vizier_content_magic::public_object_selection::decode(&body.program)
                .is_some()
                && body.program.parameters.get(1) == Some(&player))
                || (crate::oracle_node::flow::payment::entry_counter_amount(&body.program)
                    .is_some()
                    && body.program.parameters.first() == Some(&player)
                    && body.object_choice.as_deref()
                        == Some(&crate::compiler_land_counter_choice::resolution_object_choice())
                    && body.targets.is_empty());
            // Only the schedule owner can bind this payer. Its ability
            // parameter names the registration, not a second player.
            let cancellable = cancellable_payer == Some(player)
                && body.scheduled.is_some()
                && body.program.parameters.iter().all(|parameter| {
                    *parameter == player || parameter.value_type == vizier_rules::ValueType::Ability
                })
                && body.program.captures.is_empty();
            // A reflexive trigger reads only what this program captured for
            // it, and a payment by "you" resumes this program with the same
            // values (rule 603.12).
            let reflexive = creates_reflexive(body);
            let created = schedules_created_set(body);
            // These parts read the parameters again.
            if (body.object_choice.is_some() && !selection)
                || body.payment.as_ref().is_some_and(|payment| {
                    payment.payer != crate::TriggerPlayer::SubjectController
                        && !(payment.payer == crate::TriggerPlayer::AbilityController
                            && (!reflexive
                                || (body.payment_alternate.is_none()
                                    && body.payment_branches.is_none())))
                        && !(payment.payer == crate::TriggerPlayer::ActivePlayer
                            && body.payment_alternate.is_some())
                })
                || (body.scheduled.is_some() && !cancellable && !reflexive && !created)
            {
                return Err(lowering.refuse(
                    "Program",
                    program,
                    NodeCapability::Engine(
                        "a payment, choice or schedule beside the player of the event",
                    ),
                ));
            }
            body.event_player = Some(player);
            // A created ability cannot take a captured "you", so this
            // program names the player of the event by role instead.
            if !reflexive && !created {
                bind_controller(lowering, body)?;
            }
            // The engine knows a selection by its exact program, so it has
            // no roles to add.
            return Ok(!selection);
        }
    }
    Ok(false)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    /// A value of the event.
    Event(EventRole),
    /// The source as an object, which the event's object could displace.
    SourceObject,
    /// Bound alike with and without roles.
    Own,
    /// A flag or a count that the event stores after its values.
    Stored,
}

/// The schedule consumes only the resolved creation's identity set. No
/// event player or controller capture is forwarded to the delayed program.
pub(super) fn schedules_created_set(body: &NodeBody) -> bool {
    body.scheduled
        .as_ref()
        .is_some_and(|part| part.role == super::super::group::PartRole::Scheduled)
        && ends_with_created_schedule(&body.program.operations)
}

/// One creation of copies for a set of attacked players, and then only its
/// schedule. An offer to create can make no token, so the schedule can depend
/// on a test of the created set.
fn ends_with_created_schedule(operations: &[Operation]) -> bool {
    let Some((Operation::Return, steps)) = operations.split_last() else {
        return false;
    };
    let creation = steps.iter().enumerate().rev().find_map(|(at, step)| {
        if let Operation::ProposeEventWithResult {
            kind: vizier_rules::ProposalKind::CreateTokenCopy,
            out,
            inputs,
        } = step
        {
            Some((*out, inputs, &steps[at + 1..]))
        } else {
            None
        }
    });
    let Some((made, inputs, after)) = creation else {
        return false;
    };
    let schedule = if let Some((
        Operation::If {
            then_operations,
            else_operations,
            ..
        },
        tests,
    )) = after.split_last()
        && else_operations.is_empty()
        && tests.iter().all(|test| {
            matches!(
                test,
                Operation::Query { .. } | Operation::ConstInt { .. } | Operation::CompareInt { .. }
            )
        }) {
        then_operations.as_slice()
    } else {
        after
    };
    inputs
        .last()
        .is_some_and(|input| input.value_type == ValueType::PlayerSet)
        && matches!(
            schedule,
            [
                Operation::Capture {
                    capture_tag: vizier_rules::CREATED_OBJECTS_CAPTURE,
                    value,
                },
                Operation::ConstScheduleBoundary { .. },
                Operation::ApplyAction {
                    kind: ActionKind::ScheduleProgram,
                    ..
                },
            ] if *value == made
        )
}

/// Whether the body creates a reflexive trigger (rule 603.12).
pub(super) fn creates_reflexive(body: &NodeBody) -> bool {
    body.scheduled.as_ref().is_some_and(|part| {
        part.role
            == super::super::group::PartRole::CreatedWatch(
                vizier_content_magic::REFLEXIVE_LINK_ROLE,
            )
    })
}

/// Whether the body reads "you" and the event of the observed permanent also
/// stores a player. A watched tap stores the tapping player, and a hit its
/// recipient; neither need be "you". A body with targets binds "you" for a
/// host by its own rule.
fn reads_you_beside_stored_player(inputs: &Bound, body: &NodeBody) -> bool {
    let stored_player = match inputs.observed {
        Some(ObservedPermanent::Tapped | ObservedPermanent::ManaSource) => true,
        Some(ObservedPermanent::Host | ObservedPermanent::DealingHost) => body.targets.is_empty(),
        Some(
            ObservedPermanent::Arrival
            | ObservedPermanent::StepHost
            | ObservedPermanent::Other
            | ObservedPermanent::Departure
            | ObservedPermanent::DamagedHost
            | ObservedPermanent::CombatDealer
            | ObservedPermanent::DamagedPermanent
            | ObservedPermanent::DealingPermanent
            | ObservedPermanent::DealingSource
            | ObservedPermanent::DealingPair
            | ObservedPermanent::DamagedCounterpart
            | ObservedPermanent::Inherited,
        )
        | None => false,
    };
    stored_player
        && body
            .program
            .parameters
            .iter()
            .any(|parameter| parameter.value_type == ValueType::Player)
}

/// Refuse a body with an input that has no role, and name the event values of
/// a body whose ordinary binding could give one to another input.
fn bind(
    lowering: &mut Lowering,
    program: &ir::Program,
    inputs: &Bound,
    capability: &'static str,
    body: &mut NodeBody,
) -> Lowered<()> {
    let classified = body
        .program
        .parameters
        .iter()
        .map(|parameter| classify(body, inputs, *parameter).map(|input| (*parameter, input)))
        .collect::<Option<Vec<_>>>();
    let refused = |lowering: &mut Lowering| {
        let gap = if capability == "observed permanent" {
            NodeCapability::Engine(
                "the permanent of the event beside the other inputs of a program",
            )
        } else {
            NodeCapability::Binding(capability)
        };
        lowering.refuse("Program", program, gap)
    };
    let Some(classified) = classified else {
        return Err(refused(lowering));
    };
    if exports_player(&body.program) {
        return Err(refused(lowering));
    }
    // Some events also store an object or a player only for a program that
    // names it.
    let requested = (inputs.object.is_some()
        && inputs.observed.is_some_and(ObservedPermanent::is_watched))
        || (inputs.requested_player && body.event_player.is_some());
    // A combat hit stores its dealer by order only for a body that takes the
    // dealer, or the dealer and the damage, and nothing else.
    // A program with captures of its own names the dealer too.
    let beside_dealer = inputs.observed == Some(ObservedPermanent::CombatDealer)
        && inputs.object.is_some()
        && (!body.program.captures.is_empty()
            || !classified.iter().all(|(_, input)| {
                matches!(input, Input::Event(EventRole::Object | EventRole::Amount))
            }));
    // The card that the event moved says nothing of the player who
    // controlled it, so a body that reads both names each by role.
    let card_beside_player = inputs.card.is_some() && body.event_player.is_some();
    let by_role = !inputs.stores_no_object
        && (requested
            || (inputs.counted_amount && inputs.amount.is_some())
            || (schedules_created_set(body) && body.event_player.is_some())
            || card_beside_player
            || beside_dealer
            || (creates_reflexive(body)
                && (body.event_player.is_some()
                    || (inputs.object.is_some() && reads_you_beside_stored_player(inputs, body))))
            // The observer of a tap for mana stores the player before the
            // permanent, so a body that reads the permanent names it.
            || (inputs.observed == Some(ObservedPermanent::ManaSource)
                && inputs.object.is_some())
            || classified
                .iter()
                .any(|(_, input)| *input == Input::SourceObject));
    if !by_role {
        return Ok(());
    }
    let named = classified
        .iter()
        .filter_map(|(parameter, input)| {
            if let Input::Event(role) = input {
                Some((*role, *parameter))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    // A second program or a mode would read the parameters again.
    if named.is_empty()
        || classified.iter().any(|(_, input)| *input == Input::Stored)
        || body.modes.is_some()
        || body.payment_alternate.is_some()
        || body.payment_branches.is_some()
    {
        return Err(refused(lowering));
    }
    for (role, parameter) in named {
        tag_event_parameter(&mut body.program, role, parameter);
    }
    Ok(())
}

/// Whether an object parameter could take a stored object by its position.
fn takes_another_object(program: &vizier_rules::Program) -> bool {
    let event = event_parameter(program, EventRole::Object);
    program
        .parameters
        .iter()
        .any(|parameter| parameter.value_type == ValueType::Object && Some(*parameter) != event)
}

/// A replacement, a schedule or a delayed trigger receives every capture of
/// its creator, and the engine cannot export a player such as "you".
pub(super) fn exports_player(program: &vizier_rules::Program) -> bool {
    program
        .captures
        .iter()
        .any(|capture| capture.value_type == ValueType::Player)
        && program.operations.iter().any(|operation| {
            // A replaced draw of a named player keeps no capture.
            !matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateReplacementEffect,
                    inputs,
                    ..
                } if inputs.len() > 2
            ) && matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::CreateReplacementEffect
                        | ActionKind::ScheduleProgram
                        | ActionKind::ProgramForObjectControllerSchedule
                        | ActionKind::ScheduleCancellableProgram
                        | ActionKind::CreateDelayedTriggeredAbility,
                    ..
                }
            )
        })
}

fn classify(body: &NodeBody, inputs: &Bound, parameter: Register) -> Option<Input> {
    let is = |register: Option<Register>| register == Some(parameter);
    if inputs.held.contains(&Some(parameter)) {
        return Some(Input::Own);
    }
    if is(body.event_player) {
        return Some(Input::Event(EventRole::Player));
    }
    if is(inputs.object) && parameter.value_type == ValueType::Object {
        let dealer = inputs.observed.is_some_and(ObservedPermanent::names_dealer);
        return Some(Input::Event(if dealer {
            EventRole::Dealer
        } else {
            EventRole::Object
        }));
    }
    if (is(inputs.cast) || is(inputs.card) || is(inputs.targeting_stack))
        && parameter.value_type == ValueType::Object
    {
        return Some(Input::Event(EventRole::Object));
    }
    if is(inputs.amount) {
        return Some(Input::Event(EventRole::Amount));
    }
    // The record of the prevention stores it after the values of the event.
    if is(inputs.rider_target) {
        return Some(Input::Own);
    }
    let validated = || vizier_rules::is_validated_target(&body.program, parameter);
    if matches!(
        parameter.value_type,
        ValueType::Definition | ValueType::Ability
    ) {
        Some(Input::Own)
    } else if parameter.value_type == ValueType::Player {
        (is(inputs.controller)
            || is(vizier_content_magic::trigger_controller_parameter(
                &body.program,
            ))
            || validated())
        .then_some(Input::Own)
    } else if parameter.value_type == ValueType::Object {
        if is(inputs.source_object) {
            Some(Input::SourceObject)
        } else {
            // The sacrifice of an attached permanent reads the host that
            // the step observed.
            (body.observed_permanent == Some(ObservedPermanent::StepHost)
                && body.controller_sacrifice.is_some())
            .then_some(Input::Own)
        }
    } else if parameter.value_type == ValueType::Target {
        (validated() || (is(inputs.source_information) && !body.uses_attached_object))
            .then_some(Input::Own)
    } else if parameter.value_type == ValueType::Int {
        (body.turn_start_untapped_lands == Some(parameter) || body.payment_alternate.is_some())
            .then_some(Input::Stored)
    } else {
        None
    }
}

/// "Whenever one or more cards are ...": the grouped collector stores the
/// number of the matching changes. A trigger that limits its uses and looks
/// at departures is collected apart and stores no number.
fn counts_members(trigger: &NodeTrigger, limited: bool) -> bool {
    let spec = &trigger.spec;
    trigger.alternatives.is_empty()
        && spec.event == crate::TriggerEventKind::ZoneChange
        && spec.subject == crate::TriggerSubject::SimultaneousMatching
        && spec.additional_events.is_empty()
        && trigger.captures.as_ref().is_none_or(Vec::is_empty)
        && !(limited && spec.event.observes_battlefield_departure(spec.from_zone))
}

/// The subject that the catalog links this observer as: a hit of creatures of
/// one subtype states the subtype by name until the catalog interns it.
fn linked_subject(spec: &crate::TriggerSpec) -> crate::TriggerSubject {
    if matches!(
        spec.observation_condition,
        Some(crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_))
    ) {
        // Both subjects store the same values.
        crate::TriggerSubject::ControlledCreatureCombatDamage
    } else {
        spec.subject
    }
}

/// Every event that can put the ability on the stack stores each named value.
pub(super) fn check_event(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    trigger: &NodeTrigger,
    body: &NodeBody,
    condition: Option<&vizier_rules::Program>,
    limited: bool,
) -> Lowered<()> {
    // The condition of an intervening "if" reads the event's object, which a
    // capture of the body must not displace. A hit that keeps its dealer for
    // the condition keeps no damaged player for the body.
    if condition.is_some_and(|program| event_parameter(program, EventRole::Object).is_some())
        && (!crate::oracle_node::trigger::supplies_event_object(trigger)
            && crate::oracle_node::excess_history::asks_damaged(ability, trigger) != Some(true)
            || crate::oracle_node::trigger::hits_a_player(&trigger.spec)
                && (body.event_player.is_some() || takes_another_object(&body.program)))
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("a value that the event of this trigger does not store"),
        ));
    }
    let captures = trigger.captures.as_deref().unwrap_or_default();
    let mixed_permanent = body.observed_permanent == Some(ObservedPermanent::Tapped)
        && trigger.captures.as_deref() == Some(&[])
        && crate::oracle_node::event_subject::entry_and_face_up(trigger);
    let supplied = |role| {
        std::iter::once(&trigger.spec)
            .chain(&trigger.alternatives)
            .all(|spec| {
                // The entry observer retains its successor; the face-up
                // observer retains the described permanent without an
                // explicit capture. Validate the recipe each event uses.
                let event_captures = if mixed_permanent {
                    crate::oracle_node::event_subject::entry_and_face_up_capture(spec)
                } else {
                    captures
                };
                let damaged_players = matches!(
                    spec.object_filter,
                    Some(
                        crate::TargetSpecPredicate::Player
                            | crate::TargetSpecPredicate::PlayerOrPlaneswalker
                            | crate::TargetSpecPredicate::OpponentPlayer
                    )
                );
                std::iter::once(&spec.event)
                    .chain(&spec.additional_events)
                    .all(|event| {
                        stored_event_values(
                            *event,
                            linked_subject(spec),
                            event_captures,
                            damaged_players,
                            crate::oracle_node::group_trigger::is_described(spec),
                        )
                        .holds(role)
                    })
            })
    };
    let modes = body.modes.iter().flat_map(|modes| &modes.modes);
    let programs = std::iter::once(&body.program).chain(modes.map(|mode| &mode.program));
    let named = |role| {
        programs
            .clone()
            .any(|program| event_parameter(program, role).is_some())
    };
    let counted = counts_members(trigger, limited);
    if EventRole::ALL.into_iter().any(|role| {
        named(role)
            && !(EventRole::KEPT.contains(&role)
                || supplied(role)
                || (role == EventRole::Amount && counted))
    }) {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("a value that the event of this trigger does not store"),
        ));
    }
    // A program that reads event values by role takes no untagged number, so
    // it names the mana spent on the spell by role too.
    if body
        .spell_payment
        .is_some_and(|payment| event_parameter(&body.program, EventRole::Amount) != Some(payment))
        && EventRole::ALL.into_iter().any(named)
    {
        return Err(lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine(
                "the mana spent on a triggering spell beside another value of the event",
            ),
        ));
    }
    Ok(())
}
