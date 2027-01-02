//! Owner of `ir::Expr`.

use oracle_ir_grammar::model::visit::{Visitor, Walk};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, Capability, ObjectQuality, Operation, QueryKind, RegionKind, Register, ValueType,
};

use super::bindings::{EventAmount, EventPlayer, Scope};
use super::context::{Lowered, Lowering, NodeCapability, PathStep, Refused};

mod counter_count;
pub(super) use counter_count::counts_event_counters;

/// Expose the base count and scalar separately for cost adjustments.
/// Other expression kinds require their own evaluation program.
pub(super) fn scaled_object_count(amount: &ir::Expr) -> Option<(u32, &ir::ObjectSet)> {
    let (units, expression) = super::casting::scaled(amount)?;
    let ir::Expr::CountObjects(objects) = expression else {
        return None;
    };
    Some((units, objects))
}
pub(in crate::oracle_node) mod number_functions;
pub(super) mod object_property;
mod player_number;
mod presence;
mod record_numbers;
mod unlowered;

/// Read the intersection once per evaluation, using the original source
/// and observed object even when either has left (rules 607.2d and 608.2h).
pub(super) fn matching_colors(scope: &mut Scope, source: Register, object: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::MatchingChosenColors,
        inputs: vec![source, object],
    });
    out
}

/// The deployed name-group action counts controlled battlefield artifacts.
pub(super) fn controlled_artifact_name_group(expr: &ir::Expr) -> bool {
    let ir::Expr::LargestSharedGroup {
        objects,
        property: ir::DistinctProperty::Names,
    } = expr
    else {
        return false;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects.as_ref()
    else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Artifact)))
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
}

/// Count the creatures that went from the battlefield to exile by the loop
/// player's previous control.
pub(super) fn previous_controller_count(amount: &ir::Expr, result: u32, binding: u32) -> bool {
    let ir::Expr::CountObjects(objects) = amount else {
        return false;
    };
    let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::AllOf(parts),
    } = objects.as_ref()
    else {
        return false;
    };
    matches!(objects.as_ref(), ir::ObjectSet::TransitionWhere {
            result: id,
            phase: ir::ObjectPhase::Before,
            from: Some(ir::EventZone::Battlefield),
            to: Some(ir::EventZone::Exile),
        } if id.0 == result)
        && parts.len() == 2
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Bound(id))) if id.0 == binding))
}

pub(super) fn observed_creature_count(expr: &ir::Expr) -> Option<u32> {
    let ir::Expr::CountObjects(objects) = expr else {
        return None;
    };
    super::objects::observed_creature_cards(objects)
}

/// The deployed turn-start capture counts exactly the active player's untapped
/// lands, before any turn-based actions. It cannot answer a live count.
fn turn_start_untapped_lands(value: &ir::Expr) -> bool {
    let ir::Expr::CountObjects(objects) = value else {
        return false;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|f| matches!(f, ir::ObjectFilter::CardType(CardType::Land)))
        && filters.iter().any(|f| matches!(f, ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::EventSubject))))
        && filters.iter().any(|f| matches!(f, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Tapped)))
}

/// A fixed nonnegative addition to the original proposed event amount.
pub(super) fn event_amount_increase(expr: &ir::Expr) -> Option<u32> {
    let ir::Expr::Add(left, right) = expr else {
        return None;
    };
    let ((ir::Expr::EventAmount, ir::Expr::Constant(amount))
    | (ir::Expr::Constant(amount), ir::Expr::EventAmount)) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    u32::try_from(*amount).ok()
}

/// "Twice that much": the factor of the event's amount.
pub(super) fn event_amount_factor(expr: &ir::Expr) -> Option<u32> {
    let ir::Expr::Multiply(left, right) = expr else {
        return None;
    };
    let ((ir::Expr::EventAmount, ir::Expr::Constant(factor))
    | (ir::Expr::Constant(factor), ir::Expr::EventAmount)) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    u32::try_from(*factor).ok().filter(|factor| *factor > 1)
}

/// The same this-turn death count supplies resolution amounts, entry
/// counters, and the condition for a fixed entry bonus (rule 700.4).
pub(super) fn creature_deaths(expr: &ir::Expr) -> bool {
    matches!(expr, ir::Expr::EventHistory {
        event,
        measure: ir::HistoryMeasure::Occurrences,
        window: ir::HistoryWindow::ThisTurn,
    } if matches!(event.as_ref(), ir::EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::CardType(CardType::Creature),
    }))
}

/// Resolve type, player relation and token status independently. More
/// operands or a second player relation need a different filter contract.
fn death_filter(event: &ir::EventSpec) -> Option<vizier_rules::CreatureDeathFilter> {
    use vizier_rules::CreatureDeathFilter as Filter;
    let ir::EventSpec::ZoneChange {
        from: Some(ir::EventZone::Battlefield),
        to: ir::EventZone::Graveyard,
        objects: ir::ObjectFilter::AllOf(parts),
    } = event
    else {
        return None;
    };
    let (mut creature, mut nontoken, mut relation) = (false, false, None);
    for part in parts {
        match part {
            ir::ObjectFilter::CardType(CardType::Creature) if !creature => creature = true,
            ir::ObjectFilter::Not(inner)
                if !nontoken && matches!(inner.as_ref(), ir::ObjectFilter::Token) =>
            {
                nontoken = true;
            }
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController,
            )) if relation.is_none() => relation = Some(Filter::Controlled),
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
                if relation.is_none() =>
            {
                relation = Some(Filter::Owned);
            }
            ir::ObjectFilter::ExiledWith(_)
            | ir::ObjectFilter::Primitive { .. }
            | ir::ObjectFilter::Condition(_)
            | ir::ObjectFilter::Cast { .. }
            | ir::ObjectFilter::EnteredFrom(_)
            | ir::ObjectFilter::HasKeywordFamily(_)
            | ir::ObjectFilter::TargetsAny(_)
            | ir::ObjectFilter::OnStack(_)
            | ir::ObjectFilter::AbilityOf(_)
            | ir::ObjectFilter::HasActivatedAbility(_)
            | ir::ObjectFilter::InSet(_)
            | ir::ObjectFilter::Name(_)
            | ir::ObjectFilter::InZone(_)
            | ir::ObjectFilter::BlockedByObject(_)
            | ir::ObjectFilter::AttackingDefender(_)
            | ir::ObjectFilter::Chosen(_)
            | ir::ObjectFilter::IsCard
            | ir::ObjectFilter::Any
            | ir::ObjectFilter::AllOf(_)
            | ir::ObjectFilter::AnyOf(_)
            | ir::ObjectFilter::Not(_)
            | ir::ObjectFilter::CardType(_)
            | ir::ObjectFilter::Supertype(_)
            | ir::ObjectFilter::Subtype(_)
            | ir::ObjectFilter::Color(_)
            | ir::ObjectFilter::Colorless
            | ir::ObjectFilter::HasKeyword(_)
            | ir::ObjectFilter::ControlledBy(_)
            | ir::ObjectFilter::OwnedBy(_)
            | ir::ObjectFilter::SameObject(_)
            | ir::ObjectFilter::SharesNameWith(_)
            | ir::ObjectFilter::Property { .. }
            | ir::ObjectFilter::Counters { .. }
            | ir::ObjectFilter::Token
            | ir::ObjectFilter::Tapped
            | ir::ObjectFilter::Attacking
            | ir::ObjectFilter::Blocking
            | ir::ObjectFilter::Modified
            | ir::ObjectFilter::DamagedBy(_)
            | ir::ObjectFilter::Shares { .. }
            | ir::ObjectFilter::SharesNameWithAny(_)
            | ir::ObjectFilter::SharesNameWithAnother(_)
            | ir::ObjectFilter::DealtExcessBy(_)
            | ir::ObjectFilter::ArrivedThisTurn { .. }
            | ir::ObjectFilter::MadeBy(_)
            | ir::ObjectFilter::SharesWithAny { .. }
            | ir::ObjectFilter::SharesWithEach { .. }
            | ir::ObjectFilter::WasAttachedTo(_)
            | ir::ObjectFilter::State(_)
            | ir::ObjectFilter::AttachedTo(_)
            | ir::ObjectFilter::BlockingObject(_)
            | ir::ObjectFilter::NthCast { .. }
            | ir::ObjectFilter::KickedWith(_)
            | ir::ObjectFilter::HasAttached(_)
            | ir::ObjectFilter::AttachedToPlayer(_)
            | ir::ObjectFilter::Extreme { .. }
            | ir::ObjectFilter::ManaSpentFrom(_)
            | ir::ObjectFilter::SharesColorWith(_)
            | ir::ObjectFilter::ChosenFilter
            | ir::ObjectFilter::SharesColorWithAny(_)
            | ir::ObjectFilter::History { .. }
            | ir::ObjectFilter::ManaSpent { .. }
            | ir::ObjectFilter::AlternateCostPaid(_)
            | ir::ObjectFilter::ManaCostIs(_)
            | ir::ObjectFilter::ManaSymbolInCost(_)
            | ir::ObjectFilter::BlockingAny(_)
            | ir::ObjectFilter::BlockedByAny(_)
            | ir::ObjectFilter::PairedWith(_)
            | ir::ObjectFilter::BandedWith(_)
            | ir::ObjectFilter::AttachedCount { .. }
            | ir::ObjectFilter::ProtectedBy(_)
            | ir::ObjectFilter::NameFirstPrintedIn(_)
            | ir::ObjectFilter::InStartingDeck(_)
            | ir::ObjectFilter::CanTargetOnly(_)
            | ir::ObjectFilter::WouldDestroy(_)
            | ir::ObjectFilter::TargetableBy(_)
            | ir::ObjectFilter::CouldEnchant(_)
            | ir::ObjectFilter::CouldProduce(_)
            | ir::ObjectFilter::CouldProduceManaOf(_)
            | ir::ObjectFilter::ExiledBy { .. }
            | ir::ObjectFilter::Noted(_)
            | ir::ObjectFilter::ChosenBy { .. }
            | ir::ObjectFilter::ChosenOn { .. }
            | ir::ObjectFilter::DraftNoted(_)
            | ir::ObjectFilter::InPile(_)
            | ir::ObjectFilter::InSector(_)
            | ir::ObjectFilter::NthChosen(_)
            | ir::ObjectFilter::AttackingSame(_)
            | ir::ObjectFilter::CastFromAmong(_)
            | ir::ObjectFilter::SharesTypeFrom { .. }
            | ir::ObjectFilter::SameCard(_)
            | ir::ObjectFilter::SharesMostCommonColor(_)
            | ir::ObjectFilter::TargetCount(..)
            | ir::ObjectFilter::MostCommonCreatureTypeIn(_)
            | ir::ObjectFilter::SharesColorWithMana(_)
            | ir::ObjectFilter::ManaCostPayableWith(_)
            | ir::ObjectFilter::TargetedBy(_)
            | ir::ObjectFilter::ColorOutsideCommanderIdentity(_)
            | ir::ObjectFilter::CouldBeEnchantedBy(_)
            | ir::ObjectFilter::CreatedWith(_)
            | ir::ObjectFilter::AssimilatedWith(_)
            | ir::ObjectFilter::CommanderOf(_)
            | ir::ObjectFilter::NameMatches(_)
            | ir::ObjectFilter::RepresentsCharacter(_)
            | ir::ObjectFilter::PrintingHas(_)
            | ir::ObjectFilter::CastPaymentParticipant { .. }
            | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
            | ir::ObjectFilter::RepresentsAnimal(_)
            | ir::ObjectFilter::RepresentsCharacterTrait(_)
            | ir::ObjectFilter::NameFromChoice(_)
            | ir::ObjectFilter::IllustratedByChoice(_)
            | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
            | ir::ObjectFilter::HasReminderText
            | ir::ObjectFilter::MatchesAnyCreatureType { .. }
            | ir::ObjectFilter::ControlledContinuouslySince { .. }
            | ir::ObjectFilter::HasDefinedCharacteristics
            | ir::ObjectFilter::HasBasicLandType => return None,
        }
    }
    match (creature, relation, nontoken) {
        (true, None, true) => Some(Filter::Nontoken),
        (true, Some(Filter::Controlled), true) => Some(Filter::ControlledNontoken),
        (true, Some(Filter::Owned), true) => Some(Filter::OwnedNontoken),
        (true, Some(relation), false) => Some(relation),
        _ => None,
    }
}

