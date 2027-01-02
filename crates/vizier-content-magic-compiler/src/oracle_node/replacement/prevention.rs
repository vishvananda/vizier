//! The damage effects that one resolution creates (rules 614.1a, 614.9 and
//! 615): the damage, its sources, its recipients, what happens instead, how
//! much of it the effect applies to, the duration and one rider. Each operand
//! lowers by itself. What happens instead is prevention, another amount or
//! another recipient. Described recipients and sources are read when damage
//! would be dealt, because the effect changes no characteristic and no
//! control (rule 611.2c). Named objects, and each member of a set that gets
//! its own effect (rule 615.11), are locked when the effect is created.
//!
//! A source that the controller chooses (rule 609.7a) is chosen as the effect
//! is created, and the effect then names it like any locked source. Its
//! printed quality is checked again as damage would be dealt (rule 609.7b).
//!
//! `lower` returns `false` when the effect is not one of these shapes, and
//! the caller refuses it.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CHOSEN_DAMAGE_SOURCE_CAPTURE, Capability, CaptureKind, CaptureSpec,
    ChosenSourceFilterKind, DamageChange, DamageSideForm, DurationKind, DurationPlayer,
    IterationAuthority, Operation, PreventedDamage, PreventionRider, ProtectedPlayers, QueryKind,
    REDIRECT_DAMAGE_CHANGE, Register, ValueType,
};

use super::super::bindings::{ChosenDamageSource, Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::operation::apply;
use super::super::{filter, objects, players};

/// Lower one damage effect with its rider, if it has a shape here.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    if let ir::ReplacementEvent::Either(alternatives) = event {
        return either(lowering, scope, alternatives, limit, duration, body);
    }
    let ir::ReplacementEvent::Damage(damage) = event else {
        return Ok(false);
    };
    if !super::covers_each_damage(&damage.grouping)
        || !matches!(damage.subject, ir::DamageSubject::Recipient)
    {
        return Ok(false);
    }
    let (Some(kind), Some(duration), Some((outcome, rider))) = (
        damage_kind(&damage.kind),
        duration_kind(duration),
        body_parts(body),
    ) else {
        return Ok(false);
    };
    let Some(sources) = sources(damage, scope.chosen_damage_source) else {
        return Ok(false);
    };
    let Some(recipients) = recipients(&damage.recipients) else {
        return Ok(false);
    };
    // A rider that no operand states is an event body.
    let (rider, body_rider) = match rider_operand(rider.as_ref(), &recipients) {
        Some(operand) => (operand, None),
        None => (PreventionRider::Body, rider),
    };
    // Only prevention has an instruction that follows it (rule 615.5), and a
    // cancellation that says what happens to the one recipient instead.
    let prevents = matches!(outcome, Outcome::Change(change) if change.prevents());
    let instead = if matches!(outcome, Outcome::Change(DamageChange::Cancel)) {
        body_rider
            .as_ref()
            .and_then(|rider| destroys_recipient(rider.rest, &recipients))
    } else {
        None
    };
    let body_rider = match (&instead, body_rider) {
        (Some(rest), Some(rider)) => Some(Rider {
            prevented: rider.prevented,
            rest,
        }),
        (_, other) => other,
    };
    if !prevents && instead.is_none() && !matches!(rider, PreventionRider::None) {
        return Ok(false);
    }
    // Damage that can't be prevented has no shield to spend, so the rider that
    // counts it goes with prevention of all of it.
    if rider.counts_unpreventable()
        && !(matches!(outcome, Outcome::Change(DamageChange::PreventAll))
            && matches!(limit, ir::ReplacementLimit::UntilExpired))
    {
        return Ok(false);
    }
    if let Some(body) = body_rider {
        let one_source = matches!(sources, Sources::Chosen { .. });
        if !super::event_body::after_created_prevention(
            lowering,
            scope,
            body.prevented,
            body.rest,
            one_source,
        ) {
            return Ok(false);
        }
    }
    // A spell deals its damage alone, so "the next time a spell would deal
    // damage" is one spell also where the text only describes it.
    let one_spell = matches!(damage.source_kind, ir::ObjectKind::Spell);
    // A shared amount is spent by whole points: by prevention of all of each
    // part, or by moving each part.
    let spends = matches!(
        outcome,
        Outcome::Change(DamageChange::PreventAll) | Outcome::Redirect(_)
    );
    let mut counted = None;
    let (change, value, destination) = match outcome {
        Outcome::Change(change) => {
            let (tag, value) = change.tags();
            (i64::from(tag), i64::from(value), Side::Any)
        }
        // The number is read once, as the effect is created (rule 608.2h).
        Outcome::Add(amount) => {
            counted = Some(super::super::values::lower_int(lowering, scope, amount)?);
            let (tag, _) = DamageChange::Add(0).tags();
            (i64::from(tag), 0, Side::Any)
        }
        Outcome::Redirect(recipients) => {
            // The one player or object that takes the damage instead.
            let destination = if (matches!(sources, Sources::Chosen { .. }) || one_spell)
                && names_source_controller(recipients)
            {
                Side::SourceController
            } else if let Some(controller) = spell_controller(damage, recipients) {
                let player = players::lower_player(lowering, scope, &controller)?;
                Side::Bound(objects::as_target(scope, player))
            } else {
                Side::Bound(objects::lower_single_recipient(
                    lowering, scope, recipients,
                )?)
            };
            (REDIRECT_DAMAGE_CHANGE, 0, destination)
        }
    };
    // The body deals with a target of the creating ability, which the
    // effect holds where a redirection would hold its recipient.
    let destination = match scope
        .effect_body
        .as_ref()
        .and_then(|body| body.rider_target)
    {
        Some(slot) => {
            let Some(target) = scope.bindings.sole_target(slot) else {
                return Ok(false);
            };
            Side::Bound(target.register)
        }
        None => destination,
    };
    let effect = Effect {
        damage: kind,
        duration,
        rider,
        change,
        value,
        counted,
        destination,
        one_spell,
    };
    match limit {
        ir::ReplacementLimit::UntilExpired => {
            effect.until_expired(lowering, scope, sources, recipients)
        }
        ir::ReplacementLimit::NextOccurrence => {
            effect.next_time(lowering, scope, sources, recipients)
        }
        ir::ReplacementLimit::TotalDamage(amount) if spends => {
            effect.next_damage(lowering, scope, sources, recipients, amount)
        }
        ir::ReplacementLimit::DamageToEach(amount) if spends => {
            effect.next_damage_to_each(lowering, scope, sources, recipients, amount)
        }
        ir::ReplacementLimit::TotalDamage(_)
        | ir::ReplacementLimit::DamageToEach(_)
        | ir::ReplacementLimit::FirstDamageEachTurn(_) => Ok(false),
    }
}

