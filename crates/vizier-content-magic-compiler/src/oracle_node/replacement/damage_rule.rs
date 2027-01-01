//! A static ability that changes damage before it is dealt (rules 614.1a and
//! 615.1), as one typed rule. The kind, the source, the recipients and the
//! change of the amount each lower by themselves.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    DamageChange, DamageCounterCount, DamageCounters, DamageMatch, DamageParty, DamageRule,
    DamageSourceKind, DamageThreshold, Operation, ProgramKind, ProtectedPlayers, Register,
};

use super::prevention::{damage_kind, protected_players};
use super::{Lowered, Lowering, NodeAbility, NodeCapability};
use crate::oracle_node::bindings::{Scope, SourceBinding};
use crate::oracle_node::filter;

/// The change that a modification of the event states, if it is a change of
/// the amount.
pub(super) fn change(change: &ir::EventChange) -> Option<DamageChange> {
    let change = if let ir::EventChange::PreventDamage(prevention) = change {
        match prevention {
            ir::DamagePrevention::All => DamageChange::PreventAll,
            ir::DamagePrevention::UpTo(amount) => {
                if let Some(rounding) = half_event_amount(amount) {
                    match rounding {
                        ir::Rounding::Up => DamageChange::PreventHalfRoundedUp,
                        ir::Rounding::Down => DamageChange::PreventHalfRoundedDown,
                    }
                } else {
                    DamageChange::Prevent(constant(amount)?)
                }
            }
            ir::DamagePrevention::AllBut(amount) => DamageChange::PreventAllBut(constant(amount)?),
        }
    } else if let ir::EventChange::SetAmount(amount) = change {
        set_amount(amount)?
    } else if matches!(change, ir::EventChange::Cancel) {
        DamageChange::Cancel
    } else {
        return None;
    };
    change.is_valid().then_some(change)
}

fn constant(value: &ir::Expr) -> Option<u32> {
    if let ir::Expr::Constant(value) = value {
        u32::try_from(*value).ok()
    } else {
        None
    }
}

fn half_event_amount(value: &ir::Expr) -> Option<&ir::Rounding> {
    if let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = value
        && matches!(numerator.as_ref(), ir::Expr::EventAmount)
        && matches!(denominator.as_ref(), ir::Expr::Constant(2))
    {
        Some(rounding)
    } else {
        None
    }
}

fn source_power(value: &ir::Expr) -> bool {
    matches!(
        value,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Source,
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        }
    )
}

/// "The number of age counters on this enchantment": the counter kind.
fn source_counters(value: &ir::Expr) -> Option<u32> {
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = value
    else {
        return None;
    };
    if !on_source(recipients) {
        return None;
    }
    let counter = crate::oracle_node::vocabulary::resolved_counter(kind)?;
    u32::try_from(counter.runtime_tag()).ok()
}

/// The number beside the event's amount in a commutative operation.
fn beside_event_amount<'a>(left: &'a ir::Expr, right: &'a ir::Expr) -> Option<&'a ir::Expr> {
    if matches!(left, ir::Expr::EventAmount) {
        Some(right)
    } else if matches!(right, ir::Expr::EventAmount) {
        Some(left)
    } else {
        None
    }
}

fn set_amount(value: &ir::Expr) -> Option<DamageChange> {
    if let Some(amount) = constant(value) {
        return Some(DamageChange::Set(amount));
    }
    if let Some(rounding) = half_event_amount(value) {
        return Some(match rounding {
            ir::Rounding::Up => DamageChange::HalveRoundedUp,
            ir::Rounding::Down => DamageChange::HalveRoundedDown,
        });
    }
    if let ir::Expr::Multiply(left, right) = value {
        return Some(DamageChange::Multiply(constant(beside_event_amount(
            left, right,
        )?)?));
    }
    if let ir::Expr::Add(left, right) = value {
        let added = beside_event_amount(left, right)?;
        return Some(if let Some(kind) = source_counters(added) {
            DamageChange::AddSourceCounters(kind)
        } else if source_power(added) {
            DamageChange::AddSourcePower
        } else {
            DamageChange::Add(constant(added)?)
        });
    }
    if let ir::Expr::Subtract(left, right) = value
        && matches!(left.as_ref(), ir::Expr::EventAmount)
    {
        return Some(DamageChange::Subtract(constant(right)?));
    }
    None
}