/// The number is relative to the player performing this action. A
/// composite that does not bind its actor refuses any unbound read.
pub(super) fn reads_actor(expr: &ir::Expr) -> bool {
    if let ir::Expr::Divide { numerator, .. } = expr {
        return reads_actor(numerator);
    }
    if let ir::Expr::Add(a, b)
    | ir::Expr::Subtract(a, b)
    | ir::Expr::Multiply(a, b)
    | ir::Expr::Minimum(a, b)
    | ir::Expr::Maximum(a, b) = expr
    {
        return reads_actor(a) || reads_actor(b);
    }
    // A count that names the acting player is one count for each of them. A
    // draw or a life change moves only what its own member has.
    if let ir::Expr::CountObjects(set) = expr {
        let mut actor = NamesActor(false);
        set.walk(&mut actor);
        return actor.0;
    }
    // A history of the acting player is one total for each of them.
    if let ir::Expr::EventHistory { event, .. } = expr {
        return matches!(
            event.as_ref(),
            ir::EventSpec::Player {
                players: ir::PlayerSet::One(ir::PlayerRef::Acting),
                ..
            }
        );
    }
    matches!(
        expr,
        ir::Expr::PlayerNumber {
            player: ir::PlayerRef::Acting,
            ..
        }
    )
}

/// Whether a set names the player who performs the action.
struct NamesActor(bool);

impl Visitor for NamesActor {
    fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
        self.0 |= matches!(player, ir::PlayerRef::Acting);
        !self.0
    }
}

/// Rule 608.2h. The value is determined once, where its instruction stands.
/// Later amounts read that register even when intervening instructions
/// change the game state.
pub(super) fn bind_number(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    value: &ir::Expr,
) -> Lowered<()> {
    // One result names one instruction, so a second number under it has no
    // reader.
    let Some(result) = scope.result.filter(|id| bound(scope, *id).is_none()) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a bound value with no instruction to hold it"),
        ));
    };
    if super::meld::count_attackers(lowering, scope, result, value) {
        return Ok(());
    }
    let register = lowering.field("value", |lowering| lower_int(lowering, scope, value))?;
    // Only a public walk's own stopping card can supply a numeric capture
    // for a reflexive reveal. Keep the set register to prove the identity
    // of that observation even after a later instruction moves the card.
    let revealed = if let ir::Expr::ObjectProperty {
        object: ir::ObjectRef::Query { objects, index: 0 },
        property: ir::Property::ManaValue,
        information: ir::Information::CurrentOrLastKnown,
    } = value
        && matches!(objects.as_ref(), ir::ObjectSet::Matching { .. })
    {
        super::card_sets::stopped_at(scope, objects)
    } else {
        None
    };
    scope.bound_numbers.push(super::bindings::BoundNumber {
        result,
        value: register,
        signed: may_be_negative(scope, value),
        revealed,
    });
    Ok(())
}

/// Both proposals must consume the same numbered value. The caller
/// supplies the producer and checks the preceding instructions.
pub(crate) fn bound_draw_and_loss(body: &ir::Program) -> Option<(&[ir::Instruction], &ir::Expr)> {
    use ir::{Expr, Instruction::Effect, Operation, PlayerRef, PlayerSet};
    let [
        prefix @ ..,
        Effect {
            result,
            operation: Operation::BindValue { value },
        },
        Effect {
            operation:
                Operation::Draw {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::BoundValue(cards),
                },
            ..
        },
        Effect {
            operation:
                Operation::LoseLife {
                    players: PlayerSet::One(PlayerRef::AbilityController),
                    amount: Expr::BoundValue(life),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    (result.0 == cards.0 && result.0 == life.0).then_some((prefix, value))
}

/// A static contribution can count the source's counters or the counters
/// held by opponents of its controller. The recipient of the contribution
/// is independent of this operand.
pub(super) fn static_counter_measure(
    expr: &ir::Expr,
) -> Option<(crate::CounterKind, crate::ability_spec::CounterCountSource)> {
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(kind),
        information: ir::Information::CurrentOrLastKnown,
    } = expr
    else {
        return None;
    };
    let counter = super::vocabulary::resolved_counter(kind)?;
    let source = if matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        crate::ability_spec::CounterCountSource::Source
    } else if matches!(
        recipients.as_ref(),
        ir::Recipients::Players(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController))
    ) {
        crate::ability_spec::CounterCountSource::Opponents
    } else {
        return None;
    };
    Some((counter, source))
}

/// Read the casting-payment snapshot supplied by a spell-cast trigger.
/// The frame must supply an integer captured at the event, not a live spell
/// query: the triggering spell may have moved or been copied (601.2h).
pub(crate) fn lower_trigger_mana_spent(
    lowering: &mut Lowering,
    expr: &ir::Expr,
    captured_payment: Option<Register>,
) -> Lowered<Register> {
    if spell_payment_measure(expr).is_some() {
        return captured_payment
            .filter(|value| value.value_type == ValueType::Int)
            .ok_or_else(|| {
                lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Binding("triggering spell payment"),
                )
            });
    }
    Err(lowering.refuse(
        "Expr",
        expr,
        NodeCapability::Engine("colored mana spent on the spell of an event"),
    ))
}

/// The register holding an integer expression's value.
/// A delayed value that reads one particular prevention result.
pub(super) fn prevention_receipt(expr: &ir::Expr) -> Option<u32> {
    if let ir::Expr::DamagePreventedBy(result) = expr {
        Some(result.0)
    } else {
        None
    }
}

/// The one parameter of the prevented amount.
pub(super) fn prevented_amount(scope: &mut Scope, result: u32) -> Register {
    if let EventAmount::Prevented {
        read: Some(amount), ..
    } = scope.damage_amount
    {
        return amount;
    }
    let amount = scope.emitter.parameter(ValueType::Int);
    scope.damage_amount = EventAmount::Prevented {
        result,
        read: Some(amount),
    };
    amount
}

/// The kick count of the source: the resolving spell reads its own
/// announcement, and an entry reads the captured count (rule 702.33e).
fn times_kicked(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: &ir::ObjectRef,
) -> Lowered<Register> {
    // "The number of times that spell was kicked": the spell of the cast
    // trigger, as it is or last was on the stack.
    if matches!(
        object,
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject
    ) && scope.subject_role == super::event_subject::Role::CastSpell
    {
        let spell = super::next_spell::changed_spell(lowering, scope, object)?;
        scope.emitter.require(Capability::StateQuery);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectTimesKicked,
            inputs: vec![spell],
        });
        return Ok(out);
    }
    if !matches!(object, ir::ObjectRef::Source) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("record of the kicker count at entry"),
        ));
    }
    if scope.source_entry {
        return Ok(*scope
            .times_kicked
            .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)));
    }
    // An entry operation reads the kicks of the entering spell.
    if scope.resolution != super::bindings::Resolution::Spell && !lowering.entry_operation {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("record of the kicker count at entry"),
        ));
    }
    scope.emitter.require(Capability::StateQuery);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::SpellTimesKicked,
        inputs: Vec::new(),
    });
    Ok(out)
}

/// The number of counters that an earlier cost or payment removed from the source.
fn removed_counter_quantity(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    payment: &ir::PaymentRef,
    component: &[u32],
) -> Lowered<Register> {
    // The source removal producer admits one top-level cost part.
    if let ir::PaymentRef::Resolution(result) = payment
        && component == [0]
        && let Some((receipt, value)) = &mut scope.removed_counter_count
        && *receipt == result.0
    {
        return Ok(*value.get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)));
    }
    // The payer removed as many as the announced X.
    if matches!(payment, ir::PaymentRef::Activation)
        && let Some(part) = lowering.counter_x_part
        && *component == [part]
        && let Some(x) = scope.announced_x()
    {
        return Ok(x);
    }
    // The one removal of an earlier payment instruction.
    if let ir::PaymentRef::Resolution(result) = payment
        && component == [0]
        && let Some(out) = removed_number(scope, result.0)
    {
        return Ok(out);
    }
    Err(lowering.refuse(
        "Expr",
        expr,
        NodeCapability::Engine("number of counters that this payment removed"),
    ))
}

/// The number of counters of one kind, or of any kind, on the recipients.
fn counters_on(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    recipients: &ir::Recipients,
    kind: Option<&oracle_ir::counter::CounterKind>,
) -> Lowered<Register> {
    let counter = kind
        .map(|kind| {
            lowering.field("kind", |lowering| {
                super::vocabulary::counter_kind(lowering, kind)
            })
        })
        .transpose()?;
    counter_count::lower(lowering, scope, expr, recipients, counter)
}

/// A value of the game that this scope can read. `None` leaves the value to
/// the refusal that names it.
fn game_value(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    value: &ir::GameValue,
) -> Option<Lowered<Register>> {
    match value {
        // An activated ability that pays no life reads the amount that its
        // source recorded as it entered.
        ir::GameValue::LifePaid
            if scope.life_paid.is_none()
                && scope.resolution == super::bindings::Resolution::Activated =>
        {
            Some(entry_life_paid(lowering, scope, expr))
        }
        ir::GameValue::LifePaid => scope.life_paid.as_ref().map(|paid| Ok(paid.amount)),
        ir::GameValue::MostDiscardedThisWay => scope.most_discarded.map(Ok),
        ir::GameValue::PlayersWhoLost => {
            Some(super::player_facts::players_who_lost(lowering, scope, expr))
        }
        ir::GameValue::WinningBid => scope.winning_bid.map(|(_, value)| Ok(value)),
        ir::GameValue::Stake
        | ir::GameValue::LifeLostThisWay
        | ir::GameValue::ManaPaidThisWay
        | ir::GameValue::ResolutionsThisTurn
        | ir::GameValue::ExcessDamageThisWay
        | ir::GameValue::ManaLostThisWay
        | ir::GameValue::EachValue => None,
    }
}