/// Why an effect on a chosen source has no lowering here.
pub(super) fn chosen_source_gap(
    event: &ir::ReplacementEvent,
    limit: &ir::ReplacementLimit,
    body: &ir::Program,
) -> &'static str {
    let Some((outcome, rider)) = body_parts(body) else {
        return "no prevention rider program on a chosen source";
    };
    if let ir::ReplacementEvent::Damage(damage) = event
        && matches!(
            limit,
            ir::ReplacementLimit::TotalDamage(_) | ir::ReplacementLimit::DamageToEach(_)
        )
        && matches!(
            recipients(&damage.recipients),
            Some(Recipients::Described {
                objects: Some(_),
                ..
            })
        )
    {
        return "no shared amount of damage over described recipients";
    }
    if let Outcome::Redirect(ir::Recipients::Players(ir::PlayerSet::One(
        ir::PlayerRef::ControllerOf(object),
    ))) = outcome
        && matches!(object.as_ref(), ir::ObjectRef::Damage(_))
    {
        return "no redirection to the controller of the damage source";
    }
    if rider.is_some() {
        return "no prevention rider program on a chosen source";
    }
    "no created effect on a chosen source with this limit or body"
}

/// "To and dealt by": prevention of all the damage of either event is the two
/// effects together, because a second prevention finds no damage left.
fn either(
    lowering: &mut Lowering,
    scope: &mut Scope,
    alternatives: &[ir::ReplacementEvent],
    limit: &ir::ReplacementLimit,
    duration: &ir::Duration,
    body: &ir::Program,
) -> Lowered<bool> {
    if !matches!(limit, ir::ReplacementLimit::UntilExpired)
        || !matches!(
            body_parts(body),
            Some((Outcome::Change(DamageChange::PreventAll), None))
        )
        || !alternatives
            .iter()
            .all(|alternative| matches!(alternative, ir::ReplacementEvent::Damage(_)))
    {
        return Ok(false);
    }
    for alternative in alternatives {
        // A refusal after the first effect discards the whole program.
        if !lower(lowering, scope, alternative, limit, duration, body)? {
            return Ok(false);
        }
    }
    Ok(!alternatives.is_empty())
}

/// "That spell's controller", for the damage of one targeted spell. No
/// instruction gives another player control of a spell
/// (`Operation::TakeSpell` has no lowering), so its controller now is its
/// controller when the damage would be dealt.
fn spell_controller(
    damage: &ir::DamageEvent,
    recipients: &ir::Recipients,
) -> Option<ir::PlayerRef> {
    let ir::ObjectFilter::SameObject(spell @ ir::ObjectRef::Target { .. }) = &damage.sources else {
        return None;
    };
    (matches!(damage.source_kind, ir::ObjectKind::Spell)
        && matches!(
            recipients,
            ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)))
                if matches!(object.as_ref(), ir::ObjectRef::Damage(ir::DamageSubject::Source))
        ))
    .then(|| ir::PlayerRef::ControllerOf(Box::new(spell.clone())))
}

/// "That source's controller" as the recipient of redirected damage.
fn names_source_controller(recipients: &ir::Recipients) -> bool {
    matches!(
        recipients,
        ir::Recipients::Players(ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object)))
            if matches!(object.as_ref(), ir::ObjectRef::Damage(ir::DamageSubject::Source))
    )
}

#[derive(Clone, Copy)]
enum SourceMask {
    Literal(i64),
    Evaluated(Register),
}