fn threshold(comparison: &ir::Comparison, amount: &ir::Expr) -> Option<DamageThreshold> {
    let bound = constant(amount).filter(|bound| *bound > 0)?;
    match comparison {
        ir::Comparison::GreaterOrEqual => Some(DamageThreshold::AtLeast(bound)),
        ir::Comparison::LessOrEqual => Some(DamageThreshold::AtMost(bound)),
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::Greater
        | ir::Comparison::Less
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => None,
    }
}

/// "Would deal less damage than this creature's power" with "deals damage
/// equal to its power instead": the event below the bound.
pub(super) fn raised_to_power<'a>(
    event: &'a ir::ReplacementEvent,
    change: &ir::EventChange,
) -> Option<&'a ir::ReplacementEvent> {
    let ir::ReplacementEvent::Measured {
        event,
        comparison: ir::Comparison::Less,
        amount,
    } = event
    else {
        return None;
    };
    let ir::EventChange::SetAmount(set) = change else {
        return None;
    };
    let source_power = |value: &ir::Expr| {
        matches!(
            value,
            ir::Expr::ObjectProperty {
                object: ir::ObjectRef::Source,
                property: ir::Property::Power,
                ..
            }
        )
    };
    (source_power(amount) && source_power(set)).then_some(event.as_ref())
}

/// The one damage recipient is the rule's own source.
fn damage_to_source(event: &ir::ReplacementEvent) -> bool {
    matches!(
        event,
        ir::ReplacementEvent::Damage(ir::DamageEvent {
            recipients: ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(
                ir::ObjectRef::Source
            )),
            ..
        })
    )
}

/// The event names its source, so that the damage of each source is a
/// separate damage event of the rule (rule 120.4). "If a source would deal
/// damage to you" names one without a description; "if damage would be dealt
/// to you" groups by the recipient alone.
fn names_sources(event: &ir::ReplacementEvent) -> bool {
    matches!(event, ir::ReplacementEvent::Damage(damage)
        if !matches!(damage.sources, ir::ObjectFilter::Any)
            || matches!(damage.grouping, ir::DamageGrouping::SourceRecipient))
}

fn on_source(recipients: &ir::Recipients) -> bool {
    matches!(
        recipients,
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    )
}

/// The counters of the source that change as the damage is replaced: the one
/// instruction after the change of the event.
///
/// A fixed number is once for all the simultaneous damage to the source, or
/// once for each source where the event names one. "That many" is the amount of the damage.
pub(super) fn counters(
    event: &ir::ReplacementEvent,
    change: DamageChange,
    instruction: &ir::Instruction,
) -> Option<DamageCounters> {
    let ir::Instruction::Effect { operation, .. } = instruction else {
        return None;
    };
    let fixed = |amount: &ir::Expr| {
        let number = constant(amount).filter(|number| *number > 0)?;
        if names_sources(event) {
            Some(DamageCounterCount::EachSource(number))
        } else {
            damage_to_source(event).then_some(DamageCounterCount::Once(number))
        }
    };
    let (kind, remove, count) = if let ir::Operation::PutCounters { placements } = operation {
        let [placement] = placements.as_slice() else {
            return None;
        };
        if !on_source(&placement.recipients) || placement.selection.is_some() {
            return None;
        }
        let count = if matches!(placement.amount, ir::Expr::EventAmount) {
            // "For each damage prevented this way" reads like "that many",
            // but counts nothing for damage that can't be prevented.
            matches!(change, DamageChange::Cancel).then_some(DamageCounterCount::Damage)?
        } else {
            fixed(&placement.amount)?
        };
        (&placement.kind, false, count)
    } else if let ir::Operation::RemoveCounters { removals } = operation {
        let [removal] = removals.as_slice() else {
            return None;
        };
        if !on_source(&removal.recipients)
            || removal.selection.is_some()
            || !matches!(removal.player, ir::PlayerRef::AbilityController)
        {
            return None;
        }
        let ir::CounterAmount::Count(ir::Count::Exactly(amount)) = &removal.amount else {
            return None;
        };
        let count = if matches!(amount, ir::Expr::EventAmount) {
            DamageCounterCount::Damage
        } else {
            fixed(amount)?
        };
        (removal.kind.as_ref()?, true, count)
    } else {
        return None;
    };
    Some(DamageCounters {
        kind: crate::oracle_node::vocabulary::resolved_counter(kind)?.runtime_tag(),
        remove,
        count,
    })
}