pub fn lower_int(lowering: &mut Lowering, scope: &mut Scope, expr: &ir::Expr) -> Lowered<Register> {
    if let Some(register) = super::kept_number::read(lowering, scope, expr)
        .or_else(|| super::receipt_value::read(lowering, scope, expr))
    {
        return Ok(register);
    }
    if let Some(total) = super::die_roll::modified(lowering, scope, expr) {
        return total;
    }
    if let ir::Expr::Game(value) = expr
        && let Some(read) = game_value(lowering, scope, expr, value)
    {
        return read;
    }
    match expr {
        ir::Expr::Votes(option) => super::voting::count(lowering, scope, option),
        ir::Expr::CountCoinOutcomes { source, outcome } => {
            super::coin_receipt::count(lowering, scope, expr, source, outcome)
        }
        ir::Expr::BoundValue(result) => lower_bound_value(lowering, scope, expr, result.0),
        ir::Expr::Performed(result)
            if let Some(paid) = scope
                .life_paid
                .filter(|paid| paid.receipt == Some(result.0)) =>
        {
            Ok(paid.amount)
        }
        ir::Expr::Performed(result) | ir::Expr::PerformedTotal(result)
            if scope.paid_amounts.contains_key(&result.0) =>
        {
            scope
                .paid_amounts
                .get(&result.0)
                .copied()
                .ok_or_else(|| unsupplied(lowering, expr))
        }
        ir::Expr::Performed(result) | ir::Expr::PerformedTotal(result)
            if scope.joined_payment == Some(result.0) =>
        {
            super::join_forces::total(scope, result.0).ok_or_else(|| unsupplied(lowering, expr))
        }
        ir::Expr::Performed(result) | ir::Expr::DamagePreventedBy(result)
            if matches!(
                scope.damage_amount,
                EventAmount::Prevented { result: id, .. } if id == result.0
            ) =>
        {
            Ok(prevented_amount(scope, result.0))
        }
        ir::Expr::Performed(result) => scope
            .variable_payment
            .filter(|(id, _, _)| *id == result.0)
            .map(|(_, _, amount)| amount)
            .or_else(|| super::performed::amount(scope, result.0))
            .ok_or_else(|| {
                lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Engine("no record of the performed amount of this instruction"),
                )
            }),
        ir::Expr::ExcessDamage { result, to } => {
            super::damage_results::excess(lowering, scope, expr, result.0, to)
        }
        ir::Expr::Constant(value) => Ok(scope.emitter.constant(*value)),
        ir::Expr::AsOf {
            moment: ir::Moment::Cast(ir::ObjectRef::EventSubject),
            value,
        } => super::prior_casts::lower(lowering, scope, expr, value),
        ir::Expr::AsOf {
            moment: ir::Moment::TurnBegan,
            value,
        } if turn_start_untapped_lands(value) => turn_start_lands(lowering, scope, expr),
        ir::Expr::CastX(object) => match (object, scope.source_cast_x) {
            // The entry amount program takes X as a parameter.
            (ir::ObjectRef::Source, Some(x)) => Ok(x),
            (object, _) => {
                object_property::lower(lowering, scope, expr, object, &ir::Property::SpellX)
            }
        },
        ir::Expr::TimesKicked(object) => times_kicked(lowering, scope, expr, object),
        ir::Expr::TimesMutated(object) => {
            object_property::times_mutated(lowering, scope, expr, object)
        }
        ir::Expr::EventAmount => event_amount(lowering, scope, expr),
        ir::Expr::AnnouncedX => super::paid_x::read(lowering, scope, expr),
        ir::Expr::EventActivationX if lowering.paid_x => super::paid_x::read(lowering, scope, expr),
        ir::Expr::ObjectProperty { .. } | ir::Expr::Earlier { .. }
            if let Some(read) = super::cost_options::witness_read(lowering, scope, expr) =>
        {
            read
        }
        ir::Expr::ObjectProperty {
            object,
            property,
            information: ir::Information::CurrentOrLastKnown,
        } => object_property::lower(lowering, scope, expr, object, property),
        ir::Expr::Earlier { .. } => earlier_measure(lowering, scope, expr),
        ir::Expr::CountCounters {
            recipients,
            kind,
            information: ir::Information::CurrentOrLastKnown,
        } => counters_on(lowering, scope, expr, recipients, kind.as_ref()),
        ir::Expr::StartingLife(player) => {
            let player = super::players::lower_player(lowering, scope, player)?;
            scope.emitter.require(Capability::StateQuery);
            Ok(query_int(scope, QueryKind::PlayerStartingLife, player))
        }
        ir::Expr::PlayerNumber { player, number } => {
            if let Some(chosen) = super::secret_number::of_member(scope, player, number) {
                return Ok(chosen);
            }
            player_number::lower(lowering, scope, expr, player, number)
        }
        ir::Expr::AmongPlayers {
            players,
            number,
            aggregation,
        } => super::player_extreme::among(lowering, scope, expr, players, number, aggregation),
        ir::Expr::EventHistory { .. } if object_property::command_casts_of(expr).is_some() => {
            match object_property::command_casts_of(expr) {
                Some(object) => object_property::command_casts(lowering, scope, expr, object),
                None => Err(lowering.refuse("Expr", expr, unlowered::gap(expr))),
            }
        }
        ir::Expr::EventHistory {
            event,
            measure,
            window,
        } if super::player_facts::counts(event, measure, window) => {
            super::player_facts::count(lowering, scope, expr, event, measure, window)
        }
        ir::Expr::EventHistory {
            event,
            measure,
            window: ir::HistoryWindow::ThisTurn,
        } if super::filtered_history::damage_dealt::takes(event, measure) => {
            super::filtered_history::damage_dealt::lower(lowering, scope, expr, event, measure)
        }
        // "Where X is that excess damage" (rule 120.10).
        ir::Expr::EventHistory {
            event,
            measure,
            window,
        } if super::excess_history::takes(event, measure, window) => {
            super::excess_history::of_damaged(scope)
                .ok_or_else(|| lowering.refuse("Expr", expr, unlowered::gap(expr)))
        }
        // Rules 120.4b–d and 608.2h. The history records actual damage,
        // independent of its results. Read it before this program can
        // change that history and never rescan it inside a player loop.
        ir::Expr::EventHistory {
            event,
            measure: ir::HistoryMeasure::TotalAmount,
            window: ir::HistoryWindow::ThisTurn,
        } if scope.loop_player.is_none() && scope.acting_player.is_none() => {
            turn_total(lowering, scope, expr, event)
        }
        ir::Expr::EventHistory {
            event,
            measure: ir::HistoryMeasure::Occurrences,
            window: window @ (ir::HistoryWindow::ThisTurn | ir::HistoryWindow::ThisCombat),
        } if matches!(window, ir::HistoryWindow::ThisTurn)
            || super::filtered_history::combat_attacks::takes(event) =>
        {
            occurrences(lowering, scope, expr, event, window)
        }
        ir::Expr::EventHistory {
            event,
            measure: measure @ (ir::HistoryMeasure::Property(..) | ir::HistoryMeasure::Distinct(_)),
            window: ir::HistoryWindow::ThisTurn,
        } => super::filtered_history::count(lowering, scope, expr, event, measure),
        ir::Expr::PartySize(ir::PlayerRef::AbilityController)
            if scope.loop_player.is_none()
                && scope.acting_player.is_none()
                && (scope.emitter.reading_initial_state()
                    || scope.emitter.effects().all(leaves_party)) =>
        {
            let player = scope.controller();
            scope.emitter.require(Capability::StateQuery);
            Ok(query_int(scope, QueryKind::PlayerPartySize, player))
        }
        ir::Expr::CountPlayers(players) => lowering.field("CountPlayers", |lowering| {
            count_players(lowering, scope, expr, players)
        }),
        ir::Expr::Aggregate {
            objects,
            property,
            aggregation,
        } => super::aggregate::lower(lowering, scope, objects, property, aggregation),
        ir::Expr::CountDistinct { objects, property } => {
            count_distinct(lowering, scope, expr, objects, property)
        }
        ir::Expr::LargestSharedGroup { objects, property } => {
            super::aggregate::largest_group(lowering, scope, expr, objects, property)
        }
        ir::Expr::CountManaSymbols { objects, colors } => lowering
            .field("CountManaSymbols", |lowering| {
                mana_symbols(lowering, scope, expr, objects, colors)
            }),
        ir::Expr::ManaSpent {
            object: ir::ObjectRef::EventSubject,
            ..
        } => subject_mana_spent(lowering, scope, expr),
        ir::Expr::ManaSpent { .. } => super::spent_mana::lower(lowering, scope, expr),
        ir::Expr::ManaSpentFrom { object, sources } => {
            super::spent_mana::from_sources(lowering, scope, expr, object, sources)
        }
        ir::Expr::ConvokeCount(object) => {
            super::spent_mana::convokers(lowering, scope, expr, object)
        }
        ir::Expr::CountObjects(objects) => {
            if let Some(moved) = super::performed::count(scope, objects) {
                return Ok(moved);
            }
            lowering.field("CountObjects", |lowering| count(lowering, scope, objects))
        }
        ir::Expr::Add(left, right) => {
            binary(lowering, scope, ("Add", left, right), |out, left, right| {
                Operation::CheckedAdd { out, left, right }
            })
        }
        ir::Expr::Subtract(left, right) => binary(
            lowering,
            scope,
            ("Subtract", left, right),
            |out, left, right| Operation::CheckedSubtract { out, left, right },
        ),
        ir::Expr::Multiply(left, right) => binary(
            lowering,
            scope,
            ("Multiply", left, right),
            |out, left, right| Operation::CheckedMultiply { out, left, right },
        ),
        ir::Expr::Maximum(left, right) => extrema(lowering, scope, left, right, Extremum::Maximum),
        ir::Expr::Minimum(left, right) => extrema(lowering, scope, left, right, Extremum::Minimum),
        // The printed denominator must be provably positive. Retain
        // signed intermediates and the specified rounding (107.1a–b).
        ir::Expr::Divide {
            numerator,
            denominator,
            rounding,
        } => divide(lowering, scope, (numerator, denominator, rounding)),
        ir::Expr::PaidCountersRemoved { payment, component }
            if lowering
                .counted_part
                .is_some_and(|part| part.named(payment, component)) =>
        {
            scope.announced_x().ok_or_else(|| {
                lowering.refuse(
                    "Expr",
                    expr,
                    NodeCapability::Engine("an X that this program does not hold"),
                )
            })
        }
        ir::Expr::PaidCountersRemoved { payment, component } => {
            removed_counter_quantity(lowering, scope, expr, payment, component)
        }
        ir::Expr::CountersRemoved(result) => removed_number(scope, result.0).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("no receipt of how many counters this removal took"),
            )
        }),
        ir::Expr::DieResult(result) => super::die_roll::read(lowering, scope, expr, result.0),
        ir::Expr::DieResultAt { result, index } => {
            super::die_roll::read_ordered(lowering, scope, expr, result.0, *index)
        }
        ir::Expr::Dice(measure) => super::die_roll::measure(lowering, scope, expr, measure),
        ir::Expr::TimesResolvedThisTurn | ir::Expr::Game(ir::GameValue::ResolutionsThisTurn) => {
            record_numbers::resolutions(lowering, scope, expr)
        }
        ir::Expr::AbilitiesAmong { abilities, objects } => {
            presence::abilities(lowering, scope, expr, abilities, objects)
        }
        ir::Expr::Exponentiate(base, exponent) => {
            number_functions::power(lowering, scope, base, exponent)
        }
        ir::Expr::Conditional {
            condition,
            then,
            otherwise,
        } => number_functions::conditional(lowering, scope, condition, then, otherwise),
        ir::Expr::ChosenNumber => {
            if let Some(register) = scope.chosen_number {
                super::listed_choice::read(scope, register);
                Ok(register)
            } else {
                Err(lowering.refuse("Expr", expr, unlowered::gap(expr)))
            }
        }
        ir::Expr::ChosenColorsOf(ir::ObjectRef::EventSubject)
            if lowering.entry_value == Some(super::replacement::EntryChoice::ColorPair)
                && scope.subject_role == super::event_subject::Role::CastSpell
                && scope.resolution == super::bindings::Resolution::Triggered =>
        {
            let source = scope
                .bindings
                .source_characteristics(&mut scope.emitter)
                .ok_or_else(|| lowering.refuse("Expr", expr, unlowered::gap(expr)))?;
            let spell = super::event_subject::cast_spell(scope);
            Ok(matching_colors(scope, source, spell))
        }
        ir::Expr::DistributedShare(..)
        | ir::Expr::DistributionUpTo(..)
        | ir::Expr::EventHistory { .. }
        | ir::Expr::Primitive { .. }
        | ir::Expr::AsOf { .. }
        | ir::Expr::TurnNumber
        | ir::Expr::EventActivationX
        | ir::Expr::ObjectProperty {
            information: ir::Information::Captured(..),
            ..
        }
        | ir::Expr::CountCounters {
            information: ir::Information::Captured(..),
            ..
        }
        | ir::Expr::ChosenParity
        | ir::Expr::PartySize(..)
        | ir::Expr::TimesActivatedThisTurn
        | ir::Expr::ChosenPowerToughness { .. }
        | ir::Expr::Stickers { .. }
        | ir::Expr::Noted { .. }
        | ir::Expr::Game(..)
        | ir::Expr::Difference(..)
        | ir::Expr::DamageBy(..)
        | ir::Expr::AdditionalCostPaid(..)
        | ir::Expr::DraftNoted { .. }
        | ir::Expr::ModesChosen(..)
        | ir::Expr::TurnsSinceForetold
        | ir::Expr::ChosenColorsOf(..)
        | ir::Expr::ManaOf { .. }
        | ir::Expr::CountersPaid { .. }
        | ir::Expr::SharedValues { .. }
        | ir::Expr::RepeatedCostsUnpaid { .. }
        | ir::Expr::ActivationCostSymbols(..)
        | ir::Expr::ClampedDamage(..)
        | ir::Expr::PerformedTotal(..)
        | ir::Expr::SharingWithAnother { .. }
        | ir::Expr::SurveilKeptOnTop(..)
        | ir::Expr::RequestedDrawCount { .. }
        | ir::Expr::DamagePreventedBy(..)
        | ir::Expr::CountersPlaced { .. }
        | ir::Expr::EventActivationCountersRemoved { .. }
        | ir::Expr::CountNameLetter { .. }
        | ir::Expr::CountDistinctCreatureTypesFrom { .. }
        | ir::Expr::CountCreatureTypeMatching { .. }
        | ir::Expr::EntryLifePaid(..) => Err(lowering.refuse("Expr", expr, unlowered::gap(expr))),
    }
}