/// The sources of the damage.
#[derive(Clone, Copy)]
enum Sources<'a> {
    Any,
    Bound(&'a ir::ObjectRef),
    Described(&'a ir::ObjectFilter),
    /// Each object of a set that the effect names when it is created.
    Members(&'a ir::ObjectSet),
    /// The one source that the controller chooses as the effect is made
    /// (rule 609.7a), with the filter that it must still match.
    Chosen {
        kind: ChosenSourceFilterKind,
        mask: SourceMask,
    },
}

/// One named recipient.
#[derive(Clone, Copy)]
enum Bound<'a> {
    Object(&'a ir::ObjectRef),
    /// The player or permanent announced as "any target".
    Announced(&'a ir::TargetSlot, u16),
    Controller,
}

/// Objects that the effect names when it is created.
#[derive(Clone, Copy)]
enum Members<'a> {
    Set(&'a ir::ObjectSet),
    Targets(&'a ir::TargetSlot),
}

#[derive(Clone, Copy)]
enum Recipients<'a> {
    Any,
    Bound(Bound<'a>),
    Described {
        players: ProtectedPlayers,
        objects: Option<&'a ir::ObjectFilter>,
    },
    Members(Members<'a>),
    /// "That player or a permanent that player controls": one player that
    /// the event or a target names, and what they control.
    PlayerAndTheirs {
        player: &'a ir::PlayerRef,
        objects: &'a ir::ObjectFilter,
    },
}

/// Whether every object that `filter` names is under the control of the
/// ability's controller.
fn only_yours(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::ControlledBy(set) = filter {
        players::is_controller(set)
    } else if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.iter().any(only_yours)
    } else {
        false
    }
}

#[derive(Clone, Copy)]
enum Outcome<'a> {
    Change(DamageChange),
    Redirect(&'a ir::Recipients),
    /// The amount grows by a number that is counted as the effect is made.
    Add(&'a ir::Expr),
}

#[derive(Clone, Copy)]
enum Amount<'a> {
    All,
    Next(&'a ir::Expr),
}

/// The operand of one side of the damage.
#[derive(Clone, Copy)]
enum Side {
    Any,
    Bound(Register),
    Described(Register),
    /// A described set of sources, and the one value of its predicate that
    /// the effect keeps.
    DescribedKeeping(Register, Register),
    /// The chosen set of at most one source, then its filter.
    Chosen {
        source: Register,
        kind: Register,
        mask: Register,
    },
    /// A redirection to the controller of the source.
    SourceController,
}

pub(super) fn damage_kind(kind: &ir::DamageKind) -> Option<PreventedDamage> {
    if matches!(kind, ir::DamageKind::Any) {
        Some(PreventedDamage::All)
    } else if matches!(kind, ir::DamageKind::Combat) {
        Some(PreventedDamage::Combat)
    } else if matches!(kind, ir::DamageKind::Noncombat) {
        Some(PreventedDamage::Noncombat)
    } else {
        None
    }
}

fn duration_kind(duration: &ir::Duration) -> Option<DurationKind> {
    if matches!(duration, ir::Duration::EndOfTurn) {
        Some(DurationKind::UntilEndOfTurn)
    } else if matches!(duration, ir::Duration::EndOfCombat) {
        Some(DurationKind::UntilEndOfCombat)
    } else if matches!(
        duration,
        ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
    ) {
        Some(DurationKind::UntilNextTurn {
            player: DurationPlayer::EffectController,
        })
    } else if matches!(
        duration,
        ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
    ) {
        Some(DurationKind::WhileSource)
    } else {
        None
    }
}

/// The amounts that a resolution can read before it creates the effect. A
/// divided share is a choice made for each target.
fn readable_amount(amount: &ir::Expr) -> bool {
    !matches!(amount, ir::Expr::DistributedShare(..))
}

struct Rider<'a> {
    /// The result of the prevention, which "that much" names.
    prevented: u32,
    /// The instructions that follow it, at least one.
    rest: &'a [ir::Instruction],
}

/// What happens instead, and at most one instruction that follows it.
fn body_parts(body: &ir::Program) -> Option<(Outcome<'_>, Option<Rider<'_>>)> {
    let (first, rest) = body.instructions.split_first()?;
    let ir::Instruction::Effect {
        result,
        operation: ir::Operation::ModifyEvent { change },
    } = first
    else {
        return None;
    };
    let outcome = if let Some(amount) = counted_increase(change) {
        Outcome::Add(amount)
    } else if let ir::EventChange::RedirectDamage {
        amount: ir::DamageRedirectAmount::All,
        recipients,
    } = change
    {
        Outcome::Redirect(recipients)
    } else {
        Outcome::Change(super::damage_rule::change(change)?)
    };
    let rider = (!rest.is_empty()).then_some(Rider {
        prevented: result.0,
        rest,
    });
    Some((outcome, rider))
}

/// "... destroy that creature instead": the damaged creature of an effect
/// that names one object is that object, so the body names it.
fn destroys_recipient(
    rest: &[ir::Instruction],
    recipients: &Recipients<'_>,
) -> Option<Vec<ir::Instruction>> {
    let Recipients::Bound(Bound::Object(recipient)) = recipients else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Destroy {
                    objects: ir::ObjectSet::One(ir::ObjectRef::EventSubject),
                    regeneration,
                },
        },
    ] = rest
    else {
        return None;
    };
    Some(vec![ir::Instruction::Effect {
        result: result.clone(),
        operation: ir::Operation::Destroy {
            objects: ir::ObjectSet::One((*recipient).clone()),
            regeneration: *regeneration,
        },
    }])
}

/// "That much damage plus X", where the number is not printed.
fn counted_increase(change: &ir::EventChange) -> Option<&ir::Expr> {
    let ir::EventChange::SetAmount(ir::Expr::Add(left, right)) = change else {
        return None;
    };
    let other = if matches!(left.as_ref(), ir::Expr::EventAmount) {
        right.as_ref()
    } else if matches!(right.as_ref(), ir::Expr::EventAmount) {
        left.as_ref()
    } else {
        return None;
    };
    (!matches!(other, ir::Expr::Constant(_) | ir::Expr::EventAmount)).then_some(other)
}

/// "That much": the amount that the prevention removed.
fn prevented_amount(amount: &ir::Expr, result: u32) -> bool {
    matches!(
        amount,
        ir::Expr::Performed(value) | ir::Expr::DamagePreventedBy(value) if value.0 == result
    )
}

fn rider_operand(
    rider: Option<&Rider<'_>>,
    recipients: &Recipients<'_>,
) -> Option<PreventionRider> {
    let Some(rider) = rider else {
        return Some(PreventionRider::None);
    };
    let [ir::Instruction::Effect { operation, .. }] = rider.rest else {
        return None;
    };
    if let ir::Operation::GainLife { players, amount } = operation {
        return (matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) && prevented_amount(amount, rider.prevented))
        .then_some(PreventionRider::ControllerGainsLife);
    }
    // "Put a +1/+1 counter on that creature" names the one recipient.
    let ir::Operation::PutCounters { placements } = operation else {
        return None;
    };
    let [placement] = placements.as_slice() else {
        return None;
    };
    let Recipients::Bound(Bound::Object(ir::ObjectRef::Target { slot, index })) = recipients else {
        return None;
    };
    let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
        slot: counter_slot,
        index: counter_index,
    })) = &placement.recipients
    else {
        return None;
    };
    if counter_slot.0 != slot.0
        || counter_index != index
        || placement.selection.is_some()
        || !matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 1)
        )
    {
        return None;
    }
    if prevented_amount(&placement.amount, rider.prevented) {
        Some(PreventionRider::PlusOneCounters)
    } else {
        // "Prevent that damage and put that many counters" counts the damage.
        matches!(placement.amount, ir::Expr::EventAmount)
            .then_some(PreventionRider::PlusOneCountersForDamage)
    }
}