/// The static rule of one damage event, or of either of two, with one change.
pub(super) fn lower(
    lowering: &mut Lowering,
    event: &ir::ReplacementEvent,
    change: DamageChange,
    counters: Option<DamageCounters>,
) -> Lowered<NodeAbility> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no replacement from outside the battlefield"),
        ));
    }
    let mut scope = Scope::default();
    scope.bindings.source = SourceBinding::Available;
    // "3 or more damage" bounds the amount of the event that it describes.
    let (event, threshold) = if let ir::ReplacementEvent::Measured {
        event,
        comparison,
        amount,
    } = event
    {
        let Some(threshold) = threshold(comparison, amount) else {
            return Err(lowering.refuse(
                "ReplacementEvent",
                event,
                NodeCapability::Engine("no damage rule for this bound of the amount"),
            ));
        };
        (event.as_ref(), Some(threshold))
    } else {
        (event, None)
    };
    let events = if let ir::ReplacementEvent::Damage(damage) = event {
        vec![damage_match(lowering, &mut scope, damage)?]
    } else if let ir::ReplacementEvent::Either(alternatives) = event {
        let mut events = Vec::new();
        for alternative in alternatives {
            let ir::ReplacementEvent::Damage(damage) = alternative else {
                return Err(lowering.refuse(
                    "ReplacementEvent",
                    event,
                    NodeCapability::Engine("no damage rule for these alternative events"),
                ));
            };
            events.push(damage_match(lowering, &mut scope, damage)?);
        }
        events
    } else {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no damage rule for this event"),
        ));
    };
    let rule = DamageRule {
        events,
        threshold,
        change,
        counters,
    };
    if !rule.is_valid() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no damage rule for these alternative events"),
        ));
    }
    scope.emitter.push(Operation::EmitDamageRule {
        rule: Box::new(rule),
    });
    let program = scope.emitter.finish(ProgramKind::ContinuousContribution);
    // Validate exactly the restriction that admission and the runtime decode.
    if crate::decode_static_restriction(&program).is_err() {
        return Err(lowering.refuse(
            "ReplacementEvent",
            event,
            NodeCapability::Engine("no static damage rule with these operands"),
        ));
    }
    Ok(NodeAbility::Static(crate::oracle_node::NodeStatic {
        contribution: None,
        effects: Vec::new(),
        zones: None,
        program,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

fn damage_match(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &ir::DamageEvent,
) -> Lowered<DamageMatch<Register>> {
    if !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
    {
        return Err(lowering.refuse(
            "DamageEvent",
            damage,
            NodeCapability::Engine("no damage rule for grouped damage"),
        ));
    }
    let Some(kind) = damage_kind(&damage.kind) else {
        return Err(lowering.refuse(
            "DamageEvent",
            damage,
            NodeCapability::Engine("no damage rule limited to this damage kind"),
        ));
    };
    let source_kind = match damage.source_kind {
        ir::ObjectKind::Any => DamageSourceKind::Any,
        ir::ObjectKind::Permanent => DamageSourceKind::Permanent,
        ir::ObjectKind::Spell => DamageSourceKind::Spell,
        ir::ObjectKind::Card | ir::ObjectKind::Ability => {
            return Err(lowering.refuse(
                "DamageEvent",
                damage,
                NodeCapability::Engine("no damage rule for a card or ability source"),
            ));
        }
    };
    let source = lowering.field("sources", |lowering| {
        // A spell is on the stack as it deals damage, so the rule can ask
        // what it targets.
        let spells = source_kind == DamageSourceKind::Spell;
        party(lowering, scope, &damage.sources, spells)
    });
    let recipients = lowering.field("recipients", |lowering| {
        recipients(lowering, scope, &damage.recipients)
    });
    let (source, (players, objects)) = (source?, recipients?);
    Ok(DamageMatch {
        damage: kind,
        source_kind,
        source,
        players,
        objects,
    })
}

type Recipients = (ProtectedPlayers, Option<DamageParty<Register>>);

fn recipients(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: &ir::DamageRecipients,
) -> Lowered<Recipients> {
    let named = |lowering: &mut Lowering, players: &ir::PlayerSet| {
        protected_players(players)
            .or_else(|| held_player(players))
            .ok_or_else(|| {
                lowering.refuse(
                    "DamageRecipients",
                    recipients,
                    NodeCapability::Engine(
                        "no damage rule for players other than you, your opponents or all",
                    ),
                )
            })
    };
    match recipients {
        ir::DamageRecipients::Any => Ok((ProtectedPlayers::Each, Some(DamageParty::Any))),
        ir::DamageRecipients::Players(players) => Ok((named(lowering, players)?, None)),
        ir::DamageRecipients::Objects(objects) => Ok((
            ProtectedPlayers::None,
            Some(party(lowering, scope, objects, false)?),
        )),
        // "The chosen player or a permanent they control".
        ir::DamageRecipients::ObjectsAndPlayers {
            objects: ir::ObjectFilter::ControlledBy(controllers),
            players,
        } if held_player(players).is_some() && held_player(controllers) == held_player(players) => {
            Ok((named(lowering, players)?, Some(DamageParty::OfThosePlayers)))
        }
        ir::DamageRecipients::ObjectsAndPlayers { objects, players } => {
            let players = named(lowering, players);
            let objects = party(lowering, scope, objects, false);
            Ok((players?, Some(objects?)))
        }
        ir::DamageRecipients::Target { .. } | ir::DamageRecipients::Targets(_) => Err(lowering
            .refuse(
                "DamageRecipients",
                recipients,
                NodeCapability::Engine(
                    "no damage rule for players other than you, your opponents or all",
                ),
            )),
    }
}

/// A player that the rule's source holds: the one chosen for it, or the one
/// that it enchants.
fn held_player(players: &ir::PlayerSet) -> Option<ProtectedPlayers> {
    let ir::PlayerSet::One(player) = players else {
        return None;
    };
    if matches!(player, ir::PlayerRef::Chosen) {
        Some(ProtectedPlayers::Chosen)
    } else if matches!(
        player,
        ir::PlayerRef::EnchantedBy(source) if matches!(source.as_ref(), ir::ObjectRef::Source)
    ) {
        Some(ProtectedPlayers::Enchanted)
    } else {
        None
    }
}

/// The objects on one side of the damage, as the shared predicate. The object
/// that the source is attached to is its own operand, which the engine reads
/// when the damage would be dealt.
fn party(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectFilter,
    spells: bool,
) -> Lowered<DamageParty<Register>> {
    if let ir::ObjectFilter::SameObject(
        ir::ObjectRef::AttachedTo(source) | ir::ObjectRef::AttachedToCurrentOrLastKnown(source),
    ) = objects
        && matches!(source.as_ref(), ir::ObjectRef::Source)
    {
        return if lowering.host_type().is_some() {
            Ok(DamageParty::Host)
        } else {
            Err(lowering.refuse(
                "ObjectFilter",
                objects,
                NodeCapability::Engine("no operand for the identity of this object"),
            ))
        };
    }
    let reads = filter::Reads {
        source: true,
        stack: spells,
        ..filter::Reads::default()
    };
    // The source and the recipient of damage that is dealt now are present,
    // so the rule can ask about their places in the combat.
    let lowered = filter::lower_target_reading(lowering, scope, reads, objects)?;
    // The rule's program supplies subtype words, the controller and the
    // source. A land word can change with the text, and no other rule holds it.
    let bound = lowered.inputs.iter().all(|input| match input {
        filter::Input::Source | filter::Input::Controller => true,
        filter::Input::Subtype(name) => !vizier_content_magic::is_land_subtype(name),
        filter::Input::Register(_)
        | filter::Input::ChosenX
        | filter::Input::Counted(_)
        | filter::Input::SourceSuccessor
        | filter::Input::EventAmount
        | filter::Input::EventSuccessor
        | filter::Input::DefendingPlayer
        | filter::Input::ActivePlayer
        | filter::Input::EventObject(_)
        | filter::Input::ControllerGraveyardSize
        | filter::Input::EventPlayer => false,
    });
    if !bound || lowered.zone.is_some() {
        return Err(lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine(
                "no damage rule filter that reads a register, a zone or a land subtype",
            ),
        ));
    }
    let Some(predicate) = lowered.predicate else {
        return Ok(DamageParty::Any);
    };
    let inputs = filter::registers(lowering, scope, lowered.inputs)?;
    Ok(DamageParty::Described { predicate, inputs })
}