fn earlier_measure(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Revealed,
        measure:
            ir::ObjectMeasure::Of(property)
            | ir::ObjectMeasure::Total(property)
            | ir::ObjectMeasure::Greatest(property),
        result: None,
        filter: None,
        by: None,
    } = expr
        && scope.payment_input == Some(super::payment_input::PaidObject::CastingRevealed)
    {
        return object_property::revealed(lowering, scope, expr, property);
    }
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Returned,
        measure: ir::ObjectMeasure::Count,
        result: None,
        filter: Some(filter),
        by: None,
    } = expr
        && matches!(
            filter.as_ref(),
            ir::ObjectFilter::State(ir::ObjectState::NonBasicLandType)
        )
        && let Some(object) = super::payment_input::returned_activation_before(scope)
    {
        return returned_nonbasic_land_type(lowering, scope, expr, object);
    }
    if let ir::Expr::Earlier {
        what: ir::EarlierObjects::Devoured,
        measure: ir::ObjectMeasure::Count,
        result: None,
        filter,
        by: None,
    } = expr
    {
        return devoured(lowering, scope, expr, filter.as_deref());
    }
    super::milled_measure::earlier(lowering, scope, expr)
        .unwrap_or_else(|| Err(lowering.refuse("Expr", expr, unlowered::gap(expr))))
}

/// The refusal of a number that nothing in the program states.
fn unsupplied(lowering: &mut Lowering, expr: &ir::Expr) -> Refused {
    lowering.refuse(
        "Expr",
        expr,
        NodeCapability::Engine("a number that no event or instruction of this program supplies"),
    )
}

/// The register holding a bound integer result or offered X value.
fn lower_bound_value(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    result: u32,
) -> Lowered<Register> {
    if scope.offered_x == Some(result) {
        return scope
            .announced_x()
            .ok_or_else(|| lowering.refuse("Expr", expr, NodeCapability::Binding("offered X")));
    }
    bound(scope, result)
        .map(|binding| binding.value)
        .ok_or_else(|| unsupplied(lowering, expr))
}

/// The life that the source recorded as it entered.
fn entry_life_paid(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("record of the life paid"),
        )
    })?;
    let slot = scope.emitter.constant(0);
    let default = scope.emitter.constant(0);
    let amount = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: amount,
        kind: QueryKind::ObjectStoredInteger,
        inputs: vec![source, slot, default],
    });
    Ok(amount)
}

/// How many creatures the source devoured as it entered. The record is one
/// number, so it answers only for a face that devours creatures and a text
/// that counts creatures.
fn devoured(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    filter: Option<&ir::ObjectFilter>,
) -> Lowered<Register> {
    let creatures = matches!(filter, Some(ir::ObjectFilter::CardType(CardType::Creature)))
        && lowering
            .printed_face
            .as_ref()
            .is_some_and(|face| !face.entry.other_than_creatures);
    if !creatures {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("devoured permanents of one kind only"),
        ));
    }
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse("Expr", expr, NodeCapability::Engine("record of devoured"))
    })?;
    let slot = scope
        .emitter
        .constant(i64::from(vizier_content_magic::devour_count::SLOT));
    let default = scope.emitter.constant(0);
    let number = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: number,
        kind: QueryKind::ObjectStoredInteger,
        inputs: vec![source, slot, default],
    });
    Ok(number)
}

/// The untapped lands that the turn player had as the turn began.
fn turn_start_lands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if scope.resolution != super::bindings::Resolution::Triggered
        || !matches!(
            scope.event_player,
            EventPlayer::TurnPlayer | EventPlayer::Read(_)
        )
    {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Binding("turn-start land snapshot"),
        ));
    }
    Ok(*scope
        .turn_start_untapped_lands
        .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)))
}

/// The amount of the event, which the program takes as a parameter.
fn event_amount(lowering: &mut Lowering, scope: &mut Scope, expr: &ir::Expr) -> Lowered<Register> {
    match scope.damage_amount {
        EventAmount::Unavailable => Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("no record of the event amount at this observer"),
        )),
        EventAmount::Unstored(missing) => {
            Err(lowering.refuse("Expr", expr, NodeCapability::Engine(missing)))
        }
        EventAmount::Available | EventAmount::Counted => {
            let amount = scope.emitter.parameter(ValueType::Int);
            scope.damage_amount = EventAmount::Read(amount);
            Ok(amount)
        }
        EventAmount::Read(amount) => Ok(amount),
        EventAmount::Prevented { .. } => {
            Err(lowering.refuse("Expr", expr, NodeCapability::Binding("event amount")))
        }
        EventAmount::SeveralPlayers | EventAmount::PlayerCount(_) => Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("amount of one damage event with several damaged players"),
        )),
    }
}

/// The number of players of a set.
fn count_players(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    players: &ir::PlayerSet,
) -> Lowered<Register> {
    if let Some(count) = super::joint_step::opponents_who_could_not(scope, players) {
        return Ok(count);
    }
    if matches!(players, ir::PlayerSet::DamageRecipients) {
        match scope.damage_amount {
            EventAmount::SeveralPlayers => {
                let count = scope.emitter.parameter(ValueType::Int);
                scope.damage_amount = EventAmount::PlayerCount(count);
                return Ok(count);
            }
            EventAmount::PlayerCount(count) => return Ok(count),
            EventAmount::Unavailable
            | EventAmount::Available
            | EventAmount::Counted
            | EventAmount::Unstored(_)
            | EventAmount::Read(_)
            | EventAmount::Prevented { .. } => {}
        }
    }
    let ir::PlayerSet::OpponentsOf(player) = players else {
        return super::player_count::count(lowering, scope, players);
    };
    // One snapshot per effect (rule 608.2h). A per-player aggregate
    // would revisit the player ring for every member.
    if scope.loop_player.is_some() || scope.acting_player.is_some() {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("player count inside a player loop"),
        ));
    }
    let player = lowering.field("OpponentsOf", |lowering| {
        super::players::lower_player(lowering, scope, player)
    })?;
    scope.emitter.require(Capability::StateQuery);
    Ok(query_int(scope, QueryKind::OpponentCount, player))
}

/// The mana spent to cast the spell of the event.
fn subject_mana_spent(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if scope.subject_role == super::event_subject::Role::CastSpell {
        keep_measure(lowering, expr)?;
    }
    // The observed spell can leave the stack before resolution. Its
    // payment is an event fact, shared by every read of this expression.
    let payment = if scope.subject_role == super::event_subject::Role::CastSpell {
        Some(
            *scope
                .spell_payment
                .get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)),
        )
    } else {
        None
    };
    lower_trigger_mana_spent(lowering, expr, payment)
}

/// Keep the one number of the payment that the ability reads, because the
/// trigger captures one.
fn keep_measure(lowering: &mut Lowering, expr: &ir::Expr) -> Lowered<()> {
    let Some(measure) = spell_payment_measure(expr) else {
        return Ok(());
    };
    if lowering
        .spell_measure
        .replace(measure)
        .is_some_and(|other| other != measure)
    {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("two numbers of the payment of one triggering spell"),
        ));
    }
    Ok(())
}

/// The number of the payment of the observed spell that the expression is:
/// all its mana, its colored mana, or the colors of its mana (rule 601.2h).
fn spell_payment_measure(expr: &ir::Expr) -> Option<crate::TriggerCapture> {
    let ir::Expr::ManaSpent {
        object: ir::ObjectRef::EventSubject,
        filter: ir::SpentManaFilter {
            colors,
            snow: false,
        },
        aggregation,
    } = expr
    else {
        return None;
    };
    let count = matches!(aggregation, ir::SpentManaAggregation::Count);
    match colors {
        None if count => Some(crate::TriggerCapture::SpellManaSpent),
        None if matches!(aggregation, ir::SpentManaAggregation::DistinctColors) => {
            Some(crate::TriggerCapture::SpellColorsSpent)
        }
        Some(colors) if count && each_color(colors) => {
            Some(crate::TriggerCapture::SpellColoredManaSpent)
        }
        None | Some(_) => None,
    }
}

/// Whether the list names each of the five colors one time.
fn each_color(colors: &[ir::ManaColor]) -> bool {
    use ir::ManaColor::{Black, Blue, Green, Red, White};
    colors.len() == 5
        && [White, Blue, Black, Red, Green]
            .iter()
            .all(|color| colors.contains(color))
}