fn sources(damage: &ir::DamageEvent, choice: Option<ChosenDamageSource>) -> Option<Sources<'_>> {
    // With a choice pending, only an effect on the chosen source uses it.
    if let Some(choice) = choice {
        let (result, kind, mask) = match choice {
            ChosenDamageSource::Filtered { result, kind, mask } => {
                (result, kind, SourceMask::Literal(mask))
            }
            ChosenDamageSource::MatchingColors { result, mask } => (
                result,
                ChosenSourceFilterKind::Color,
                SourceMask::Evaluated(mask),
            ),
            ChosenDamageSource::Unblocked { .. } => return None,
        };
        return (matches!(damage.source_kind, ir::ObjectKind::Any)
            && matches!(
                &damage.sources,
                ir::ObjectFilter::SameObject(ir::ObjectRef::Result {
                    result: chosen,
                    phase: ir::ObjectPhase::Before,
                    index: 0,
                }) if chosen.0 == result
            ))
        .then_some(Sources::Chosen { kind, mask });
    }
    if let ir::ObjectFilter::Any = &damage.sources {
        matches!(damage.source_kind, ir::ObjectKind::Any).then_some(Sources::Any)
    } else if let ir::ObjectFilter::SameObject(
        object @ (ir::ObjectRef::Source
        | ir::ObjectRef::EventSubject
        | ir::ObjectRef::Target { .. }
        | ir::ObjectRef::Bound(_)
        | ir::ObjectRef::Result { .. }),
    ) = &damage.sources
    {
        // The reference names one permanent or one spell.
        matches!(
            damage.source_kind,
            ir::ObjectKind::Permanent | ir::ObjectKind::Spell
        )
        .then_some(Sources::Bound(object))
    } else if let ir::ObjectFilter::InSet(set) = &damage.sources {
        matches!(
            damage.source_kind,
            ir::ObjectKind::Permanent | ir::ObjectKind::Any
        )
        .then_some(Sources::Members(set))
    } else {
        // "By creatures" names permanents and "by non-Human sources" names
        // any object. Each is read from the object that stands for the source.
        match damage.source_kind {
            ir::ObjectKind::Permanent => true,
            // The description alone is read from a source, so it has to name
            // only what a spell is: a red permanent is no red spell.
            ir::ObjectKind::Spell => names_instants_or_sorceries(&damage.sources),
            ir::ObjectKind::Any => !matches!(damage.sources, ir::ObjectFilter::SameObject(_)),
            ir::ObjectKind::Card | ir::ObjectKind::Ability => false,
        }
        .then_some(Sources::Described(&damage.sources))
    }
}

/// Whether only an instant or a sorcery matches the description.
fn names_instants_or_sorceries(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    if let ir::ObjectFilter::AnyOf(filters) = filter {
        return !filters.is_empty() && filters.iter().all(names_instants_or_sorceries);
    }
    if let ir::ObjectFilter::AllOf(filters) = filter {
        return filters.iter().any(names_instants_or_sorceries);
    }
    matches!(
        filter,
        ir::ObjectFilter::CardType(CardType::Instant | CardType::Sorcery)
    )
}

pub(super) fn protected_players(players: &ir::PlayerSet) -> Option<ProtectedPlayers> {
    // "Each creature and each player" holds the players in a list of one.
    if let ir::PlayerSet::Union(sets) = players
        && let [only] = sets.as_slice()
    {
        return protected_players(only);
    }
    if matches!(players, ir::PlayerSet::All) {
        Some(ProtectedPlayers::Each)
    } else if matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    ) {
        Some(ProtectedPlayers::Controller)
    } else if matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        Some(ProtectedPlayers::Opponents)
    } else {
        None
    }
}

fn object_recipients(filter: &ir::ObjectFilter) -> Option<Recipients<'_>> {
    Some(if let ir::ObjectFilter::SameObject(object) = filter {
        // Another reference names an object that the effect must lock, so
        // it is not a set that is read later.
        if !matches!(
            object,
            ir::ObjectRef::Source
                | ir::ObjectRef::Target { .. }
                | ir::ObjectRef::EventSubject
                | ir::ObjectRef::AttachedToCurrentOrLastKnown(_)
        ) {
            return None;
        }
        Recipients::Bound(Bound::Object(object))
    } else if let ir::ObjectFilter::InSet(set) = filter {
        Recipients::Members(Members::Set(set))
    } else {
        Recipients::Described {
            players: ProtectedPlayers::None,
            objects: Some(filter),
        }
    })
}

/// Whether both name one player that is fixed as the effect is made.
fn same_bound_player(first: &ir::PlayerRef, second: &ir::PlayerRef) -> bool {
    if let (
        ir::PlayerRef::Target { slot, index },
        ir::PlayerRef::Target {
            slot: other,
            index: at,
        },
    ) = (first, second)
    {
        slot.0 == other.0 && index == at
    } else {
        matches!(
            (first, second),
            (ir::PlayerRef::EventSubject, ir::PlayerRef::EventSubject)
        )
    }
}

fn recipients(recipients: &ir::DamageRecipients) -> Option<Recipients<'_>> {
    match recipients {
        ir::DamageRecipients::Objects(filter) => object_recipients(filter),
        ir::DamageRecipients::Targets(slot) => Some(Recipients::Members(Members::Targets(slot))),
        ir::DamageRecipients::Players(players) => {
            protected_players(players).map(|players| Recipients::Described {
                players,
                objects: None,
            })
        }
        // "A permanent or player" is everything that damage can be dealt to.
        ir::DamageRecipients::Any
        | ir::DamageRecipients::ObjectsAndPlayers {
            objects: ir::ObjectFilter::Any,
            players: ir::PlayerSet::All,
        } => Some(Recipients::Any),
        ir::DamageRecipients::ObjectsAndPlayers {
            objects: objects @ ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(holder)),
            players: ir::PlayerSet::One(player),
        } if same_bound_player(holder, player) => {
            Some(Recipients::PlayerAndTheirs { player, objects })
        }
        ir::DamageRecipients::ObjectsAndPlayers { objects, players } => {
            let players = protected_players(players)?;
            Some(Recipients::Described {
                players,
                objects: Some(objects),
            })
        }
        ir::DamageRecipients::Target { slot, index } => {
            Some(Recipients::Bound(Bound::Announced(slot, *index)))
        }
    }
}

fn bound_operand(
    lowering: &mut Lowering,
    scope: &mut Scope,
    bound: Bound<'_>,
) -> Lowered<Register> {
    match bound {
        Bound::Object(object) => objects::lower_object(lowering, scope, object),
        Bound::Announced(slot, index) => {
            let target = ir::ObjectRef::Target {
                slot: slot.clone(),
                index,
            };
            objects::lower_object(lowering, scope, &target)
        }
        Bound::Controller => {
            let player = scope.controller();
            Ok(objects::as_target(scope, player))
        }
    }
}

fn amount_register(
    lowering: &mut Lowering,
    scope: &mut Scope,
    amount: Amount<'_>,
) -> Lowered<Register> {
    match amount {
        Amount::All => Ok(scope.emitter.constant(i64::MAX)),
        Amount::Next(amount) => super::super::values::lower_int(lowering, scope, amount),
    }
}

fn basic_land_word(input: &filter::Input) -> bool {
    matches!(input, filter::Input::Subtype(name) if ["plains", "island", "swamp", "mountain", "forest"]
        .iter()
        .any(|word| name.eq_ignore_ascii_case(word)))
}

/// Select the described objects. The action names the selection, and the
/// engine reads its predicate again when damage would be dealt. A chosen
/// color or a player that the predicate reads is known only now, so the
/// effect keeps it (rule 608.2h). Returns `None` for a set that this form
/// cannot store.
fn described_set(
    lowering: &mut Lowering,
    scope: &mut Scope,
    filter: &ir::ObjectFilter,
) -> Lowered<Option<(Register, Option<Register>)>> {
    // The stored effect names the program that made it, also the program of
    // one mode. A body without a frame has no program to name.
    if scope.resolution == Resolution::Other && !(scope.spell_mode || scope.triggered_mode) {
        return Ok(None);
    }
    // "Creatures other than target creature" keeps the target as it was
    // chosen, which the program reads as the effect is made.
    let names_target = names_object_target(filter);
    let reads = filter::Reads {
        source: true,
        computed: names_target,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, scope, reads, filter)?;
    if lowered.predicate.is_none() {
        return Ok(None);
    }
    // A color word follows the text changes that the effect stores. A land
    // word is a subtype name, which they do not reach.
    if lowered.zone.is_some() || lowered.inputs.iter().any(basic_land_word) {
        return Ok(None);
    }
    let mut values = lowered.inputs.iter().filter_map(|input| {
        if let filter::Input::Register(register) = input {
            Some(*register)
        } else {
            None
        }
    });
    let kept = values.next();
    let kept_type = |register: Register| {
        register.value_type == ValueType::Color
            || register.value_type == ValueType::Player
            || names_target && register.value_type == ValueType::Object
    };
    if values.next().is_some() || !kept.is_none_or(kept_type) {
        return Ok(None);
    }
    let set = objects::select_region(lowering, scope, objects::Region::Battlefield, lowered)?;
    Ok(Some((set, kept)))
}

/// Whether the description excepts one announced target.
fn names_object_target(filter: &ir::ObjectFilter) -> bool {
    if let ir::ObjectFilter::AllOf(parts) = filter {
        return parts.iter().any(names_object_target);
    }
    matches!(filter, ir::ObjectFilter::Not(inner)
        if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Target { .. })))
}