/// A division by a printed number. Retain signed intermediates and the
/// printed rounding (rules 107.1a and 107.1b).
fn divide(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (numerator, denominator, rounding): (&ir::Expr, &ir::Expr, &ir::Rounding),
) -> Lowered<Register> {
    let ir::Expr::Constant(amount @ 1..) = denominator else {
        return Err(lowering.field("denominator", |lowering| {
            lowering.refuse(
                "Expr",
                denominator,
                NodeCapability::Engine("division by a computed number or zero"),
            )
        }));
    };
    let dividend = lowering.field("numerator", |lowering| {
        lower_int(lowering, scope, numerator)
    })?;
    let divisor = scope.emitter.constant(*amount);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedDivide {
        out,
        dividend,
        divisor,
        rounding: match rounding {
            ir::Rounding::Down => vizier_rules::IntegerDivisionRounding::Floor,
            ir::Rounding::Up => vizier_rules::IntegerDivisionRounding::Ceiling,
        },
    });
    Ok(out)
}

/// Whether the operation deals no damage, so a later read of this turn's
/// damage answers for the moment of that read (rule 608.2h). A discarded hand
/// deals none.
fn keeps_damage_history(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::Query { .. }
            | Operation::ApplyAction {
                kind: ActionKind::DiscardHand,
                ..
            }
    )
}

/// Whether an operation leaves every life total and life history as it was:
/// reads, constants and moves of cards.
fn keeps_life_history(operation: &Operation) -> bool {
    matches!(
        operation,
        Operation::ConstInt { .. }
            | Operation::ConstBool { .. }
            | Operation::Query { .. }
            | Operation::ResolveRegion { .. }
            | Operation::Select { .. }
            | Operation::SelectMatching { .. }
            | Operation::LoadCapture { .. }
            | Operation::ProposeEventWithResult {
                kind: vizier_rules::ProposalKind::ZoneMove,
                ..
            }
    )
}

fn turn_total(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
) -> Lowered<Register> {
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::GainsLife,
        players: ir::PlayerSet::One(player),
        objects: None,
    } = event
    {
        let input = lowering.field("event", |lowering| {
            super::players::lower_player(lowering, scope, player)
        })?;
        if !scope.emitter.reading_initial_state()
            && !scope.emitter.effects().all(keeps_life_history)
            && (!matches!(player, ir::PlayerRef::AbilityController)
                || !scope.emitter.after_life_change(input))
        {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("history read after an earlier instruction"),
            ));
        }
        scope.emitter.require(Capability::StateQuery);
        return Ok(query_int(scope, QueryKind::PlayerLifeGainedThisTurn, input));
    }
    if let ir::EventSpec::Damage(damage) = event
        && matches!(damage.recipients, ir::DamageRecipients::Objects(_))
    {
        return super::filtered_history::damage_taken(lowering, scope, expr, damage);
    }
    let ir::EventSpec::Damage(ir::DamageEvent {
        kind: ir::DamageKind::Any,
        source_kind,
        sources,
        recipients: ir::DamageRecipients::Players(players),
        grouping: ir::DamageGrouping::SourceRecipient,
        subject: ir::DamageSubject::Recipient,
    }) = event
    else {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("total of this recorded event"),
        ));
    };
    let controller_total = matches!(
        (source_kind, sources, players),
        (
            ir::ObjectKind::Any,
            ir::ObjectFilter::Any,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    );
    if !scope.emitter.effects().all(keeps_damage_history) {
        if controller_total && let Some(amount) = scope.emitter.controller_damage() {
            return Ok(amount);
        }
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("history read after an earlier instruction"),
        ));
    }
    if let (ir::ObjectKind::Permanent, ir::ObjectFilter::CardType(ty), ir::PlayerSet::One(player)) =
        (source_kind, sources, players)
    {
        let ty = super::vocabulary::permanent_type(ty).ok_or_else(|| {
            lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("damage history of this source type"),
            )
        })?;
        let player = lowering.field("event", |lowering| {
            super::players::lower_player(lowering, scope, player)
        })?;
        let mask = scope.emitter.constant(i64::from(ty.runtime_bit()));
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
            inputs: vec![player, mask],
        });
        return Ok(out);
    }
    if !matches!(
        (source_kind, sources),
        (ir::ObjectKind::Any, ir::ObjectFilter::Any)
    ) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("total of this recorded event"),
        ));
    }
    let (kind, player) = if let ir::PlayerSet::One(player) = players {
        (QueryKind::PlayerDamageThisTurn, player)
    } else if let ir::PlayerSet::OpponentsOf(player) = players {
        (QueryKind::OpponentsDamageThisTurn, player)
    } else {
        return Err(lowering.refuse(
            "PlayerSet",
            players,
            NodeCapability::Engine("total of this recorded event"),
        ));
    };
    let input = lowering.field("event", |lowering| {
        super::players::lower_player(lowering, scope, player)
    })?;
    scope.emitter.require(Capability::StateQuery);
    let out = query_int(scope, kind, input);
    if controller_total {
        scope.emitter.remember_controller_damage(out);
    }
    Ok(out)
}

/// Declare the input dependency for staged amount consumers. The actual
/// read still belongs to `counter_count`, after the proposal has committed.
pub(super) fn source_counter_read(amount: &ir::Expr) -> Option<vizier_rules::CounterKind> {
    let ir::Expr::CountCounters {
        recipients,
        kind: Some(requested),
        information: ir::Information::CurrentOrLastKnown,
    } = amount
    else {
        return None;
    };
    if !matches!(
        recipients.as_ref(),
        ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) {
        return None;
    }
    super::vocabulary::resolved_counter(requested)
}

/// Whether a later read of the party is right after this operation: a read,
/// or a change of life totals, which changes no creature (rule 700.8).
fn leaves_party(operation: &Operation) -> bool {
    super::aggregate::leaves_region_reads(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::LifeChange,
                ..
            }
        )
}

/// Rule 700.5. Count the matching symbols in current mana costs. The
/// controller aggregate includes copies and skips phased-out permanents.
/// Adding two single-color queries would double-count a hybrid symbol.
fn mana_symbols(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    objects: &ir::ObjectSet,
    colors: &[ir::ManaColor],
) -> Lowered<Register> {
    // A symbol of two of the colors counts once, so the colors are one mask.
    let mut mask = 0;
    for color in colors {
        let color = lowering.field("colors", |lowering| {
            super::vocabulary::color(lowering, color)?.ok_or_else(|| {
                lowering.refuse(
                    "ManaColor",
                    color,
                    NodeCapability::Engine("mana symbols of no color"),
                )
            })
        })?;
        mask |= i64::from(color.runtime_bit());
    }
    if mask == 0 {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("mana symbols of no color"),
        ));
    }
    // "The sacrificed creature's mana cost": the cost keeps the permanent as
    // it last was (rule 608.2h).
    if matches!(
        objects,
        ir::ObjectSet::Earlier {
            what: ir::EarlierObjects::Sacrificed,
            by: None,
        }
    ) && mask.count_ones() == 1
        && let Some(paid) = super::payment_input::sacrificed(scope)
    {
        let set = super::union_sets::one_member(scope, paid);
        let color = scope.emitter.constant(mask);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectSetManaSymbols,
            inputs: vec![set, color],
        });
        return Ok(out);
    }
    if matches!(objects, ir::ObjectSet::Observed(_)) && mask.count_ones() == 1 {
        let color = scope.emitter.constant(mask);
        return super::aggregate::set_mana_symbols(lowering, scope, objects, color);
    }
    let player = lowering.field("objects", |lowering| {
        super::objects::aggregate_player(lowering, scope, objects, None)
    })?;
    let mask = scope.emitter.constant(mask);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out,
        kind: QueryKind::ControllerDevotion,
        inputs: vec![player, mask],
    });
    Ok(out)
}

/// "Goaded this way", "created this way": how many objects an instruction
/// took as it was applied, or put onto the battlefield (rule 608.2c). Only
/// a count reads these sets here; a choice or a moved set has its own owner.
fn taken_this_way(scope: &mut Scope, objects: &ir::ObjectSet) -> Option<Register> {
    let ir::ObjectSet::Recorded(result) = objects else {
        return None;
    };
    if scope.named_sets.contains_key(&result.0) || scope.selections.contains_key(&result.0) {
        return None;
    }
    if let Some(&(set, _)) = scope.affected_sets.get(&result.0) {
        return Some(set);
    }
    if !super::performed::entered(scope, result.0, false) {
        return None;
    }
    super::performed::entries(scope, result.0)
}

/// The number of objects in a set, counted as the instruction that reads it
/// is performed (rule 608.2h).
fn count(lowering: &mut Lowering, scope: &mut Scope, objects: &ir::ObjectSet) -> Lowered<Register> {
    if let Some(revealed) = super::card_sets::revealed_by_walk(lowering, scope, objects) {
        return revealed.map(|set| query_int(scope, QueryKind::ObjectSetSize, set));
    }
    if let Some(counted) = super::discard_share::count(lowering, scope, objects) {
        return counted;
    }
    if let Some(counted) = super::receipt::count(lowering, scope, objects) {
        return counted;
    }
    if let Some(set) = taken_this_way(scope, objects) {
        return Ok(query_int(scope, QueryKind::ObjectSetSize, set));
    }
    if let Some(chosen) = super::payment_input::set_with_source(scope, objects) {
        let chosen = query_int(scope, QueryKind::ObjectSetSize, chosen);
        let holder = scope.emitter.constant(1);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedAdd {
            out,
            left: chosen,
            right: holder,
        });
        return Ok(out);
    }
    // "The number of creatures tapped this way" is the announced number of a
    // counted cost.
    if let ir::ObjectSet::CostObjects {
        payment, component, ..
    } = objects
        && lowering
            .counted_part
            .is_some_and(|part| part.named(payment, component))
    {
        return scope.announced_x().ok_or_else(|| {
            lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("an X that this program does not hold"),
            )
        });
    }
    if let ir::ObjectSet::CostObjects {
        payment: ir::PaymentRef::Resolution(result),
        component,
        phase: ir::ObjectPhase::Before,
        view: ir::CostObjectView::Performed,
    } = objects
        && component.as_slice() == [0]
        && let Some((receipt, value)) = &mut scope.moved_payment_count
        && *receipt == result.0
    {
        return Ok(*value.get_or_insert_with(|| scope.emitter.parameter(ValueType::Int)));
    }
    if super::objects::active_player_chosen_color_nontokens(objects)
        && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
        && scope.resolution == super::bindings::Resolution::Triggered
        && scope.event_player == EventPlayer::TurnPlayer
    {
        let source = scope
            .bindings
            .source_characteristics(&mut scope.emitter)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Binding("chosen color source"),
                )
            })?;
        let selector = scope.emitter.constant(
            crate::CharacteristicCount::ActivePlayerChosenColorNontokenPermanents.runtime_tag(),
        );
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs: vec![source, selector],
        });
        scope.active_chosen_color_count = Some(out);
        return Ok(out);
    }
    if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Players { players, zone },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
    {
        if *zone == ir::EventZone::Hand
            && matches!(filter, ir::ObjectFilter::Color(_))
            && let Some((revealed_owner, cards)) = scope.revealed_hand.take()
        {
            let owner = super::players::lower_single_player(lowering, scope, players)?;
            if owner != revealed_owner {
                return Err(lowering.refuse(
                    "ObjectSet",
                    objects,
                    NodeCapability::Binding("revealed hand owner"),
                ));
            }
            let selected = super::filter::lower_scoped_filter(
                lowering,
                scope,
                None,
                super::filter::Reads::default(),
                filter,
            )?;
            let matching = super::objects::select_matching(
                lowering,
                scope,
                cards,
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                selected,
            )?;
            return Ok(query_int(scope, QueryKind::ObjectSetSize, matching));
        }
        // Hidden regions expose their size. Never enumerate the cards
        // in a hand or library to count them (rules 401.2 and 402.3).
        if matches!(filter, ir::ObjectFilter::Any)
            && matches!(zone, ir::EventZone::Hand | ir::EventZone::Library)
        {
            if *zone == ir::EventZone::Hand
                && !matches!(players, ir::PlayerSet::One(..) | ir::PlayerSet::Targets(..))
            {
                return lowering.field("scope", |lowering| {
                    super::player_count::cards_in_hands(lowering, scope, players)
                });
            }
            let owner = lowering.field("scope", |lowering| {
                super::players::lower_single_player(lowering, scope, players)
            })?;
            let (kind, input) = if *zone == ir::EventZone::Hand {
                scope.emitter.require(Capability::StateQuery);
                (QueryKind::PlayerHandSize, owner)
            } else {
                let region =
                    super::movement::resolve_region(scope, RegionKind::Library, Some(owner));
                (QueryKind::RegionObjectCount, region)
            };
            return Ok(query_int(scope, kind, input));
        }
    }
    let set = super::object_domain::read(
        lowering,
        scope,
        objects,
        super::object_domain::Reader::Count,
    )?;
    Ok(query_int(scope, QueryKind::ObjectSetSize, set))
}

/// Count the one returned payment object if its pre-move characteristics have
/// any land subtype other than the five basic land types (CR 205.3i).
fn returned_nonbasic_land_type(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    object: Register,
) -> Lowered<Register> {
    use vizier_content_magic::LandType;
    use vizier_rules::SelectorKind;

    let names: Vec<_> = LandType::ALL
        .into_iter()
        .filter(|kind| match kind {
            LandType::Plains
            | LandType::Island
            | LandType::Swamp
            | LandType::Mountain
            | LandType::Forest => false,
            LandType::Cave
            | LandType::Desert
            | LandType::Gate
            | LandType::Lair
            | LandType::Locus
            | LandType::Mine
            | LandType::Planet
            | LandType::PowerPlant
            | LandType::Sphere
            | LandType::Tower
            | LandType::Town
            | LandType::Urzas => true,
        })
        .collect();
    if !(2..=vizier_rules::MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&names.len()) {
        return Err(lowering.refuse(
            "Expr",
            expr,
            NodeCapability::Engine("nonbasic land subtype alternatives exceed selector bounds"),
        ));
    }
    let set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: set,
        input: object,
    });
    let mut inputs = vec![set];
    for kind in names {
        let out = scope.emitter.register(ValueType::Subtype);
        scope.emitter.push(Operation::ConstSubtype {
            out,
            value: kind.oracle_name().to_owned(),
        });
        inputs.push(out);
    }
    let selected = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: selected,
        selector: SelectorKind::ObjectsInSetWithAnySubtype,
        inputs,
        maximum: 1,
    });
    Ok(query_int(scope, QueryKind::ObjectSetSize, selected))
}

pub(super) fn query_int(scope: &mut Scope, kind: QueryKind, input: Register) -> Register {
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::Query {
        out,
        kind,
        inputs: vec![input],
    });
    out
}

/// The number that one earlier instruction of this block bound. A block
/// binds as many as its instructions, so the search is linear in them.
fn bound(scope: &Scope, result: u32) -> Option<super::bindings::BoundNumber> {
    scope
        .bound_numbers
        .iter()
        .rev()
        .find(|binding| binding.result == result)
        .copied()
}

/// How many counters the removal that `result` names took.
fn removed_number(scope: &mut Scope, result: u32) -> Option<Register> {
    let removal = scope.removal.as_mut().filter(|r| r.result == result)?;
    if removal.receipt.is_none() {
        removal.receipt = scope.emitter.removal_receipt(removal.delta);
    }
    removal.receipt
}

/// A direct read of a single object's power or toughness can be negative,
/// including when the object is supplied by a move receipt.
pub(super) fn single_stat(expr: &ir::Expr) -> bool {
    matches!(
        expr,
        ir::Expr::ObjectProperty {
            property: ir::Property::Power | ir::Property::Toughness,
            ..
        } | ir::Expr::Earlier {
            what: ir::EarlierObjects::Exiled,
            measure: ir::ObjectMeasure::Of(ir::Property::Power | ir::Property::Toughness),
            ..
        }
    )
}

/// Power, toughness and life can be negative without explicit subtraction.
fn may_be_negative(scope: &Scope, expr: &ir::Expr) -> bool {
    if let ir::Expr::BoundValue(result) = expr {
        if scope.offered_x == Some(result.0) {
            return false;
        }
        return bound(scope, result.0).is_none_or(|binding| binding.signed);
    }
    if let ir::Expr::Divide { numerator, .. } = expr {
        return may_be_negative(scope, numerator);
    }
    if let ir::Expr::Maximum(a, b) = expr {
        return may_be_negative(scope, a) && may_be_negative(scope, b);
    }
    if let ir::Expr::Add(a, b) | ir::Expr::Multiply(a, b) | ir::Expr::Minimum(a, b) = expr {
        return may_be_negative(scope, a) || may_be_negative(scope, b);
    }
    single_stat(expr)
        || matches!(
            expr,
            ir::Expr::Aggregate {
                property: ir::Property::Power | ir::Property::Toughness,
                ..
            } | ir::Expr::PlayerNumber {
                number: ir::PlayerNumber::Life,
                ..
            } | ir::Expr::Subtract(..)
        )
        || matches!(expr, ir::Expr::Constant(n) if *n < 0)
        || super::cost_options::witness_may_be_negative(scope, expr)
}

/// Clamp only the final amount for nonnegative effects (rule 107.1b).
pub(super) fn nonnegative(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if let ir::Expr::Subtract(left, right) = expr {
        return binary(
            lowering,
            scope,
            ("Subtract", left, right),
            |out, left, right| Operation::CheckedSubtractFloorZero { out, left, right },
        );
    }
    let value = lower_int(lowering, scope, expr)?;
    if !may_be_negative(scope, expr) {
        return Ok(value);
    }
    let zero = scope.emitter.constant(0);
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out,
        left: value,
        right: zero,
    });
    Ok(out)
}

#[derive(Clone, Copy)]
enum Extremum {
    Minimum,
    Maximum,
}

/// The excess of the left over the right, added to the right, gives the
/// maximum; subtracted from the left it gives the minimum. Both operands
/// can be signed, and the arithmetic is checked. Zero stays on the right,
/// so the smallest signed value is never negated.
fn extrema(
    lowering: &mut Lowering,
    scope: &mut Scope,
    a: &ir::Expr,
    b: &ir::Expr,
    kind: Extremum,
) -> Lowered<Register> {
    let form = match kind {
        Extremum::Minimum => "Minimum",
        Extremum::Maximum => "Maximum",
    };
    if matches!(kind, Extremum::Maximum)
        && let Some(span) = super::aggregate::chosen_span(scope, a, b)
    {
        return Ok(span);
    }
    let zero = matches!(a, ir::Expr::Constant(0)) || matches!(b, ir::Expr::Constant(0));
    let (left, right) = binary_operands(lowering, scope, (form, a, b))?;
    let (left, right) = if matches!(a, ir::Expr::Constant(0)) {
        (right, left)
    } else {
        (left, right)
    };
    let excess = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: excess,
        left,
        right,
    });
    if zero && matches!(kind, Extremum::Maximum) {
        return Ok(excess);
    }
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(match kind {
        Extremum::Maximum => Operation::CheckedAdd {
            out,
            left: right,
            right: excess,
        },
        Extremum::Minimum => Operation::CheckedSubtract {
            out,
            left,
            right: excess,
        },
    });
    Ok(out)
}

/// A checked arithmetic operation over two integer expressions. Both
/// operands are lowered so a refusal names each refused node.
fn binary(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (form, left, right): (&'static str, &ir::Expr, &ir::Expr),
    operation: impl FnOnce(Register, Register, Register) -> Operation,
) -> Lowered<Register> {
    let (left, right) = binary_operands(lowering, scope, (form, left, right))?;
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(operation(out, left, right));
    Ok(out)
}

fn binary_operands(
    lowering: &mut Lowering,
    scope: &mut Scope,
    (form, left, right): (&'static str, &ir::Expr, &ir::Expr),
) -> Lowered<(Register, Register)> {
    // Emit the query before a constant operand, even when the printed
    // subtraction has the constant on the left. Preserve operand order
    // and the diagnostic index of each operand.
    let mut read = |index, expr| {
        lowering.field(form, |lowering| {
            lowering.at(PathStep::Index(index), |lowering| {
                lower_int(lowering, scope, expr)
            })
        })
    };
    let (left, right) =
        if matches!(left, ir::Expr::Constant(..)) && !matches!(right, ir::Expr::Constant(..)) {
            let right = read(1, right);
            (read(0, left), right)
        } else {
            (read(0, left), read(1, right))
        };
    Ok((left?, right?))
}

/// The register holding the negated value, as a life loss proposes it.
pub fn lower_negated_int(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
) -> Lowered<Register> {
    if let ir::Expr::Constant(value) = expr {
        return Ok(scope.emitter.constant(-(*value).max(0)));
    }
    let input = nonnegative(lowering, scope, expr)?;
    let out = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedNegate { out, input });
    Ok(out)
}

#[test]
fn printed_division_retains_signed_intermediates_and_clamps_the_final_loss() {
    use vizier_rules::{IntegerDivisionRounding, ProgramKind};
    let quotient = |rounding, denominator| ir::Expr::Divide {
        numerator: Box::new(ir::Expr::Constant(-5)),
        denominator: Box::new(denominator),
        rounding,
    };
    for (rounding, expected) in [
        (ir::Rounding::Down, IntegerDivisionRounding::Floor),
        (ir::Rounding::Up, IntegerDivisionRounding::Ceiling),
    ] {
        let mut scope = Scope::default();
        let amount = quotient(rounding, ir::Expr::Constant(2));
        let result = lower_negated_int(&mut Lowering::default(), &mut scope, &amount).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstInt { value: -5, out: a },
            Operation::ConstInt { value: 2, out: b },
            Operation::CheckedDivide { dividend, divisor, rounding, out: divided },
            Operation::ConstInt { value: 0, out: zero },
            Operation::CheckedSubtractFloorZero { left, right, out: clamped },
            Operation::CheckedNegate { input, out },
            Operation::Return,
        ] if a == dividend && b == divisor && *rounding == expected && divided == left
            && zero == right && clamped == input && *out == result));
    }
    for denominator in [
        ir::Expr::Constant(0),
        ir::Expr::Constant(-1),
        ir::Expr::AnnouncedX,
    ] {
        let amount = quotient(ir::Rounding::Up, denominator);
        assert!(lower_int(&mut Lowering::default(), &mut Scope::default(), &amount).is_err());
    }
}