/// The operand of the sources that one effect names.
fn source_side(
    lowering: &mut Lowering,
    scope: &mut Scope,
    sources: Sources<'_>,
) -> Lowered<Option<Side>> {
    Ok(match sources {
        Sources::Any => Some(Side::Any),
        Sources::Bound(object) => {
            Some(Side::Bound(objects::lower_object(lowering, scope, object)?))
        }
        Sources::Described(filter) => {
            described_set(lowering, scope, filter)?.map(|(set, kept)| match kept {
                Some(value) => Side::DescribedKeeping(set, value),
                None => Side::Described(set),
            })
        }
        Sources::Members(_) => None,
        Sources::Chosen { kind, mask } => Some(choose_source(lowering, scope, kind, mask)?),
    })
}

/// The controller chooses the source now. The capture holds the chosen
/// object, or nothing when there is no source to choose.
fn choose_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    kind: ChosenSourceFilterKind,
    mask: SourceMask,
) -> Lowered<Side> {
    let chosen_color = matches!(kind, ChosenSourceFilterKind::ChosenColor);
    let kind = scope.emitter.constant(kind.runtime_tag());
    let mask = if chosen_color {
        // The query reads the object and not a target value of it.
        let this = scope
            .source_object()
            .or_else(|| scope.bindings.source_characteristics(&mut scope.emitter))
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    &ir::ObjectRef::Source,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })?;
        let color = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: color,
            kind: vizier_rules::QueryKind::ObjectChosenColor,
            inputs: vec![this],
        });
        color
    } else {
        match mask {
            SourceMask::Literal(value) => scope.emitter.constant(value),
            SourceMask::Evaluated(register) => register,
        }
    };
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::PlayerDecision);
    scope
        .emitter
        .require(Capability::CoreAction(ActionKind::ChooseDamageSource));
    let continuation = scope.emitter.continuation();
    scope.emitter.push(Operation::ApplyAction {
        kind: ActionKind::ChooseDamageSource,
        inputs: vec![kind, mask],
        continuation_slot: Some(continuation),
        item_bound: 1,
    });
    scope.emitter.capture(CaptureSpec {
        tag: CHOSEN_DAMAGE_SOURCE_CAPTURE,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    });
    let source = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out: source,
        capture_tag: CHOSEN_DAMAGE_SOURCE_CAPTURE,
    });
    scope.chosen_damage_source = None;
    Ok(Side::Chosen { source, kind, mask })
}

/// The players and the objects of the recipients that one effect names.
fn recipient_side(
    lowering: &mut Lowering,
    scope: &mut Scope,
    recipients: Recipients<'_>,
) -> Lowered<Option<(ProtectedPlayers, Side)>> {
    Ok(match recipients {
        Recipients::Any => Some((ProtectedPlayers::None, Side::Any)),
        Recipients::Bound(bound) => Some((
            ProtectedPlayers::None,
            Side::Bound(bound_operand(lowering, scope, bound)?),
        )),
        Recipients::Described {
            players,
            objects: None,
        } => (players != ProtectedPlayers::None).then_some((players, Side::Any)),
        // "This creature and/or you": the one object is locked, and the
        // players are named beside it.
        Recipients::Described {
            players,
            objects: Some(ir::ObjectFilter::SameObject(object)),
        } if matches!(object, ir::ObjectRef::Source | ir::ObjectRef::Target { .. }) => {
            let object = bound_operand(lowering, scope, Bound::Object(object))?;
            Some((players, Side::Bound(object)))
        }
        Recipients::Described {
            players,
            objects: Some(filter),
        } => described_set(lowering, scope, filter)?
            .and_then(|(set, kept)| kept.is_none().then_some((players, Side::Described(set)))),
        Recipients::Members(_) | Recipients::PlayerAndTheirs { .. } => None,
    })
}

/// The operands that every form of one effect shares.
struct Effect {
    damage: PreventedDamage,
    duration: DurationKind,
    rider: PreventionRider,
    change: i64,
    value: i64,
    /// The register of a number that replaces `value`.
    counted: Option<Register>,
    destination: Side,
    /// The described sources are spells, which deal damage one at a time.
    one_spell: bool,
}

impl Effect {
    /// "All (combat) damage ..."
    fn until_expired(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
    ) -> Lowered<bool> {
        if let Sources::Members(set) = sources {
            return match recipients {
                Recipients::Any => self.each_source(lowering, scope, set),
                Recipients::Bound(_)
                | Recipients::Described { .. }
                | Recipients::Members(_)
                | Recipients::PlayerAndTheirs { .. } => Ok(false),
            };
        }
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        // All damage to the objects that the effect names now.
        if let Recipients::Members(_) = recipients {
            if !matches!(self.rider, PreventionRider::None) {
                return Ok(false);
            }
            return self.each_recipient(lowering, scope, source, recipients, Amount::All);
        }
        if let Recipients::PlayerAndTheirs { player, objects } = recipients {
            return self.player_and_theirs(lowering, scope, source, (player, objects));
        }
        let Some((players, recipient)) = recipient_side(lowering, scope, recipients)? else {
            return Ok(false);
        };
        let budget = amount_register(lowering, scope, Amount::All)?;
        self.emit(scope, source, players, recipient, budget, false);
        Ok(true)
    }