#[test]
fn extrema_use_the_same_two_operands_for_signed_values() {
    use vizier_rules::ProgramKind;
    for minimum in [false, true] {
        for (a, b) in [
            (1, 5),
            (5, 1),
            (7, 7),
            (i64::MIN, 0),
            (0, -2),
            (0, i64::MAX),
        ] {
            let left = Box::new(ir::Expr::Constant(a));
            let right = Box::new(ir::Expr::Constant(b));
            let expr = if minimum {
                ir::Expr::Minimum(left, right)
            } else {
                ir::Expr::Maximum(left, right)
            };
            let mut scope = Scope::default();
            let result = lower_int(&mut Lowering::default(), &mut scope, &expr).unwrap();
            let program = scope.emitter.finish(ProgramKind::Resolution);
            let [
                Operation::ConstInt {
                    out: x,
                    value: first,
                },
                Operation::ConstInt {
                    out: y,
                    value: second,
                },
                Operation::CheckedSubtractFloorZero {
                    out: excess,
                    left,
                    right,
                },
                rest @ ..,
            ] = program.operations.as_slice()
            else {
                panic!("{program:?}")
            };
            let (upper, lower) = if a == 0 { (y, x) } else { (x, y) };
            assert_eq!((*first, *second), (a, b));
            assert_eq!((left, right), (upper, lower));
            if minimum {
                assert!(matches!(rest,
                    [Operation::CheckedSubtract { out, left, right }, Operation::Return]
                        if *out == result && left == upper && right == excess
                ));
            } else if a == 0 || b == 0 {
                assert_eq!(*excess, result);
                assert_eq!(rest, [Operation::Return]);
            } else {
                assert!(matches!(rest,
                    [Operation::CheckedAdd { out, left, right }, Operation::Return]
                        if *out == result && left == lower && right == excess
                ));
            }
        }
    }
    let signed = ir::Expr::Maximum(
        Box::new(ir::Expr::Constant(i64::MIN)),
        Box::new(ir::Expr::Constant(i64::MAX)),
    );
    // The difference is checked when the program runs.
    assert!(lower_int(&mut Lowering::default(), &mut Scope::default(), &signed).is_ok());
}

#[test]
fn opponent_count_uses_the_referenced_player_and_refuses_nested_scans() {
    let mut lowering = Lowering::default();
    let active = ir::Expr::CountPlayers(ir::PlayerSet::OpponentsOf(ir::PlayerRef::Active));
    let mut scope = Scope::default();
    let count = lower_int(&mut lowering, &mut scope, &active).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query {kind:QueryKind::ActivePlayer, out:player,..},
        Operation::Query {kind:QueryKind::OpponentCount, out,inputs},
        Operation::Return,
    ] if inputs.as_slice()==[*player] && *out==count));
    // Every other set is counted in one loop of its members.
    for (set, excludes) in [
        (ir::PlayerSet::All, false),
        (ir::PlayerSet::OthersThan(ir::PlayerRef::Active), true),
    ] {
        let mut scope = Scope::default();
        let total = lower_int(
            &mut lowering,
            &mut scope,
            &ir::Expr::CountPlayers(set.clone()),
        )
        .unwrap();
        let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
        let bodies: Vec<_> = program
            .operations
            .iter()
            .filter_map(|operation| {
                if let Operation::ForEach { operations, .. } = operation {
                    Some(operations.as_slice())
                } else {
                    None
                }
            })
            .collect();
        let [body] = bodies.as_slice() else {
            panic!("{set:?}: {program:?}");
        };
        let adds = |operations: &[Operation]| {
            matches!(operations,
                [Operation::CheckedAdd { out, left, .. }] if *out == total && *left == total)
        };
        if excludes {
            assert!(
                matches!(body,
                    [
                        Operation::Query { kind: QueryKind::SamePlayer, out: same, .. },
                        Operation::If { condition, then_operations, else_operations },
                    ] if condition == same && then_operations.is_empty() && adds(else_operations)),
                "{program:?}"
            );
        } else {
            assert!(adds(body), "{program:?}");
        }
    }
    let acting = ir::PlayerSet::OpponentsOf(ir::PlayerRef::Acting);
    assert!(
        lower_int(
            &mut lowering,
            &mut Scope::default(),
            &ir::Expr::CountPlayers(acting)
        )
        .is_err()
    );
    for set in [
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::Active),
        ir::PlayerSet::All,
    ] {
        let mut nested = Scope::default();
        nested.loop_player = Some((0, nested.controller()));
        let count = ir::Expr::CountPlayers(set);
        assert!(lower_int(&mut lowering, &mut nested, &count).is_err());
    }
}

#[test]
fn controlled_mana_symbols_count_one_fixed_color_in_one_pass() {
    use ir::ManaColor::{Blue, Chosen, Colorless, Red};

    let symbols = |colors, zone| ir::Expr::CountManaSymbols {
        objects: Box::new(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(zone),
            kind: ir::ObjectKind::Permanent,
            filter: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::Active)),
        }),
        colors,
    };
    let mut lowering = Lowering::default();
    let mut scope = Scope::default();
    let red = symbols(vec![Red], ir::EventZone::Battlefield);
    let count = lower_int(&mut lowering, &mut scope, &red).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query { kind:QueryKind::ActivePlayer, out:player,.. },
        Operation::ConstInt {out: mask, value:8},
        Operation::Query { kind:QueryKind::ControllerDevotion, out,inputs },
        Operation::Return,
    ] if inputs.as_slice()==[*player,*mask] && *out==count));
    // A symbol of both colors counts once, so two colors are one mask
    // (rule 700.5).
    let mut scope = Scope::default();
    let both = symbols(vec![Blue, Red], ir::EventZone::Battlefield);
    let count = lower_int(&mut lowering, &mut scope, &both).unwrap();
    let program = scope.emitter.finish(vizier_rules::ProgramKind::Resolution);
    assert!(matches!(program.operations.as_slice(), [
        Operation::Query { kind:QueryKind::ActivePlayer, out:player,.. },
        Operation::ConstInt {out: mask, value:10},
        Operation::Query { kind:QueryKind::ControllerDevotion, out,inputs },
        Operation::Return,
    ] if inputs.as_slice()==[*player,*mask] && *out==count));
    for colors in [vec![], vec![Chosen], vec![Colorless]] {
        assert!(
            lower_int(
                &mut lowering,
                &mut Scope::default(),
                &symbols(colors, ir::EventZone::Battlefield)
            )
            .is_err()
        );
    }
    assert!(
        lower_int(
            &mut lowering,
            &mut Scope::default(),
            &symbols(vec![Red], ir::EventZone::Graveyard)
        )
        .is_err()
    );
    let mut nested = Scope::default();
    nested.loop_player = Some((0, nested.controller()));
    assert!(lower_int(&mut lowering, &mut nested, &red).is_err());
}

pub(crate) fn control_count(
    condition: &ir::Condition,
) -> Option<(&ir::PlayerRef, &ir::ObjectFilter, u32)> {
    use ir::{
        Comparison, Condition, EventZone, Expr, NumberTest, ObjectKind, ObjectSet, PlayerSet,
        ZoneScope,
    };
    let Condition::Compare {
        left: Expr::CountObjects(objects),
        test:
            NumberTest::Compare {
                comparison: Comparison::GreaterOrEqual,
                value: Expr::Constant(minimum),
            },
    } = condition
    else {
        return None;
    };
    let ObjectSet::Zone {
        scope:
            ZoneScope::Players {
                zone: EventZone::Battlefield,
                players: PlayerSet::One(player),
            },
        kind: ObjectKind::Permanent,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    Some((player, filter, u32::try_from(*minimum).ok()?))
}

#[test]
fn trigger_mana_spent_reads_only_the_matching_event_payment_snapshot() {
    use ir::SpentManaAggregation::{Count, MaximumPerColor};
    let expr = |object, colors, snow, aggregation| ir::Expr::ManaSpent {
        object,
        filter: ir::SpentManaFilter { colors, snow },
        aggregation,
    };
    let captured = Register::new(3, ValueType::Int);
    let valid = expr(ir::ObjectRef::EventSubject, None, false, Count);
    assert_eq!(
        lower_trigger_mana_spent(&mut Lowering::default(), &valid, Some(captured)).unwrap(),
        captured
    );
    assert!(lower_trigger_mana_spent(&mut Lowering::default(), &valid, None).is_err());
    for invalid in [
        expr(ir::ObjectRef::Source, None, false, Count),
        expr(
            ir::ObjectRef::EventSubject,
            Some(vec![ir::ManaColor::Red]),
            false,
            Count,
        ),
        expr(ir::ObjectRef::EventSubject, None, true, Count),
        expr(ir::ObjectRef::EventSubject, None, false, MaximumPerColor),
    ] {
        assert!(
            lower_trigger_mana_spent(&mut Lowering::default(), &invalid, Some(captured)).is_err()
        );
    }
    assert!(
        lower_trigger_mana_spent(
            &mut Lowering::default(),
            &valid,
            Some(Register::new(4, ValueType::Object))
        )
        .is_err()
    );
}

/// A damage event amount multiplied by two, preserving the event binding.
pub(super) fn doubled_event_amount(value: &ir::Expr) -> bool {
    if let ir::Expr::Multiply(left, right) = value {
        matches!(
            (left.as_ref(), right.as_ref()),
            (ir::Expr::Constant(2), ir::Expr::EventAmount)
                | (ir::Expr::EventAmount, ir::Expr::Constant(2))
        )
    } else {
        false
    }
}

#[cfg(test)]
mod attached_counter_tests {
    use super::*;
    use vizier_rules::{ProgramKind, ProposalKind};

    fn count(object: &str, counter: &str) -> ir::Expr {
        serde_json::from_value(serde_json::json!({"kind":"CountCounters", "args":{
            "information":"CurrentOrLastKnown", "kind":{"Named":counter},
            "recipients":{"kind":"Objects", "args":{"kind":"One", "args":{"kind":object}}}
        }}))
        .unwrap()
    }

    #[test]
    fn granting_counter_requires_a_grant_and_retains_kind() {
        let expr = count("GrantingObject", "ArrowCounter");
        assert!(lower_int(&mut Lowering::default(), &mut Scope::default(), &expr).is_err());
        let mut scope = Scope {
            granting_object_available: true,
            resolution: super::super::bindings::Resolution::Activated,
            ..Scope::default()
        };
        let amount = lower_int(&mut Lowering::default(), &mut scope, &expr).unwrap();
        let parameter = scope.granting_object.unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { value, .. } if *value == crate::CounterKind::Arrow.runtime_tag())));
        assert_eq!(
            vizier_content_magic::granting_object::parameter(&program),
            Some(parameter)
        );
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::Query { out, kind: QueryKind::ObjectReferenceCounterCount, .. }
                if *out == amount)));
    }

    #[test]
    fn observed_player_and_source_counter_use_independent_operands() {
        let mut scope = Scope {
            event_player: EventPlayer::Available,
            ..Scope::default()
        };
        let player = super::super::players::lower_player(
            &mut Lowering::default(),
            &mut scope,
            &ir::PlayerRef::EventSubject,
        )
        .unwrap();
        let amount = lower_int(
            &mut Lowering::default(),
            &mut scope,
            &count("Source", "InfectionCounter"),
        )
        .unwrap();
        super::super::operation::propose(
            &mut scope,
            ProposalKind::Damage,
            Capability::DamageProposal,
            &[player, amount],
        );
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert_eq!(program.parameters, vec![player]);
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ConstInt { value, .. } if *value == crate::CounterKind::Infection.runtime_tag())));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::Query { out, kind: QueryKind::ResolvingSourceCounterCount, .. } if *out == amount)));
        assert!(program.operations.iter().any(|op| matches!(op,
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs } if inputs == &[player, amount])));
    }

    #[test]
    fn archery_training_normal_compilation_binds_granting_counter() {
        use super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"acab4fa9-d9ab-4a89-a50f-0cee9d7ca0c3", "name":"Archery Training",
            "layout":"normal", "mana_cost":"{W}", "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant creature\nAt the beginning of your upkeep, you may put an arrow counter on this Aura.\nEnchanted creature has \"{T}: This creature deals X damage to target attacking or blocking creature, where X is the number of arrow counters on Archery Training.\"",
            "keywords":["Enchant"]
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                vizier_content_magic::granting_object::parameter(&ability.program).is_some()
            })
            .unwrap();
        assert!(!ability.intrinsic);
        assert_eq!(
            ability.spec.targets[0].predicate,
            crate::oracle_node::bindings_tests::attacking_or_blocking_creature()
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn festering_wound_normal_compilation_preserves_upkeep_recipient() {
        use super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000000187", "name":"Festering Wound",
            "layout":"normal", "mana_cost":"{1}{B}", "type_line":"Enchantment — Aura",
            "oracle_text":"Enchant creature\nAt the beginning of your upkeep, you may put an infection counter on this Aura.\nAt the beginning of the upkeep of enchanted creature's controller, this Aura deals X damage to that player, where X is the number of infection counters on this Aura.",
            "keywords":["Enchant"]
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = card
            .abilities
            .iter()
            .find(|ability| {
                ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.subject == crate::TriggerSubject::AttachedObject
                        && trigger.event == crate::TriggerEventKind::StepOrPhase
                        && trigger.controller_scope == crate::TriggerControllerScope::Any
                })
            })
            .unwrap();
        let [player] = ability.program.parameters.as_slice() else {
            panic!("upkeep player")
        };
        assert!(matches!(ability.program.operations.as_slice(), [
            Operation::ConstInt { out: kind, value },
            Operation::Query { out: count, kind: QueryKind::ResolvingSourceCounterCount, inputs },
            Operation::ProposeEvent { kind: ProposalKind::Damage, inputs: damage }, Operation::Return,
        ] if *value == crate::CounterKind::Infection.runtime_tag()
            && inputs == &[*kind] && damage == &[*player, *count]));
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
mod turn_start_snapshot_tests {
    use super::*;