    /// One effect for the player and one for what they control. Damage has
    /// one recipient, so only one of the two applies to it. The effect on the
    /// permanents keeps the player, which its set reads again when damage
    /// would be dealt (rule 611.2c).
    fn player_and_theirs(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        source: Side,
        (player, objects): (&ir::PlayerRef, &ir::ObjectFilter),
    ) -> Lowered<bool> {
        let described = matches!(source, Side::Any | Side::Bound(_));
        if !described || !matches!(self.rider, PreventionRider::None) {
            return Ok(false);
        }
        let Some((set, Some(kept))) = described_set(lowering, scope, objects)? else {
            return Ok(false);
        };
        if kept.value_type != ValueType::Player {
            return Ok(false);
        }
        let player = players::lower_player(lowering, scope, player)?;
        let player = objects::as_target(scope, player);
        let budget = amount_register(lowering, scope, Amount::All)?;
        let none = ProtectedPlayers::None;
        self.emit(scope, source, none, Side::Bound(player), budget, false);
        let theirs = Side::DescribedKeeping(set, kept);
        self.emit(scope, source, none, theirs, budget, false);
        Ok(true)
    }

    /// "The next time ... would deal damage" or "would be dealt damage": the
    /// effect applies to one source's or one recipient's damage (rule 615.8).
    fn next_time(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
    ) -> Lowered<bool> {
        // "Damage would be dealt to you and/or ..." is one time for all of
        // one damage event.
        let one_recipient = matches!(
            recipients,
            Recipients::Bound(_)
                | Recipients::Described {
                    players: ProtectedPlayers::Controller,
                    ..
                }
        );
        let one = match sources {
            Sources::Bound(_) | Sources::Chosen { .. } => true,
            Sources::Any => one_recipient,
            Sources::Described(_) => self.one_spell && one_recipient,
            Sources::Members(_) => false,
        };
        if !one {
            return Ok(false);
        }
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        let Some((players, recipient)) = recipient_side(lowering, scope, recipients)? else {
            return Ok(false);
        };
        let budget = amount_register(lowering, scope, Amount::All)?;
        self.emit(scope, source, players, recipient, budget, true);
        Ok(true)
    }

    /// "The next N damage that would be dealt to X": one shared amount, so
    /// one recipient.
    fn next_damage(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
        amount: &ir::Expr,
    ) -> Lowered<bool> {
        if !readable_amount(amount) {
            return Ok(false);
        }
        // "To you and/or permanents you control": one amount that the player
        // divides as the damage would be dealt (rule 615.7).
        // Objects of another player would give the division to them too.
        if matches!(
            recipients,
            Recipients::Described {
                players: ProtectedPlayers::Controller,
                objects: Some(filter),
            } if only_yours(filter)
        ) {
            return self.next_damage_shared(lowering, scope, sources, recipients, amount);
        }
        let bound = match recipients {
            Recipients::Bound(bound) => bound,
            Recipients::Described {
                players: ProtectedPlayers::Controller,
                objects: None,
            } => Bound::Controller,
            // "The next N damage that would be dealt by" one source, whoever
            // would be dealt it.
            Recipients::Any if matches!(sources, Sources::Bound(_)) => {
                return self.next_damage_of_source(lowering, scope, sources, amount);
            }
            Recipients::Any
            | Recipients::Described { .. }
            | Recipients::Members(_)
            | Recipients::PlayerAndTheirs { .. } => {
                return Ok(false);
            }
        };
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        let operand = bound_operand(lowering, scope, bound)?;
        let budget = amount_register(lowering, scope, Amount::Next(amount))?;
        self.emit(
            scope,
            source,
            ProtectedPlayers::None,
            Side::Bound(operand),
            budget,
            false,
        );
        Ok(true)
    }

    /// One shared amount for the player and the permanents that they
    /// control (rule 615.7).
    fn next_damage_shared(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
        amount: &ir::Expr,
    ) -> Lowered<bool> {
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        let Some((players, recipient)) = recipient_side(lowering, scope, recipients)? else {
            return Ok(false);
        };
        let budget = amount_register(lowering, scope, Amount::Next(amount))?;
        self.emit(scope, source, players, recipient, budget, false);
        Ok(true)
    }

    /// One shared amount for the damage of one source (rule 615.7).
    fn next_damage_of_source(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        amount: &ir::Expr,
    ) -> Lowered<bool> {
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        let budget = amount_register(lowering, scope, Amount::Next(amount))?;
        self.emit(
            scope,
            source,
            ProtectedPlayers::None,
            Side::Any,
            budget,
            false,
        );
        Ok(true)
    }

    /// "The next N damage that would be dealt to each ...": one effect for
    /// each recipient, made now (rule 615.11).
    fn next_damage_to_each(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
        amount: &ir::Expr,
    ) -> Lowered<bool> {
        if !matches!(self.rider, PreventionRider::None) {
            return Ok(false);
        }
        if let ir::Expr::DistributedShare(share) = amount {
            return self.divided(lowering, scope, sources, recipients, share.0);
        }
        if !readable_amount(amount) {
            return Ok(false);
        }
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        self.each_recipient(lowering, scope, source, recipients, Amount::Next(amount))
    }

    /// "The next N damage ... divided as you choose": one effect for each
    /// target that is still legal, with the share that was announced for it
    /// (rules 601.2d, 608.2b and 615.7).
    fn divided(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        sources: Sources<'_>,
        recipients: Recipients<'_>,
        share: u16,
    ) -> Lowered<bool> {
        let Recipients::Members(Members::Targets(slot)) = recipients else {
            return Ok(false);
        };
        let Some(source) = source_side(lowering, scope, sources)? else {
            return Ok(false);
        };
        let Some(division) = scope
            .bindings
            .division
            .as_mut()
            .filter(|division| !division.consumed && slot.0 == 0 && share == slot.0)
        else {
            return Ok(false);
        };
        division.consumed = true;
        let (targets, ability, group, total) = (
            division.targets,
            division.ability,
            division.group,
            division.total,
        );
        let target = scope.emitter.register(ValueType::Target);
        let amount = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.open_block();
        scope.emitter.push(Operation::Query {
            out: amount,
            kind: QueryKind::AnnouncedShare,
            inputs: vec![target, ability, group, total],
        });
        self.emit(
            scope,
            source,
            ProtectedPlayers::None,
            Side::Bound(target),
            amount,
            false,
        );
        let operations = scope.emitter.close_block();
        scope.emitter.push(Operation::ForEach {
            collection: targets,
            item: target,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations,
        });
        Ok(true)
    }

    fn emit(
        &self,
        scope: &mut Scope,
        source: Side,
        players: ProtectedPlayers,
        recipient: Side,
        budget: Register,
        next_time: bool,
    ) {
        let damage = scope.emitter.constant(self.damage.tag());
        let change = scope.emitter.constant(self.change);
        let value = self
            .counted
            .unwrap_or_else(|| scope.emitter.constant(self.value));
        let players = scope.emitter.constant(players.tag());
        let once = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: once,
            value: next_time,
        });
        let rider = scope.emitter.constant(self.rider.tag());
        let duration = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out: duration,
            value: self.duration.clone(),
        });
        let mut inputs = vec![
            damage, change, value, players, budget, once, rider, duration,
        ];
        let mut operands = Vec::new();
        for side in [source, recipient, self.destination] {
            let form = match side {
                Side::Any => DamageSideForm::Any,
                Side::Bound(operand) => {
                    operands.push(operand);
                    DamageSideForm::Bound
                }
                Side::Described(operand) => {
                    operands.push(operand);
                    DamageSideForm::Described
                }
                Side::DescribedKeeping(set, value) => {
                    operands.extend([set, value]);
                    DamageSideForm::DescribedKeeping
                }
                Side::Chosen { source, kind, mask } => {
                    operands.extend([source, kind, mask]);
                    DamageSideForm::Chosen
                }
                Side::SourceController => DamageSideForm::SourceController,
            };
            inputs.push(scope.emitter.constant(form.tag()));
        }
        inputs.extend(operands);
        apply(scope, ActionKind::CreateDamageEffect, inputs, 1);
    }

    /// One effect for the damage of each source that the set has now.
    fn each_source(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        set: &ir::ObjectSet,
    ) -> Lowered<bool> {
        let set = objects::lower_objects(lowering, scope, set)?;
        let budget = amount_register(lowering, scope, Amount::All)?;
        match set {
            objects::Objects::One(object) => {
                self.emit(
                    scope,
                    Side::Bound(object),
                    ProtectedPlayers::None,
                    Side::Any,
                    budget,
                    false,
                );
            }
            objects::Objects::Set(set, maximum) => {
                objects::for_each_selected(lowering, scope, set, maximum, |_, scope, object| {
                    self.emit(
                        scope,
                        Side::Bound(object),
                        ProtectedPlayers::None,
                        Side::Any,
                        budget,
                        false,
                    );
                    Ok(())
                })?;
            }
        }
        Ok(true)
    }

    /// One effect for each recipient that the effect has now.
    fn each_recipient(
        &self,
        lowering: &mut Lowering,
        scope: &mut Scope,
        source: Side,
        recipients: Recipients<'_>,
        amount: Amount<'_>,
    ) -> Lowered<bool> {
        let (set, players) = match recipients {
            Recipients::Members(Members::Set(set)) => {
                (Some(objects::lower_objects(lowering, scope, set)?), None)
            }
            Recipients::Members(Members::Targets(slot)) => {
                let set = ir::ObjectSet::Targets(slot.clone());
                (Some(objects::lower_objects(lowering, scope, &set)?), None)
            }
            Recipients::Described { players, objects } => {
                let set = if let Some(filter) = objects {
                    let filter = filter::lower_filter(lowering, scope, filter)?;
                    if filter.zone.is_some() {
                        return Ok(false);
                    }
                    let set = objects::select_region(
                        lowering,
                        scope,
                        objects::Region::Battlefield,
                        filter,
                    )?;
                    Some(objects::Objects::Set(
                        set,
                        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                    ))
                } else {
                    None
                };
                let players = match players {
                    ProtectedPlayers::None
                    | ProtectedPlayers::Chosen
                    | ProtectedPlayers::Enchanted => None,
                    ProtectedPlayers::Controller => {
                        Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                    }
                    ProtectedPlayers::Each => Some(ir::PlayerSet::All),
                    ProtectedPlayers::Opponents => {
                        Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
                    }
                };
                (set, players)
            }
            Recipients::Any | Recipients::Bound(_) | Recipients::PlayerAndTheirs { .. } => {
                return Ok(false);
            }
        };
        let visited = players
            .map(|players| players::visited_players(lowering, scope, &players))
            .transpose()?;
        // The amount is read once, before the first effect (rule 608.2h).
        let amount = amount_register(lowering, scope, amount)?;
        let none = ProtectedPlayers::None;
        match set {
            Some(objects::Objects::One(object)) => {
                self.emit(scope, source, none, Side::Bound(object), amount, false);
            }
            Some(objects::Objects::Set(set, maximum)) => {
                objects::for_each_selected(lowering, scope, set, maximum, |_, scope, object| {
                    self.emit(scope, source, none, Side::Bound(object), amount, false);
                    Ok(())
                })?;
            }
            None => {}
        }
        if let Some(visited) = visited {
            players::each_player(
                scope,
                visited,
                players::Timing::TurnOrder,
                |scope, player| {
                    let player = objects::as_target(scope, player);
                    self.emit(scope, source, none, Side::Bound(player), amount, false);
                },
            );
        }
        Ok(true)
    }
}

#[cfg(test)]
mod chosen_source_tests;