    fn snapshot() -> ir::Expr {
        serde_json::from_value(serde_json::json!({"kind":"AsOf","args":{
            "moment":"TurnBegan", "value":{"kind":"CountObjects","args":{
                "kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                    "filter":{"kind":"AllOf","args":[
                        {"kind":"CardType","args":"Land"},
                        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"EventSubject"}}},
                        {"kind":"Not","args":{"kind":"Tapped"}}
                    ]}}
            }}
        }})).unwrap()
    }

    #[test]
    fn turn_start_snapshot_requires_exact_operands_and_frame() {
        let expr = snapshot();
        assert!(lower_int(&mut Lowering::default(), &mut Scope::default(), &expr).is_err());
        let mut scope = Scope {
            resolution: super::super::bindings::Resolution::Triggered,
            event_player: EventPlayer::TurnPlayer,
            ..Scope::default()
        };
        let captured = lower_int(&mut Lowering::default(), &mut scope, &expr).unwrap();
        assert_eq!(scope.turn_start_untapped_lands, Some(captured));
        let mut wrong = serde_json::to_value(&expr).unwrap();
        wrong["args"]["value"]["args"]["args"]["filter"]["args"][0]["args"] = "Creature".into();
        let wrong: ir::Expr = serde_json::from_value(wrong).unwrap();
        assert!(lower_int(&mut Lowering::default(), &mut scope, &wrong).is_err());
    }
}

/// The deployed exploit threshold reads the sacrificed incarnation's LKI.
pub(super) fn less_than_exploited_toughness(test: &ir::NumberTest) -> bool {
    matches!(
        test,
        ir::NumberTest::Compare {
            comparison: ir::Comparison::Less,
            value: ir::Expr::ObjectProperty {
                object: ir::ObjectRef::EventOther,
                property: ir::Property::Toughness,
                information: ir::Information::CurrentOrLastKnown,
            },
        }
    )
}
/// A scaled count of one colored mana symbol in a selected set.
pub(super) fn selected_mana_symbols(expr: &ir::Expr) -> Option<(u32, crate::ManaColor, i64)> {
    let ir::Expr::Multiply(left, right) = expr else {
        return None;
    };
    let ((ir::Expr::Constant(factor), ir::Expr::CountManaSymbols { colors, objects })
    | (ir::Expr::CountManaSymbols { colors, objects }, ir::Expr::Constant(factor))) =
        (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    let [color] = colors.as_slice() else {
        return None;
    };
    let color = super::vocabulary::fixed_color(color)
        .filter(|color| *color != crate::ManaColor::Colorless)?;
    (*factor > 0).then_some((super::objects::selected_result(objects)?, color, *factor))
}

/// Count exactly the previous objects of one operation's transition.
pub(super) fn transition_before_count(expr: &ir::Expr, result: u32) -> bool {
    matches!(expr, ir::Expr::CountObjects(objects)
        if matches!(objects.as_ref(), ir::ObjectSet::Transition { result: id, phase: ir::ObjectPhase::Before } if id.0 == result))
}

fn count_distinct(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    objects: &ir::ObjectSet,
    property: &ir::DistinctProperty,
) -> Lowered<Register> {
    let quality = match property {
        ir::DistinctProperty::Names => Some(ObjectQuality::Name),
        ir::DistinctProperty::CardTypes => Some(ObjectQuality::CardType),
        ir::DistinctProperty::CreatureTypes => Some(ObjectQuality::CreatureType),
        ir::DistinctProperty::Colors => Some(ObjectQuality::Color),
        ir::DistinctProperty::CounterTypes => Some(ObjectQuality::CounterKind),
        ir::DistinctProperty::ManaValues => {
            return super::aggregate::distinct(
                lowering,
                scope,
                objects,
                vizier_rules::ObjectNumber::ManaValue,
            );
        }
        ir::DistinctProperty::Toughness => {
            return super::aggregate::distinct(
                lowering,
                scope,
                objects,
                vizier_rules::ObjectNumber::Toughness,
            );
        }
        // These keep their own queries: a distinct power read after an
        // instruction has a staging rule that knows its query.
        ir::DistinctProperty::Powers | ir::DistinctProperty::BasicLandTypes => None,
        ir::DistinctProperty::PermanentTypes => {
            return presence::permanent_types(lowering, scope, objects);
        }
        ir::DistinctProperty::ColorPairs => {
            return presence::color_pairs(lowering, scope, objects);
        }
        ir::DistinctProperty::LandTypes
        | ir::DistinctProperty::PlaneswalkerTypes
        | ir::DistinctProperty::UnlockedDoorNames => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("distinct read of this set of types or names"),
            ));
        }
        ir::DistinctProperty::Owners | ir::DistinctProperty::Controllers => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("distinct players of a set of objects"),
            ));
        }
        ir::DistinctProperty::ManaCosts => {
            return Err(lowering.refuse(
                "Expr",
                expr,
                NodeCapability::Engine("distinct read of mana costs"),
            ));
        }
    };
    if let Some(quality) = quality {
        return super::aggregate::distinct_values(lowering, scope, objects, quality);
    }
    let (query, required_type) = if matches!(property, ir::DistinctProperty::Powers) {
        (
            QueryKind::ControlledCreatureDistinctPowerCount,
            crate::PermanentType::Creature,
        )
    } else {
        (
            QueryKind::ControlledBasicLandTypeCount,
            crate::PermanentType::Land,
        )
    };
    let player = lowering.field("objects", |lowering| {
        super::objects::aggregate_player(lowering, scope, objects, Some(required_type))
    })?;
    scope.emitter.require(Capability::StateQuery);
    Ok(query_int(scope, query, player))
}

/// A count of the events of this turn, or of the attacks of this combat.
fn occurrences(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
    window: &ir::HistoryWindow,
) -> Lowered<Register> {
    if matches!(window, ir::HistoryWindow::ThisCombat) {
        return super::filtered_history::combat_attacks::count(lowering, scope, expr, event);
    }
    turn_occurrences(lowering, scope, expr, event)
}

fn turn_occurrences(
    lowering: &mut Lowering,
    scope: &mut Scope,
    expr: &ir::Expr,
    event: &ir::EventSpec,
) -> Lowered<Register> {
    if super::trigger::outside_controller_hand(event) {
        let player = scope.controller();
        scope.emitter.require(Capability::StateQuery);
        return Ok(query_int(
            scope,
            QueryKind::PlayerNonhandSpellsCastThisTurn,
            player,
        ));
    }
    if let ir::EventSpec::Spell {
        event: ir::SpellEvent::Cast,
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        spells,
    } = event
        && scope.loop_player.is_none()
        && scope.acting_player.is_none()
        && scope.emitter.reading_initial_state()
        && let Some(tag) = if matches!(spells, ir::ObjectFilter::Any) {
            Some(0)
        } else {
            super::filter::cast_qualifier(spells).map(crate::SpellCastQualifier::tag)
        }
    {
        let player = scope.controller();
        let selector = scope.emitter.constant(i64::from(tag));
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            kind: QueryKind::PlayerSpellsCastThisTurn,
            out,
            inputs: vec![player, selector],
        });
        return Ok(out);
    }
    if let Some(filter) = death_filter(event)
        && scope.loop_player.is_none()
        && scope.acting_player.is_none()
        && (scope.emitter.reading_initial_state() || scope.emitter.empty_optional_body())
    {
        let player = scope.controller();
        let selector = scope.emitter.constant(i64::from(filter.tag()));
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            kind: QueryKind::FilteredCreatureDeathsThisTurn,
            out,
            inputs: vec![player, selector],
        });
        return Ok(out);
    }
    if creature_deaths(expr) {
        scope.emitter.require(Capability::StateQuery);
        let out = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::Query {
            out,
            kind: QueryKind::CreaturesDiedThisTurn,
            inputs: Vec::new(),
        });
        return Ok(out);
    }
    if let ir::EventSpec::Player {
        event: ir::PlayerEvent::Draws,
        players,
        objects: None,
    } = event
    {
        // The opponents of a player draw apart, so their draws are added.
        let (kind, player) = if let ir::PlayerSet::OpponentsOf(player) = players {
            let player = lowering.field("event", |lowering| {
                super::players::lower_player(lowering, scope, player)
            })?;
            (QueryKind::OpponentsCardsDrawnThisTurn, player)
        } else {
            let player = lowering.field("event", |lowering| {
                super::players::lower_single_player(lowering, scope, players)
            })?;
            (QueryKind::PlayerCardsDrawnThisTurn, player)
        };
        scope.emitter.require(Capability::StateQuery);
        return Ok(query_int(scope, kind, player));
    }
    super::filtered_history::count(
        lowering,
        scope,
        expr,
        event,
        &ir::HistoryMeasure::Occurrences,
    )
}
