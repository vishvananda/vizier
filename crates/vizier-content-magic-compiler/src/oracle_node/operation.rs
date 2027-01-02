//! Owner of `ir::Operation`: one emitter per rule-level operation.

use super::command_card::abandon as abandon_scheme;
use oracle_ir_grammar::model::ir;

mod point_replacement;
mod unread_offer;
pub(super) use point_replacement::point_replacement_fact;

use vizier_rules::{
    ActionKind, ActionSuspension, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramAction,
    ProposalKind, RegionKind, Register, ValueType,
};

use super::bindings::{DamageSource, Extent, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

pub(super) use all_but::each as keep_in_each_visit;
pub(super) use sacrifice::{
    each_players_own, sacrificed_single_result, sacrificed_transition, sacrifices_created_at_end,
    without_choice as sacrifice_without_choice,
};
mod delayed_combat;
use super::hand_choice::in_order;
use super::stack_target::copy_on_stack;
use super::{mana, movement, objects, players, values, vocabulary};
pub(super) use delayed_combat::delayed_combat_fact;

mod all_but;
mod bidding;
mod choices;
mod damage;
mod damage_from_each;
mod divided_counters;
pub(super) mod draw_up_to;
mod face_down;
mod resolution_counters;
mod top_card;
use damage::deal_damage;
pub(super) use damage::{deals_damage, unpreventable_branches};
mod attach;
mod attach_host;
mod counters_each;
mod exchange_sets;
mod mill;
pub(super) mod players_do;
mod protected_damage;
use mill::mill;
pub(super) mod sacrifice;
pub(super) use attach::optional as optional_attach;
pub(super) mod source_count;
pub(super) use choices::{batch_optional_payment, damage_receipt_tap};
use sacrifice::sacrifice;

/// The batch-payment action can finish either of these source operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BatchPaymentFollowup {
    SacrificeSource,
    DestroySource,
}

pub(super) fn batch_payment_followup(operation: &ir::Operation) -> Option<BatchPaymentFollowup> {
    if matches!(
        operation,
        ir::Operation::Sacrifice {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            choose: None,
        }
    ) {
        Some(BatchPaymentFollowup::SacrificeSource)
    } else if matches!(
        operation,
        ir::Operation::Destroy {
            objects: ir::ObjectSet::One(ir::ObjectRef::Source),
            regeneration: true,
        }
    ) {
        Some(BatchPaymentFollowup::DestroySource)
    } else {
        None
    }
}

mod effect_on;
mod exchange;
mod game_effect;
pub(super) use exchange::total_exchange as exchange_life_totals;
/// The player action performed in the shortfall branch.
pub(super) fn controller_loses_game(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::Keyword {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            action: ir::KeywordAction::LoseGame,
        }
    )
}

/// A single life-loss instruction can bind the entry controller's current life.
pub(super) fn entry_controller_life_loss(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::LoseLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::PlayerNumber {
                player: ir::PlayerRef::AbilityController,
                number: ir::PlayerNumber::Life,
            },
        }
    )
}

/// An event destination rewrite supplies the replacement consumer's destination.
pub(super) fn departure_exile_fact(operation: &ir::Operation) -> bool {
    matches!(
        operation,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::SetDestination(ir::Destination::Exile)
        }
    )
}

/// Lower the event modification independently of the replacement frame.
pub(super) fn damage_replacement_fact(
    operation: &ir::Operation,
) -> Option<super::bindings::DamageReplacementFact> {
    if let ir::Operation::ModifyEvent {
        change:
            ir::EventChange::RedirectDamage {
                amount: ir::DamageRedirectAmount::All,
                recipients: ir::Recipients::Players(ir::PlayerSet::One(player)),
            },
    } = operation
    {
        Some(super::bindings::DamageReplacementFact::RedirectAllTo(
            player.clone(),
        ))
    } else {
        None
    }
}

mod destruction;
pub(super) use destruction::destruction_replacement_fact;

/// Classify one replacement operation, retaining its independently lowered
/// branch facts for the replacement frame to validate.
pub(super) fn draw_replacement_fact(
    operation: &ir::Operation,
    result: u32,
) -> Option<super::bindings::DrawReplacementFact> {
    use super::bindings::DrawReplacementFact as Fact;
    if matches!(
        operation,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::Cancel
        }
    ) {
        return Some(Fact::Cancel);
    }
    if let ir::Operation::LookAt {
        player: ir::PlayerRef::AbilityController,
        objects,
    } = operation
        && super::objects::controller_top_x(objects)
    {
        return Some(Fact::LookControllerTopX { result });
    }
    if let ir::Operation::ChooseObjects {
        player: ir::PlayerRef::AbilityController,
        objects,
        count: ir::Count::AsManyAsCan(ir::Expr::Constant(1)),
        constraints,
    } = operation
        && constraints.is_empty()
        && let Some(observed) = super::objects::observed_in_library(objects)
    {
        return Some(Fact::ChooseObservedOne { observed, result });
    }
    if let ir::Operation::ReorderLibrary {
        chooser: ir::PlayerRef::AbilityController,
        library_owner: ir::PlayerRef::AbilityController,
        objects,
        end: ir::SequenceEnd::Bottom,
        order: ir::CardOrder::Random,
    } = operation
        && let Some((observed, selected)) = super::objects::observed_library_remainder(objects)
    {
        return Some(Fact::BottomRandomRemainder { observed, selected });
    }
    if matches!(operation, ir::Operation::Draw { players, amount: ir::Expr::EventAmount } if players::is_controller(players))
    {
        return Some(Fact::DrawControllerEventAmount);
    }
    if matches!(operation, ir::Operation::Draw { players, amount: ir::Expr::Constant(1) } if players::is_controller(players))
    {
        return Some(Fact::DrawControllerOne);
    }
    if let ir::Operation::GainLife {
        players,
        amount: ir::Expr::Constant(amount),
    } = operation
        && players::is_controller(players)
        && *amount > 0
    {
        return Some(Fact::GainControllerLife(*amount));
    }
    if let ir::Operation::PayCost {
        player: ir::PlayerRef::AbilityController,
        cost,
        optional: true,
    } = operation
        && let Some(action) = super::flow::payment::replacement_action(cost)
    {
        return Some(Fact::OptionalControllerAction { result, action });
    }
    if matches!(
        operation,
        ir::Operation::Draw {
            players: ir::PlayerSet::One(ir::PlayerRef::EventSubject),
            amount: ir::Expr::Constant(1)
        }
    ) {
        return Some(Fact::DrawEventPlayerOne);
    }
    if let ir::Operation::Wish {
        actor,
        filter,
        reveal,
    } = operation
        && players::is_controller(actor)
        && matches!(filter, ir::ObjectFilter::Any)
        && !*reveal
    {
        return Some(Fact::WishControllerAnyUnrevealed);
    }
    if let ir::Operation::Reveal { objects } = operation
        && let Some(super::bindings::DrawObject::LibraryTop(player)) =
            objects::draw_replacement_object(objects)
    {
        return Some(Fact::RevealTop { result, player });
    }
    if let ir::Operation::BatchOptionalPayments {
        players: ir::PlayerSet::OthersThan(ir::PlayerRef::EventSubject),
        opportunities: ir::Expr::Constant(1),
        binding: _,
        cost,
        declined: None,
    } = operation
        && let [ir::CostPart::Life(ir::Expr::Constant(life))] = cost.parts.as_slice()
        && *life > 0
        && u32::try_from(*life).is_ok()
    {
        return Some(Fact::OptionalLifePayment {
            result,
            life: *life,
        });
    }
    if let ir::Operation::Move {
        objects,
        destination,
        qualifiers,
    } = operation
        && qualifiers.is_empty()
        && movement::draw_replacement_graveyard(destination)
    {
        return Some(Fact::MoveToOwnersGraveyard(
            objects::draw_replacement_object(objects)?,
        ));
    }
    if let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = operation
        && matches!(source, ir::ObjectRef::Source)
        && matches!(affected, ir::EffectSubjects::Players(players) if players::is_controller(players))
        && matches!(
            duration,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        )
        && matches!(evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(changes.as_slice(), [ir::Change::PlayerRule(rule)] if super::player_rule::draw_step_attack_exception(rule))
    {
        return Some(Fact::ControllerAttackExceptionUntilNextTurn);
    }
    if let ir::Operation::ChooseAction {
        actor,
        options,
        villainous,
    } = operation
        && players::is_controller(actor)
        && !*villainous
    {
        let mut branches = Vec::new();
        for option in options {
            let ir::Operand::Program(body) = option else {
                return None;
            };
            branches.push(super::body::draw_replacement_facts(body)?);
        }
        return Some(Fact::Choice(branches));
    }
    None
}

#[path = "combat_partition.rs"]
mod combat_partition;
use combat_partition::combat_partition_operand;

/// "That spell" or "that card" of the triggering event.
pub(super) fn is_event_subject(objects: &ir::ObjectSet) -> bool {
    matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
}

pub fn lower_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    super::event_successor::instruction(lowering, scope, operation, |lowering, scope| {
        lower_instruction_operation(lowering, scope, operation)
    })
}

fn lower_instruction_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if !matches!(operation, ir::Operation::CreateTrigger { .. }) {
        super::delayed::created_trigger::finish_departure(lowering, scope, operation)?;
    }
    if scope.combat_partition.is_some() {
        return combat_partition_operand(lowering, scope, operation);
    }
    if matches!(
        operation,
        ir::Operation::Draw { .. } | ir::Operation::DrawUpTo { .. } | ir::Operation::Mill { .. }
    ) {
        super::card_sets::left_by_draw(scope);
    }
    if matches!(
        scope.counter_control,
        Some(
            super::bindings::CounterControl::Announced { .. }
                | super::bindings::CounterControl::Counters { .. }
                | super::bindings::CounterControl::Control { .. }
                | super::bindings::CounterControl::Untapped { .. }
        )
    ) {
        return counter_control_operation(lowering, scope, operation);
    }
    if scope.spent_x_face_down.is_some() {
        return spent_x_operation(lowering, scope, operation);
    }
    if scope.life_stakes.is_some() || super::coin::starts_stakes(scope, operation) {
        return super::coin::stake_operation(lowering, scope, operation);
    }
    if scope.milled_creatures.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("missing mill condition"),
        ));
    }
    if super::mill_walk::start(scope, operation) {
        return Ok(());
    }
    if scope.named_top.is_some() {
        return super::named_top::operation(lowering, scope, operation);
    }
    if super::named_top::start(scope, operation) {
        return Ok(());
    }
    if super::aura_combat::applies(scope) {
        return super::aura_combat::operation(lowering, scope, operation);
    }
    if scope.observed_reward_stage == Some(super::bindings::ObservedRewardStage::Mana) {
        if scope.whole_step
            && scope.final_step
            && scope.observed_reward.is_none()
            && let Some(reward) = mana::observed_reward(operation)
        {
            scope.observed_reward = Some(reward);
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("observed mana reward"),
        ));
    }
    if let ir::Operation::LoseLife { players, amount } = operation
        && matches!(scope.subgame, Some((_, Some(_), false)))
    {
        return super::subgame::loss(lowering, scope, operation, players, amount);
    }
    if scope.consultation.is_some() {
        return super::consultation::step(lowering, scope, operation);
    }
    if super::consultation::start(scope, operation) {
        return Ok(());
    }
    dispatch_operation(lowering, scope, operation)
}

fn repeat_process(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if scope.restartable {
        super::repeat_process::again(scope);
        Ok(())
    } else if scope.life_loss_repeat == Some(super::bindings::LifeLossRepeat::Payment) {
        if !scope.final_step
            || !scope.emitter.body_is_empty()
            || scope.controller_sacrifice.is_none()
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("repeated payment continuation"),
            ));
        }
        let Some(payment) = scope.payment.as_mut() else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("repeated payment"),
            ));
        };
        payment.repetition = crate::ResolutionPaymentRepetition::ForEachLifeLost;
        scope.life_loss_repeat = Some(super::bindings::LifeLossRepeat::Complete);
        Ok(())
    } else if scope.coin_process.is_some() {
        super::coin::again(lowering, scope, operation)
    } else {
        super::body::repeated_choice::again(lowering, scope, operation)
    }
}

pub(super) fn dispatch_operation(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    match operation {
        ir::Operation::Conjure { .. } => {
            super::keyword_action::conjure_cards(lowering, scope, operation)
        }
        ir::Operation::TurnFaceDownAs {
            objects,
            as_creature,
        } => face_down::turn(lowering, scope, operation, objects, as_creature),
        ir::Operation::Seek { .. } => super::chance::seek(lowering, scope, operation),
        ir::Operation::Intensify { cards, owner } => {
            super::intensity::all_cards(lowering, scope, operation, cards, owner)
        }
        ir::Operation::CreatePerpetualEffect { .. } => {
            super::perpetual::lower(lowering, scope, operation)
        }
        ir::Operation::Note(ir::NoteKind::Player(player)) => {
            super::player_link::note(lowering, scope, player)
        }
        ir::Operation::Note(_) => super::mana::note(lowering, scope, operation),
        ir::Operation::CreateEmblem { .. } => super::emblem::step(lowering, scope, operation),
        ir::Operation::GameEffect { effect, until } => {
            game_effect::lower(lowering, scope, operation, effect, until)
        }
        ir::Operation::ChooseAtRandom { .. } => {
            choices::choose_at_random(lowering, scope, operation)
        }
        ir::Operation::PutChosenCounters { .. } => {
            choices::put_chosen_counters(lowering, scope, operation)
        }
        ir::Operation::ChangeCombat { change } => {
            super::combat_objects::change_combat(lowering, scope, operation, change)
        }
        ir::Operation::DuplicateCounters { .. } => {
            super::keyword_action::lower_duplicate_counters(lowering, scope, operation)
        }
        ir::Operation::InOrder(steps) => in_order(lowering, scope, operation, steps),
        ir::Operation::DelayedUnlessPaid { .. } => {
            super::delayed::unless_paid::lower(lowering, scope, operation)
        }
        ir::Operation::Manifest { cloak, .. } => {
            super::manifest::manifest(lowering, scope, operation, *cloak)
        }
        ir::Operation::Meld { .. } => super::meld::finish(lowering, scope, operation),
        ir::Operation::Exchange { .. } => exchange::exchange(lowering, scope, operation),
        ir::Operation::Bid { .. } => bidding::lower(lowering, scope, operation),
        ir::Operation::Clash { .. } => super::clash::lower(lowering, scope, operation),
        ir::Operation::Guess { .. } => super::guess::lower(lowering, scope, operation),
        ir::Operation::ChooseValue { .. } => choices::choose_value(lowering, scope, operation),
        ir::Operation::RepeatProcess => repeat_process(lowering, scope, operation),
        ir::Operation::ReduceSpeed { .. } => reduce_speed(lowering, scope, operation),
        ir::Operation::BindValue { value } => {
            values::bind_number(lowering, scope, operation, value)
        }
        ir::Operation::CreateContinuousEffect { .. } | ir::Operation::CreateReplacement { .. } => {
            create_effect(lowering, scope, operation)
        }
        ir::Operation::Draw { players, amount } => {
            choices::draw(lowering, scope, operation, players, amount)
        }
        ir::Operation::DrawThenDiscard { .. } => draw_then_discard(lowering, scope, operation),
        ir::Operation::GainLife { players, amount } => {
            gain_life(lowering, scope, operation, players, amount)
        }
        ir::Operation::TowardPlayer {
            action,
            actor,
            player,
        } => players::toward_player(lowering, scope, operation, *action, actor, player),
        ir::Operation::LoseLife { players, amount } => {
            propose_player_amount(lowering, scope, players, amount, Proposal::LoseLife)
        }
        ir::Operation::SetLifeTotal { players, amount } => {
            set_life_total(lowering, scope, players, amount)
        }
        ir::Operation::DealDamage { .. } => lower_damage(lowering, scope, operation),
        ir::Operation::AllocateObjectPayments { .. } => {
            destruction_payment_allocate(lowering, scope, operation)
        }
        ir::Operation::EffectOn {
            subject,
            effects,
            until,
        } => effect_on::effect_on(lowering, scope, operation, subject, effects, until.as_ref()),
        ir::Operation::PayAnyAmount { actor, resource } => {
            pay_any_amount(lowering, scope, operation, actor, *resource)
        }
        ir::Operation::AnyPlayerMayPay { .. } => {
            choices::any_player_payment(lowering, scope, operation)
        }
        ir::Operation::ReflexiveTrigger { .. } => {
            super::reflexive::lower(lowering, scope, operation)
        }
        ir::Operation::Sacrifice { .. } => sacrifice(lowering, scope, operation),
        ir::Operation::Destroy {
            objects,
            regeneration,
        } => {
            if scope.object_coins.is_some() {
                super::coin::destroy(lowering, scope, objects, *regeneration)
            } else {
                destroy(lowering, scope, objects, *regeneration)
            }
        }
        ir::Operation::Move {
            objects,
            destination,
            qualifiers,
        } => super::stack_sweep::exile(lowering, scope, operation).unwrap_or_else(|| {
            move_objects(lowering, scope, operation, objects, destination, qualifiers)
        }),
        ir::Operation::Mill { players, amount } => mill(lowering, scope, players, amount),
        ir::Operation::CreateTokens {
            players,
            tokens,
            entry,
        } => super::tokens::create(lowering, scope, operation, players, tokens, entry),
        ir::Operation::Populate { actor, entry } if players::is_controller(actor) => {
            populate_with_entry(lowering, scope, operation, actor, entry)
        }
        ir::Operation::AddMana { .. } => mana::lower_addition(lowering, scope, operation),
        ir::Operation::Discard {
            players,
            amount,
            random,
        } => choices::discard(lowering, scope, players, amount, *random),
        ir::Operation::FlipCoins { .. }
        | ir::Operation::FlipCoin { .. }
        | ir::Operation::FlipCoinSeries { .. } => flip_coins(lowering, scope, operation),
        ir::Operation::GiveControl {
            objects,
            players,
            until,
        } => give_control(lowering, scope, operation, objects, players, until.as_ref()),
        ir::Operation::PutCounters { placements } => put_placements(lowering, scope, placements),
        ir::Operation::PutCountersEach { .. } => counters_each::lower(lowering, scope, operation),
        ir::Operation::PutCountersCapped { .. } => put_counters_capped(lowering, scope, operation),
        ir::Operation::DoubleCounters { .. } => double_counters(lowering, scope, operation),
        ir::Operation::DistributeCounters {
            objects,
            kind,
            amount,
            any_number: true,
            required: None,
        } => resolution_counters::lower(lowering, scope, objects, kind, amount),
        ir::Operation::RemoveCounters { removals } => {
            remove_counters(lowering, scope, operation, removals)
        }
        ir::Operation::MoveCounters { .. } => {
            move_counters::move_counters(lowering, scope, operation)
        }
        ir::Operation::EachCounterKind { .. } => {
            adjust_each_counter_kind(lowering, scope, operation)
        }
        ir::Operation::Together(operations) => {
            super::together::lower(lowering, scope, operation, operations)
        }
        ir::Operation::SetTapped { objects, tapped } => {
            set_tapped(lowering, scope, objects, *tapped)
        }
        ir::Operation::CopyOnStack { .. } => copy_on_stack(lowering, scope, operation),
        ir::Operation::Retarget { .. } => super::retarget::lower(lowering, scope, operation),
        ir::Operation::TakeSpell { .. } => super::retarget::take(lowering, scope, operation),
        ir::Operation::Counter {
            objects,
            destination,
            destination_when,
        } => super::stack_target::counter(
            lowering,
            scope,
            operation,
            objects,
            destination,
            destination_when.as_ref(),
        ),
        ir::Operation::WithReflexive { .. } => with_reflexive(lowering, scope, operation),
        ir::Operation::CreateRegenerationShields { objects } => {
            regenerate(lowering, scope, objects)
        }
        ir::Operation::Scry { .. } | ir::Operation::Surveil { .. } => {
            lower_look(lowering, scope, operation)
        }
        ir::Operation::MoveTopCard { .. } => move_top_card(lowering, scope, operation),
        ir::Operation::Shuffle { players, excluding } => {
            shuffle(lowering, scope, operation, players, excluding.as_ref())
        }
        ir::Operation::ChooseObjects { .. } => choices::choose_objects(lowering, scope, operation),
        ir::Operation::DiscardObjects { objects } if scope.private_hand_choice.is_some() => {
            super::hand_choice::discard_event_hand(lowering, scope, operation, objects)
        }
        ir::Operation::DiscardObjects { objects } => {
            choices::discard_held(lowering, scope, objects)
        }
        ir::Operation::Repeat { times, body } => {
            super::keyword_action::repeat(lowering, scope, operation, times, body)
        }
        ir::Operation::PlayersDo { .. } => players_do::lower(lowering, scope, operation),
        ir::Operation::Keyword { actor, action } => {
            super::keyword_action::lower_keyword(lowering, scope, operation, actor, action)
        }
        ir::Operation::KeywordEach {
            actor,
            objects,
            action,
        } => super::keyword_action::lower_keyword_each(
            lowering, scope, operation, actor, objects, action,
        ),
        ir::Operation::ChooseAction { .. } => {
            super::resolution_choice::lower_action(lowering, scope, operation)
        }
        ir::Operation::DealDamageFromEach {
            sources,
            recipients,
            amount,
        } => damage_from_each::lower(lowering, scope, operation, sources, recipients, amount),
        ir::Operation::AttachChosen { .. } => attach::chosen(lowering, scope, operation, false),
        ir::Operation::AttachEach { .. } => attach::each(lowering, scope, operation, false),
        ir::Operation::Attach { attachments, host } => {
            attach::attach(lowering, scope, operation, attachments, host)
        }
        ir::Operation::Reveal { objects } => reveal(lowering, scope, operation, objects),
        ir::Operation::RevealFromHand { .. } => {
            super::card_sets::reveal_from_hand(lowering, scope, operation)
        }
        ir::Operation::CreateTrigger { .. } => {
            super::delayed::created_trigger::lower(lowering, scope, operation)
        }
        ir::Operation::JoinResults { results } if scope.alternate_top.is_some() => {
            super::alternate_top::join(lowering, scope, operation, results)
        }
        ir::Operation::CreateDelayedTrigger { body, .. } => {
            super::delayed::lower(lowering, scope, operation, body)
        }
        ir::Operation::LookAt { player, objects } => {
            inspect(lowering, scope, player, objects, false)
        }
        ir::Operation::WithSelections { steps, action } => {
            inspect_selection(lowering, scope, operation, steps, action)
        }
        ir::Operation::ReorderLibrary { .. } => reorder_library(lowering, scope, operation),
        ir::Operation::PickFromHand { .. } => controlled_hand::lower(lowering, scope, operation),
        ir::Operation::DrawUpTo { .. } => draw_up_to::lower(lowering, scope, operation),
        ir::Operation::SacrificeAllBut { .. } | ir::Operation::DiscardAllBut { .. } => {
            all_but::lower(lowering, scope, operation)
        }
        ir::Operation::ChangeSpell { subject, changes } => {
            super::next_spell::lower(lowering, scope, operation, subject, changes)
        }
        // The offer that casts the copies takes this instruction before here.
        ir::Operation::CopyCards { .. } => Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("copy of a card that no cast follows at once"),
        )),
        ir::Operation::PlayCards { .. } => {
            super::play_cards::lower(lowering, scope, operation, false)
        }
        ir::Operation::Wish {
            actor,
            filter,
            reveal,
        } => super::outside::wish(lowering, scope, operation, actor, filter, *reveal),
        ir::Operation::ExileLibraryUntil {
            actor,
            library,
            stop,
        } => super::scan::exile_until(lowering, scope, operation, actor, library, stop),
        ir::Operation::NoteObjects { objects } => super::noted::lower(lowering, scope, objects),
        ir::Operation::AbandonScheme { .. } => abandon_scheme(lowering, scope, operation),
        ir::Operation::AddPhases { .. } => {
            super::game_action::add_phases(lowering, scope, operation)
        }
        ir::Operation::RevealChoices { .. } if super::voting::reveals(scope, operation) => Ok(()),
        // Each needs a part of the game, or of this owner, that is absent.
        ir::Operation::DraftFromSpellbook { .. }
        | ir::Operation::RetargetEach { .. }
        | ir::Operation::DistributeCounters { .. }
        | ir::Operation::Search { .. }
        | ir::Operation::PlanarRevealAndPlaneswalk { .. }
        | ir::Operation::SearchPlanarDeck { .. }
        | ir::Operation::ShufflePlanarDeck { .. }
        | ir::Operation::PlaneswalkToSearchedPlane { .. }
        | ir::Operation::ChoosePlaneAffiliations { .. }
        | ir::Operation::ChooseRevealThenJoinPlaneAffiliations { .. }
        | ir::Operation::CollectPlayerSuggestions { .. }
        | ir::Operation::PutSticker { .. }
        | ir::Operation::PutStickers { .. }
        | ir::Operation::RestartGame { .. }
        | ir::Operation::StartSubgame { .. }
        | ir::Operation::PerformPhysicalAction { .. }
        | ir::Operation::ChooseFavoriteArt { .. }
        | ir::Operation::SearchForFavoriteArt { .. }
        | ir::Operation::GiftOutsideCard { .. }
        | ir::Operation::BecomeHeadChef { .. }
        | ir::Operation::JoinRavnicanGuildFromEventSpell { .. }
        | ir::Operation::GainPrintedResource { .. }
        | ir::Operation::CreateBoon { .. }
        | ir::Operation::ReturnAfter { .. }
        | ir::Operation::Vote { .. }
        | ir::Operation::RevealChoices { .. }
        | ir::Operation::PlayersPayRepeatedly { .. } => {
            let name = super::procedure_gaps::absent_part(operation);
            Err(engine_gap(lowering, operation, name))
        }
        ir::Operation::SeparatePiles { .. }
        | ir::Operation::Piles { .. }
        | ir::Operation::ChoosePile { .. } => super::piles::lower(lowering, scope, operation),
        ir::Operation::PayRepeatedly { .. } => {
            super::paid_amount::repeated(lowering, scope, operation).unwrap_or_else(|| {
                Err(engine_gap(
                    lowering,
                    operation,
                    super::procedure_gaps::missing(operation),
                ))
            })
        }
        ir::Operation::RevealUntil { .. } => super::reveal_until::lower(lowering, scope, operation),
        ir::Operation::ModifyEvent { .. }
        | ir::Operation::Primitive { .. }
        | ir::Operation::Named { .. }
        | ir::Operation::JoinResults { .. }
        | ir::Operation::ChoosePowerToughness { .. }
        | ir::Operation::RevealUntilGroup { .. }
        | ir::Operation::BeginOnBattlefield { .. }
        | ir::Operation::CopyEach { .. }
        | ir::Operation::SetX { .. }
        | ir::Operation::ChooseAndPay { .. }
        | ir::Operation::RedistributeLife(..)
        | ir::Operation::FightEach { .. }
        | ir::Operation::EachPlayer { .. }
        | ir::Operation::Populate { .. }
        | ir::Operation::MillUntil { .. }
        | ir::Operation::EachObject { .. }
        | ir::Operation::LimitX { .. }
        | ir::Operation::EachNumber { .. }
        | ir::Operation::RemoveMarkedDamage { .. }
        | ir::Operation::CreateTriggerRule { .. }
        | ir::Operation::ChooseOracleDefinitionAtRandom { .. }
        | ir::Operation::CopyOracleDefinition { .. }
        | ir::Operation::ClashEachOpponent { .. }
        | ir::Operation::ActivateMatchingAbilitiesInResolution { .. }
        | ir::Operation::DraftExternalLoyaltyAbilities { .. }
        | ir::Operation::GrantSubtypeSetsWhileCounter { .. }
        | ir::Operation::FirstWillingPayment { .. }
        | ir::Operation::NotePlayerFor { .. }
        | ir::Operation::AssignOwner { .. }
        | ir::Operation::BatchOptionalPayments { .. } => {
            let capability = super::procedure_gaps::unrun(operation)
                .map_or(NodeCapability::Lowering, NodeCapability::Engine);
            Err(lowering.refuse("Operation", operation, capability))
        }
        ir::Operation::ChooseDefender { .. } => {
            let gap = NodeCapability::Engine("no choice of an attacked player during a resolution");
            Err(lowering.refuse("Operation", operation, gap))
        }
        // The flow owner lowers a payment with the test that reads it. Here
        // the payment stands where no such owner takes it.
        ir::Operation::PayCost { .. } => unread_offer::lower(lowering, scope, operation),
    }
}

/// An action with "when you do" beside it. A change of control has an event
/// of its own.
fn with_reflexive(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::WithReflexive {
        action,
        when: ir::ReflexiveWhen::YouDo,
        body,
    } = operation
    else {
        return super::delayed::reflexive(lowering, scope, operation);
    };
    if !matches!(action.as_ref(), ir::Operation::GiveControl { .. }) {
        return super::delayed::reflexive(lowering, scope, operation);
    }
    let ir::Operand::Program(body) = body.as_ref() else {
        return Err(engine_gap(lowering, operation, "reflexive control change"));
    };
    super::reflexive::after_control(lowering, scope, operation, action, body)
}

/// Every placement of one instruction, which happen together.
fn put_placements(
    lowering: &mut Lowering,
    scope: &mut Scope,
    placements: &[ir::CounterPlacement],
) -> Lowered<()> {
    let held = scope.emitter.current_block().len();
    lowering.each("placements", placements, |lowering, placement| {
        put_counters(lowering, scope, placement)
    })?;
    if placements.len() > 1 {
        super::together::join_placements(scope, held);
    }
    Ok(())
}

/// The refusal of an operation that needs a game part the engine lacks.
fn engine_gap(
    lowering: &mut Lowering,
    operation: &ir::Operation,
    name: &'static str,
) -> super::context::Refused {
    lowering.refuse("Operation", operation, NodeCapability::Engine(name))
}

/// A batch of coins, one called coin or a series of flips.
fn flip_coins(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if let ir::Operation::FlipCoins {
        players,
        count,
        protocol,
    } = operation
    {
        return super::coin_receipt::several(lowering, scope, players, count, *protocol);
    }
    if let ir::Operation::FlipCoin { player, protocol } = operation {
        return if scope.coin_process.is_some() {
            super::coin::flip(lowering, scope, operation, player, *protocol)
        } else {
            super::coin_receipt::one(lowering, scope, player, *protocol)
        };
    }
    coin_series(lowering, scope, operation)
}

/// The owner of the library order: an open decision, one card or a set.
fn reorder_library(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if scope.library_decision.is_some() {
        super::library_decisions::reorder(lowering, scope, operation)
    } else if super::search::reorder_single(scope, operation) {
        Ok(())
    } else {
        super::card_sets::reorder(lowering, scope, operation)
    }
}

/// A move of the top card of a library. A payment reads the card before it
/// pays. Otherwise no earlier effect of the program may have changed a library.
fn move_top_card(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::MoveTopCard {
        actor,
        cards,
        reveal,
        destination,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if !scope.paying_cost && !super::library_top::libraries_unchanged(scope) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("top card after the library changed"),
        ));
    }
    top_card::move_matching(lowering, scope, actor, cards, *reveal, destination)
}

fn coin_series(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::FlipCoinSeries {
        players,
        protocol,
        repetition,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if matches!(repetition, ir::CoinRepetition::Until(ir::CoinStop::Lose))
        && matches!(protocol, ir::CoinProtocol::Called)
    {
        return super::coin_receipt::until_loss(lowering, scope, operation, players);
    }
    if matches!(repetition, ir::CoinRepetition::EachObject(_)) {
        return super::coin::series(lowering, scope, operation, players, *protocol, repetition);
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Engine("no series of these coins"),
    ))
}

fn lower_look(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let (players, amount, kind) = if let ir::Operation::Scry { players, amount } = operation {
        (players, amount, LibraryLook::Scry)
    } else if let ir::Operation::Surveil { players, amount } = operation {
        (players, amount, LibraryLook::Surveil)
    } else {
        unreachable!()
    };
    look_at_top(lowering, scope, operation, players, amount, kind)
}

fn reduce_speed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::ReduceSpeed {
        player,
        amount,
        floor,
    } = operation
    else {
        unreachable!("speed reduction dispatch")
    };
    let player = lowering.field("player", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, amount)
    })?;
    let floor = lowering.field("floor", |lowering| {
        values::nonnegative(lowering, scope, floor)
    })?;
    apply(
        scope,
        ActionKind::ReduceSpeed,
        vec![player, amount, floor],
        1,
    );
    Ok(())
}

fn lower_damage(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let result = if scope.coin_process.is_some() {
        super::coin::damage(lowering, scope, operation)
    } else {
        deal_damage(lowering, scope, operation)
    };
    scope.revealed_hand = None;
    result
}

mod gain;
use gain::gain_life;

/// "It gains 'When this dies or is exiled, ...'" with one event and effect
/// for each: each of them is granted as an ability of its own. The work is
/// linear in the changes of the effect.
fn split_granted_triggers(operation: &ir::Operation) -> Option<ir::Operation> {
    let mut split = operation.clone();
    let ir::Operation::CreateContinuousEffect { changes, .. } = &mut split else {
        return None;
    };
    let holds = |change: &ir::Change| {
        matches!(change, ir::Change::GrantAbility(ability)
            if matches!(ability.as_ref(), ir::Ability::Triggers(..)))
    };
    if !changes.iter().any(holds) {
        return None;
    }
    *changes = std::mem::take(changes)
        .into_iter()
        .flat_map(|change| {
            let ir::Change::GrantAbility(ability) = change else {
                return vec![change];
            };
            let ir::Ability::Triggers(each) = *ability else {
                return vec![ir::Change::GrantAbility(ability)];
            };
            each.into_iter()
                .map(|one| ir::Change::GrantAbility(Box::new(one)))
                .collect()
        })
        .collect();
    Some(split)
}

/// "Populate. The token enters tapped and attacking." To populate is to
/// create a copy of a creature token that its player chooses among those they
/// control (rule 701.36a), so it is that creation with the stated entry.
fn populate_with_entry(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    entry: &ir::BattlefieldArrival,
) -> Lowered<()> {
    let token = ir::TokenSpec {
        amount: ir::Expr::Constant(1),
        words: ir::TokenWords::CreatingEffect,
        recipe: ir::TokenRecipe::CopyOne {
            objects: ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::AllOf(vec![
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature,
                    ),
                    ir::ObjectFilter::Token,
                    ir::ObjectFilter::ControlledBy(actor.clone()),
                ]),
            },
            exceptions: Vec::new(),
        },
    };
    super::tokens::create(
        lowering,
        scope,
        operation,
        actor,
        std::slice::from_ref(&token),
        entry,
    )
}

/// The deployed delayed control resolution asks the ability controller to
/// choose an opponent and changes control of the original source permanently.
fn create_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    if scope.player_control_choice.is_some()
        && matches!(operation, ir::Operation::CreateContinuousEffect { .. })
    {
        return players_do::control(lowering, scope, operation);
    }
    if let Some(split) = split_granted_triggers(operation) {
        return create_effect(lowering, scope, &split);
    }
    if let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = operation
    {
        let stripped =
            super::movement::face_down::take_look_permissions(scope, affected, changes, duration);
        let changes = match stripped.as_deref() {
            Some([]) => return Ok(()),
            Some(rest) => rest,
            None => changes.as_slice(),
        };
        if let Some(lowered) = super::temporary_requirement::create(lowering, scope, operation) {
            return lowered;
        }
        super::continuous::create(
            lowering,
            scope,
            operation,
            &super::continuous::Effect {
                source,
                affected,
                changes,
                duration,
                evaluation,
            },
        )
    } else if let ir::Operation::CreateReplacement {
        event,
        limit,
        duration,
        body,
    } = operation
    {
        super::replacement::create(lowering, scope, operation, event, limit, duration, body)
    } else {
        unreachable!("effect creation dispatch")
    }
}

/// "One of these players gains control of these objects." When the whole
/// resolution of a triggered ability gives its source to an opponent, the
/// program of the engine asks the controller as the resolution starts. Every
/// other form is a control effect whose new controller is read, or chosen,
/// where the instruction is (rules 608.2d and 611.2c).
fn give_control(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    players: &ir::PlayerSet,
    until: Option<&ir::Duration>,
) -> Lowered<()> {
    let sole = matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) && matches!(objects, ir::ObjectSet::One(object) if objects::is_source(scope, object))
        && until.is_none()
        && scope.extent == Extent::Whole
        && scope.emitter.body_is_empty()
        && (scope.delayed_boundary_payload
            || scope.resolution == super::bindings::Resolution::Triggered);
    if !sole {
        let player = if let ir::PlayerSet::One(player) = players {
            player.clone()
        } else {
            ir::PlayerRef::OneOf(Box::new(players.clone()))
        };
        return super::continuous::create(
            lowering,
            scope,
            operation,
            &super::continuous::Effect {
                source: &ir::ObjectRef::Source,
                affected: &ir::EffectSubjects::Objects(objects.clone()),
                changes: &[ir::Change::SetController(player)],
                duration: until.unwrap_or(&ir::Duration::Indefinite),
                evaluation: &ir::EffectEvaluation::Snapshot,
            },
        );
    }
    let program = vizier_content_magic::opponent_control_program::program();
    for parameter in &program.parameters {
        scope.emitter.parameter(parameter.value_type);
    }
    if !scope.emitter.emit_sole_program(program) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("an opponent choice within a sequence"),
        ));
    }
    scope.continuous.push(
        crate::compiler_continuous_effect::captured_controller_contribution(
            crate::compiler_continuous_captures::source_controller_effect_captures(),
        ),
    );
    Ok(())
}

fn draw_then_discard(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let Some((draw, discard)) = super::sequence::draw_then_discard_operation(operation) else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    super::sequence::emit_draw_then_discard(scope, draw, discard, false);
    Ok(())
}

/// The target group that `objects` names whole, also as "the spells on the
/// stack that are among the targets".
fn announced_group(objects: &ir::ObjectSet) -> Option<u16> {
    if let ir::ObjectSet::Targets(slot) = objects {
        return Some(slot.0);
    }
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
        kind: ir::ObjectKind::Spell,
        filter: ir::ObjectFilter::InSet(set),
    } = objects
    else {
        return None;
    };
    let ir::ObjectSet::Targets(slot) = set.as_ref() else {
        return None;
    };
    Some(slot.0)
}

pub(super) fn single_object_action(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    kind: ActionKind,
    destination: Option<vizier_rules::CounterDestination>,
) -> Lowered<()> {
    let counters = matches!(
        kind,
        ActionKind::CounterStackObject | ActionKind::CounterStackObjectTo
    );
    if counters
        && scope.subject_role == super::event_subject::Role::AttachedActivatedStackAbility
        && scope.extent == super::bindings::Extent::Whole
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventStackObject))
    {
        scope.emitter.parameter(ValueType::Player);
        let observed = scope.emitter.parameter(ValueType::Object);
        let target = objects::as_target(scope, observed);
        scope.activated_stack_read = true;
        act_on_object(scope, kind, target, destination);
        return Ok(());
    }
    // "Up to one target", "up to two target spells": the action is applied to
    // each announced object (rule 601.2c).
    if let Some(slot) = announced_group(objects)
        && let Some(group) = scope.bindings.group(slot)
        && (group.maximum == 1 || counters)
    {
        return super::objects::for_each_selected(
            lowering,
            scope,
            group.objects,
            group.maximum,
            |_, scope, object| {
                act_on_object(scope, kind, object, destination);
                Ok(())
            },
        );
    }
    // "When you cast this spell": the source is the spell that the event saw.
    let observed_spell = matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject)
    ) && matches!(
        scope.subject_role,
        super::event_subject::Role::CastSpell | super::event_subject::Role::OwnCast
    ) || matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
        && scope.subject_role == super::event_subject::Role::OwnCast;
    let object = if counters && observed_spell && !scope.bindings.announces() {
        // The triggering spell is supplied by the event. It was never
        // announced as a target of the triggered ability. A later
        // instruction shares the one input of the spell.
        let first = scope.extent == super::bindings::Extent::Whole
            && scope.emitter.body_is_empty()
            && scope.cast_spell.is_none();
        let observed = if first {
            // The frame reads which input takes the spell.
            super::stack_target::observed_spell(scope)
        } else if scope.subject_role == super::event_subject::Role::OwnCast {
            // An earlier read, such as the X, bound the spell as the source.
            super::stack_target::observed_spell(scope)
        } else {
            super::event_subject::cast_spell(scope)
        };
        objects::as_target(scope, observed)
    } else {
        lowering.field("objects", |lowering| {
            objects::lower_single_object(lowering, scope, objects)
        })?
    };
    if counters {
        scope.emitter.mark_straight_departure(object);
        if scope.bindings.spell_targets.contains(&object) {
            scope.countered_spell_targets.insert(object);
        }
    }
    act_on_object(scope, kind, object, destination);
    Ok(())
}

fn act_on_object(
    scope: &mut Scope,
    kind: ActionKind,
    object: Register,
    destination: Option<vizier_rules::CounterDestination>,
) {
    // The spell is read before it leaves the stack.
    if destination == Some(vizier_rules::CounterDestination::Exile)
        && let Some(mut countered) = scope.countered
        && countered.spell.is_none()
        && scope.result == Some(countered.result)
    {
        countered.spell = Some(super::game_action::target_object(scope, object));
        scope.countered = Some(countered);
    }
    let mut inputs = vec![object];
    if let Some(destination) = destination {
        inputs.push(scope.emitter.constant(destination.operand()));
    }
    apply(scope, kind, inputs, 1);
}

fn bind_exile_draw(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<bool> {
    // The compound action retains each moved permanent's previous controller.
    // Defer emission until a later instruction proves that it consumes this
    // exact transition; a bare move must use the ordinary movement path.
    if scope.resolution == super::bindings::Resolution::Spell
        && scope.draw_loop_follows
        && scope.extent == Extent::Step
        && scope.emitter.body_is_empty()
        && !scope.bindings.announces()
        && qualifiers.is_empty()
        && let Some(result) = scope.result.filter(|id| *id != u32::MAX)
        && matches!(destination, ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp, arrival
        } if arrival.counters.is_empty() && arrival.states.is_empty())
        && super::objects::battlefield_creatures(objects)
    {
        let objects::Objects::Set(selected, maximum) =
            objects::lower_objects(lowering, scope, objects)?
        else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("battlefield creature set"),
            ));
        };
        scope.exile_draw = Some((result, selected, maximum));
        return Ok(true);
    }
    Ok(false)
}

fn move_objects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<()> {
    // The countered spell became a new object (rule 400.7), and the event
    // keeps the spell.
    if scope.countered_subject && is_event_subject(objects) {
        let gap = NodeCapability::Engine("the card of a spell that this ability countered");
        return Err(lowering.refuse("ObjectSet", objects, gap));
    }
    if let Some(result) =
        super::spell_self::move_source(lowering, scope, objects, destination, qualifiers)
    {
        return result;
    }
    super::card_sets::begin_move(scope);
    move_by_shape(lowering, scope, operation, objects, destination, qualifiers)?;
    super::card_sets::moved(scope, objects);
    if qualifiers.is_empty() {
        super::object_condition::remember_move(scope, objects, destination);
        if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
            && matches!(
                destination,
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    ..
                }
            )
            && let Some(result) = scope.result
        {
            scope.emitter.note_source_exile(result);
        }
    }
    Ok(())
}

fn move_by_shape(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    qualifiers: &[ir::SelectionConstraint],
) -> Lowered<()> {
    if scope.alternate_top_branch {
        return super::alternate_top::exile(
            lowering,
            scope,
            operation,
            objects,
            destination,
            qualifiers,
        );
    }
    if let Some(target) = scope.sacrifice_power_damage.take() {
        return movement::exile_sacrificed(lowering, scope, operation, target);
    }
    if movement::bind_selected_move(scope, objects, destination, qualifiers)
        || bind_exile_draw(lowering, scope, objects, destination, qualifiers)?
    {
        return Ok(());
    }
    if scope.repeated_choice.is_some() && !scope.in_repeated_choice {
        return super::body::repeated_choice::finish(
            lowering,
            scope,
            operation,
            objects,
            destination,
            qualifiers,
        );
    }
    if movement::bind_damage_death_move(scope, objects, destination, qualifiers) {
        return Ok(());
    }
    if !qualifiers.is_empty() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("movement qualifiers"),
        ));
    }
    if let Some(result) = movement::attachment_group_return(lowering, scope, objects, destination) {
        return result;
    }
    if let Some(result) = movement::owned_ante_after_source(lowering, scope, objects, destination) {
        return result;
    }
    if let Some(result) = movement::ante_top_after_discard(lowering, scope, objects, destination) {
        return result;
    }
    if movement::exploited_threshold_move(scope, objects, destination) {
        return Ok(());
    }
    if lowering.meld.is_some() {
        return super::meld::exile(lowering, scope, operation, objects, destination);
    }
    if let Some(result) =
        movement::target_and_owned_auras_to_hand(lowering, scope, objects, destination)
    {
        return result;
    }
    if movement::host_and_auras_to_hand(scope, objects, destination) {
        return Ok(());
    }
    if scope.subject_role == super::event_subject::Role::AttachedDamagePlayer {
        return movement::attached_damage_movement(
            lowering,
            scope,
            operation,
            objects,
            destination,
            qualifiers,
        );
    }
    if scope.top_play_candidate
        && matches!(objects, ir::ObjectSet::Take { .. })
        && let ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        let (owner, count) = lowering.field("objects", |lowering| {
            objects::library_prefix(lowering, objects)
        })?;
        if !matches!(owner, ir::PlayerRef::AbilityController) || count != 1 {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Engine("an instruction on the library of this set of players"),
            ));
        }
        let Some(result) = scope.result else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("top exile result"),
            ));
        };
        scope.top_play_move = Some(result);
        return Ok(());
    }
    if let Some(result) = movement::linked(lowering, scope, objects, destination) {
        return result;
    }
    if let Some(subject) = objects::source_attachment(objects)
        && let Some(result) = movement::attached_position(lowering, scope, subject, destination)
    {
        return result;
    }
    if scope.discarded_card == Some(objects::DiscardedCard::Unfiltered)
        && objects::DiscardedCard::in_graveyard(objects)
    {
        return lowering.field("destination", |lowering| {
            movement::move_discarded_card(lowering, scope, destination)
        });
    }
    // A card that the event moved returns through its ordinary move.
    if !objects::graveyard_event_destination(objects)
        && let Some(under_owner) = movement::transformed_entry(scope, destination)
    {
        return lowering.field("objects", |lowering| {
            super::transition::return_transformed(lowering, scope, objects, under_owner)
        });
    }
    if let Some(entry) = super::transition::battlefield(lowering, scope, objects, destination) {
        return entry;
    }
    if super::transition::can_bind(scope, objects, destination) {
        return super::transition::exile(lowering, scope, objects, destination);
    }
    if (scope.compound_search.is_some()
        || scope.object_choice.is_some()
        || scope.instruction_library.is_some()
        || scope.search_single.is_some())
        && super::search::move_selection(scope, objects, destination)
    {
        return Ok(());
    }
    if super::search::found_in_place(scope, objects) {
        let refused = NodeCapability::Engine("move of a found card in another step of its search");
        return Err(lowering.refuse("Operation", operation, refused));
    }
    if let Some(lowered) =
        super::move_results::exile_computed_top(lowering, scope, objects, destination)
    {
        return lowered;
    }
    if let ir::ObjectSet::Take {
        objects: pile,
        from: ir::SequenceEnd::Top,
        ..
    } = objects
        && super::library_counts::owner(pile).is_ok()
        && let ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } = destination
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
    {
        let (cards, owner) = lowering.field("objects", |lowering| {
            objects::take_library_top(lowering, scope, objects)
        })?;
        let exile = movement::resolve_region(scope, RegionKind::Exile, None);
        if let objects::Objects::Set(set, _) = cards
            && super::play_offered_exile::move_cards(scope, set, exile, owner)
        {
            return Ok(());
        }
        return movement::move_batch(lowering, scope, cards, exile, owner);
    }
    if let Some(result) = super::library_transfer::begin(lowering, scope, objects, destination) {
        return result;
    }
    if let Some(lowered) = super::zone_groups::exile(lowering, scope, objects, destination) {
        return lowered;
    }
    if let Some(lowered) = movement::library::shuffled_source(lowering, scope, objects, destination)
    {
        return lowered;
    }
    movement::lower_set_or_object(lowering, scope, objects, destination)
}

fn set_tapped(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    tapped: bool,
) -> Lowered<()> {
    if let Some(attacker) = scope.unblocked_attacker
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
    {
        let target = objects::as_target(scope, attacker);
        let state = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: state,
            value: tapped,
        });
        apply(scope, ActionKind::SetObjectTapped, vec![target, state], 1);
        return Ok(());
    }
    if scope.attached_combat_payment
        && tapped
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
        && scope.emitter.program_is_empty()
        && !scope.attached_combat_tap
    {
        scope.attached_combat_tap = true;
        return Ok(());
    }
    if tapped
        && scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == Extent::Step
        && scope.whole_step
        && !scope.final_step
        && matches!(scope.event_player, super::bindings::EventPlayer::TurnPlayer)
        && scope.emitter.program_is_empty()
        && !scope.bindings.announces()
        && scope.tapped_basic_lands.is_none()
        && let Some(result) = scope.result.filter(|result| *result != u32::MAX)
        && let Some(kind) = super::filter::untapped_event_player_basic_lands(objects)
    {
        scope.tapped_basic_lands = Some((result, kind));
        return Ok(());
    }
    let block_untap = if !tapped
        && scope.resolution == super::bindings::Resolution::Spell
        && scope.extent == Extent::Step
        && !scope.final_step
        && scope.emitter.program_is_empty()
        && scope
            .emitter
            .clone()
            .finish(vizier_rules::ProgramKind::Resolution)
            .parameters
            .is_empty()
        && !scope.bindings.announces()
    {
        objects::controlled_colored_creatures(objects)
    } else {
        None
    };
    if scope.untap_payment_branch {
        let Some((_, target)) = scope.untap_payment.take() else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Binding("untap payment target"),
            ));
        };
        if tapped
            || !matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
            || !scope.final_step
            || !scope.emitter.body_is_empty()
        {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Binding("untap payment continuation"),
            ));
        }
        let Some(source) = scope.bindings.source_characteristics(&mut scope.emitter) else {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Binding("untap source"),
            ));
        };
        let source_target = scope.emitter.register(ValueType::Target);
        scope.emitter.push(Operation::AsTarget {
            out: source_target,
            input: source,
        });
        let state = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: state,
            value: false,
        });
        apply(scope, ActionKind::SetObjectTapped, vec![target, state], 1);
        apply(
            scope,
            ActionKind::SetObjectTapped,
            vec![source_target, state],
            1,
        );
        scope.untap_payment_complete = true;
        return Ok(());
    }
    if scope.source_untap == Some(super::bindings::SourceUntapFact::Skip)
        && scope.final_step
        && tapped
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::Source))
    {
        scope.source_untap = Some(super::bindings::SourceUntapFact::Tapped);
        return Ok(());
    }
    let objects = lowering.field("objects", |lowering| {
        objects::lower_objects(lowering, scope, objects)
    })?;
    objects::record_affected(scope, &objects);
    let state = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: state,
        value: tapped,
    });
    if scope.step_host_payment_branch
        && let objects::Objects::One(object) = &objects
    {
        apply(scope, ActionKind::SetObjectTapped, vec![*object, state], 1);
        return Ok(());
    }
    match objects {
        objects::Objects::One(object) => propose(
            scope,
            ProposalKind::TapState,
            Capability::TapStateProposal,
            &[object, state],
        ),
        objects::Objects::Set(set, maximum) => {
            apply(
                scope,
                ActionKind::SetObjectTapped,
                vec![set, state],
                maximum,
            );
        }
    }
    if let Some(selector) = block_untap {
        scope.block_untap = Some(Box::new((
            selector,
            scope
                .emitter
                .clone()
                .finish(vizier_rules::ProgramKind::Resolution),
        )));
    }
    Ok(())
}

/// The proposals whose inputs are one player and one amount.
#[derive(Clone, Copy)]
enum Proposal {
    Draw,
    GainLife,
    LoseLife,
}

/// `Draw`, `GainLife` and `LoseLife`: one player and one amount.
fn propose_player_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
    proposal: Proposal,
) -> Lowered<()> {
    if !matches!(proposal, Proposal::Draw)
        && super::meld::life_change(
            lowering,
            players,
            amount,
            matches!(proposal, Proposal::GainLife),
        )
    {
        return Ok(());
    }
    let (kind, capability) = match proposal {
        Proposal::Draw => (ProposalKind::Draw, Capability::DrawProposal),
        Proposal::GainLife | Proposal::LoseLife => {
            (ProposalKind::LifeChange, Capability::LifeChangeProposal)
        }
    };
    let players = lowering.field("players", |lowering| {
        players::visited_players(lowering, scope, players)
    });
    let read = |lowering: &mut Lowering, scope: &mut Scope| {
        lowering.field("amount", |lowering| match proposal {
            // A negative result cannot deal negative damage or gain negative
            // life (rule 107.1b). Keep intermediate arithmetic signed.
            Proposal::Draw | Proposal::GainLife => values::nonnegative(lowering, scope, amount),
            Proposal::LoseLife => values::lower_negated_int(lowering, scope, amount),
        })
    };
    if values::reads_actor(amount) {
        // A member changes only its own history, after it reads it.
        let initial = scope.emitter.reading_initial_state();
        return players::each_player(
            scope,
            players?,
            players::Timing::TurnOrder,
            |scope, player| {
                let previous = scope.acting_player.replace(player);
                let history = std::mem::replace(&mut scope.acting_history, initial);
                let result = read(lowering, scope);
                scope.acting_history = history;
                scope.acting_player = previous;
                propose(scope, kind, capability, &[player, result?]);
                Ok(())
            },
        );
    }
    let amount = read(lowering, scope);
    let (players, amount) = (players?, amount?);
    players::each_player(
        scope,
        players,
        players::Timing::TurnOrder,
        |scope, player| {
            propose(scope, kind, capability, &[player, amount]);
        },
    );
    Ok(())
}

/// Setting a life total is the corresponding gain or loss (CR 118.5).
/// Restrict this to one player so the amount and current total are read at
/// the same point in the resolution, without changing multi-player ordering.
fn set_life_total(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    // "Up to one target player": a group that holds one player at most keeps
    // the order of the reads, and nothing happens if the group is empty.
    if let ir::PlayerSet::Targets(slot) = players
        && let Some((id, targets, 1)) = scope.bindings.player_targets
        && id == slot.0
    {
        let group = players::Visited::Each(players::Membership::Targeted {
            targets,
            maximum: 1,
        });
        return players::each_player(scope, group, players::Timing::TurnOrder, |scope, player| {
            // Inside the visit, the one player of the group is this one.
            scope.bindings.visit_player_target(id, Some(player));
            let result = set_total(lowering, scope, players, amount, player);
            scope.bindings.visit_player_target(id, None);
            result
        });
    }
    let player = lowering.field("players", |lowering| {
        players::lower_single_player(lowering, scope, players)
    })?;
    set_total(lowering, scope, players, amount, player)
}

fn set_total(
    lowering: &mut Lowering,
    scope: &mut Scope,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
    player: Register,
) -> Lowered<()> {
    // Doubling a player's own total changes it by that total. This also
    // avoids overflow in the unnecessary intermediate multiplication.
    let same_player = |other: &ir::PlayerRef| match (players, other) {
        (
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            ir::PlayerRef::AbilityController,
        ) => true,
        (ir::PlayerSet::One(ir::PlayerRef::ControllerOf(a)), ir::PlayerRef::ControllerOf(b)) => {
            matches!(
                (a.as_ref(), b.as_ref()),
                (ir::ObjectRef::EventSubject, ir::ObjectRef::EventSubject)
            )
        }
        _ => false,
    };
    if let ir::Expr::Multiply(left, right) = amount
        && ((matches!(left.as_ref(), ir::Expr::Constant(2))
            && matches!(right.as_ref(), ir::Expr::PlayerNumber { player, number: ir::PlayerNumber::Life } if same_player(player)))
            || (matches!(right.as_ref(), ir::Expr::Constant(2))
                && matches!(left.as_ref(), ir::Expr::PlayerNumber { player, number: ir::PlayerNumber::Life } if same_player(player))))
    {
        scope.keyword_actions.insert("Double");
        let current = scope.emitter.register(ValueType::Int);
        scope.emitter.require(Capability::StateQuery);
        scope.emitter.push(Operation::Query {
            out: current,
            kind: vizier_rules::QueryKind::PlayerLifeTotal,
            inputs: vec![player],
        });
        propose(
            scope,
            ProposalKind::LifeChange,
            Capability::LifeChangeProposal,
            &[player, current],
        );
        return Ok(());
    }
    let desired = lowering.field("amount", |lowering| {
        values::lower_int(lowering, scope, amount)
    })?;
    let current = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: current,
        kind: vizier_rules::QueryKind::PlayerLifeTotal,
        inputs: vec![player],
    });
    let change = scope.emitter.register(ValueType::Int);
    scope.emitter.push(Operation::CheckedSubtract {
        out: change,
        left: desired,
        right: current,
    });
    propose(
        scope,
        ProposalKind::LifeChange,
        Capability::LifeChangeProposal,
        &[player, change],
    );
    Ok(())
}

/// The fields of `Operation::DealDamage`.
struct Damage<'a> {
    source: &'a ir::ObjectRef,
    recipients: &'a ir::Recipients,
    amount: &'a ir::Expr,
    rider: Option<&'a ir::DamageRider>,
    additional: &'a [ir::DamagePart],
    preventable: bool,
}

/// Read one operation for the alternative-count program contract.
pub(super) fn counted_branch_fact(
    lowering: &mut Lowering,
    operation: &ir::Operation,
) -> Option<super::bindings::CountedBranchFact> {
    use super::bindings::CountedBranchFact;
    if let ir::Operation::CreateTokens {
        players,
        tokens,
        entry,
    } = operation
    {
        let (definition, count) =
            super::tokens::alternative_count_fact(lowering, players, tokens, entry)?;
        return Some(CountedBranchFact::Tokens(Box::new(definition), count));
    }
    if let ir::Operation::GainLife {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount,
    } = operation
    {
        return Some(CountedBranchFact::Life(amount.clone()));
    }
    None
}

fn pay_any_amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerSet,
    resource: ir::PaidResource,
) -> Lowered<()> {
    use super::bindings::{EventPlayer, Resolution};
    if let Some(result) = super::paid_amount::lower(lowering, scope, operation, actor, resource) {
        return result;
    }
    if matches!(resource, ir::PaidResource::Life) {
        return super::life_payment::mandatory(lowering, scope, operation, actor);
    }
    if scope.resolution != Resolution::Triggered
        || !matches!(scope.event_player, EventPlayer::TurnPlayer)
        || !matches!(actor, ir::PlayerSet::One(ir::PlayerRef::EventSubject))
        || !matches!(resource, ir::PaidResource::Mana)
        || scope.payment.is_some()
        || !scope.emitter.body_is_empty()
        || scope.final_step
    {
        let gap = super::procedure_gaps::any_amount(resource);
        return Err(engine_gap(lowering, operation, gap));
    }
    let result = scope.result.filter(|id| *id != u32::MAX).ok_or_else(|| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("no result of this payment"),
        )
    })?;
    let player = players::lower_single_player(lowering, scope, actor)?;
    let amount = scope.emitter.parameter(ValueType::Int);
    scope.variable_payment = Some((result, player, amount));
    scope.payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::AnyAmount,
        payer: crate::TriggerPlayer::ActivePlayer,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: Vec::new(),
        alternate_effects: Vec::new(),
    });
    Ok(())
}

pub(super) fn destroy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    objects: &ir::ObjectSet,
    regeneration: bool,
) -> Lowered<()> {
    if super::turn_history::destroy_opponents(scope, objects, regeneration) {
        return Ok(());
    }
    if scope.attack_declaration
        && scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Whole
        && scope.final_step
        && let Some((selector, conditions)) = objects::declaration_nonattackers(objects)
        && let Some(program) = crate::compiler_schedule::observed_attack_group_destroy_program(
            &selector,
            &conditions,
            regeneration,
        )
        && scope.emitter.install_unbound_sole_program(program)
    {
        return Ok(());
    }
    if scope.registration_turn_payload
        && scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Whole
        && scope.final_step
        && regeneration
        && let Some((selector, conditions)) = objects::registered_turn_nonattackers(objects)
        && let Some(program) = crate::compiler_schedule::registered_turn_object_set_destroy_program(
            &selector,
            &conditions,
            regeneration,
        )
        && scope.emitter.install_unbound_sole_program(program)
    {
        return Ok(());
    }
    if scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Whole
        && scope.final_step
        && let Some((selector, conditions)) = objects::global_attack_history_selection(objects)
        && let Some(program) = crate::compiler_schedule::end_step_object_set_destroy_program(
            &selector,
            &conditions,
            regeneration,
        )
        && scope.emitter.install_unbound_sole_program(program)
    {
        return Ok(());
    }
    if scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Step
        && !scope.final_step
        && regeneration
        && scope.emitter.program_is_empty()
        && scope.bindings.has_source()
        && !scope.bindings.announces()
        && matches!(objects, ir::ObjectSet::One(object) if attached_current(object))
    {
        scope.attached_destroy_pending = true;
        return Ok(());
    }
    if let Some(super::bindings::AttachedCounter::HostDamaged(threshold)) = scope.attached_counter {
        if scope.final_step
            && !regeneration
            && matches!(objects, ir::ObjectSet::One(object) if attached_current(object))
        {
            scope.attached_counter = None;
            let program = vizier_content_magic::attached_counter_power_damage_destroy_program(
                crate::CounterKind::PlusOnePlusZero,
                1,
                threshold,
            );
            if scope.emitter.install_unbound_sole_program(program) {
                scope.uses_attached_object = true;
                return Ok(());
            }
        }
        return Err(lowering.refuse(
            "Operation",
            objects,
            NodeCapability::Binding("attached counter destruction"),
        ));
    }
    if let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::ChosenFilter,
    } = objects
    {
        return super::chosen::destroy(lowering, scope, objects, regeneration);
    }
    if scope.extent == super::bindings::Extent::Step
        && scope.observed_permanent == Some(super::event_subject::ObservedPermanent::Host)
        && lowering.host_type() == Some(crate::PermanentType::Land)
        && matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
        && regeneration
        && scope.emitter.body_is_empty()
        && scope.reattachment.is_none()
    {
        scope.reattachment = Some(super::reattach::Reattachment::Destroyed);
        return Ok(());
    }
    // With a named result, 701.8a counts only actual destructions. The
    // proposal binds their last-known objects after replacement decisions.
    if let Some(result) =
        super::combat_objects::attached(lowering, scope, objects, |scope, objects| {
            destroy_selected::emit(scope, &objects, regeneration, None);
        })
    {
        return result;
    }
    let result = scope.result.filter(|id| {
        *id != u32::MAX
            && scope.resolution == super::bindings::Resolution::Spell
            && scope.extent == super::bindings::Extent::Step
            && scope.emitter.body_is_empty()
    });
    if let Some(result) = result
        && scope.whole_step
        && !scope.bindings.announces()
        && let ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: ir::ObjectFilter::Subtype(subtype),
        } = objects
    {
        use oracle_ir_grammar::model::mtg_types::SubType;
        let land = if matches!(subtype, SubType::Plains) {
            Some(crate::BasicLandType::Plains)
        } else if matches!(subtype, SubType::Island) {
            Some(crate::BasicLandType::Island)
        } else if matches!(subtype, SubType::Swamp) {
            Some(crate::BasicLandType::Swamp)
        } else if matches!(subtype, SubType::Mountain) {
            Some(crate::BasicLandType::Mountain)
        } else if matches!(subtype, SubType::Forest) {
            Some(crate::BasicLandType::Forest)
        } else {
            None
        };
        if let Some(land) = land {
            scope.destruction_payment = Some(super::bindings::DestructionPayment {
                destroyed: result,
                land,
                regeneration,
                payment: None,
                player: None,
            });
        }
    }
    let objects = lowering.field("objects", |lowering| {
        // The damage observer binds the untargeted host through the
        // resolution target slot. Querying the Aura here would follow
        // a later attachment instead (rules 400.7 and 608.2h).
        if matches!(objects, ir::ObjectSet::One(ir::ObjectRef::EventSubject))
            && scope.observed_permanent
                == Some(super::event_subject::ObservedPermanent::DamagedHost)
            && scope.extent == super::bindings::Extent::Whole
        {
            return Ok(objects::Objects::One(
                scope.emitter.parameter(ValueType::Target),
            ));
        }
        if let Some(named) = objects::rider_target(lowering, scope, objects) {
            return Ok(objects::Objects::One(named));
        }
        objects::lower_objects(lowering, scope, objects)
    })?;
    destroy_selected::emit(scope, &objects, regeneration, result);
    Ok(())
}

fn destruction_payment_allocate(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::AllocateObjectPayments {
        players,
        objects,
        cost,
        controllers_only,
    } = operation
    else {
        unreachable!("payment allocation")
    };
    let fail = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("destroyed object payments"),
        )
    };
    let Some(stage) = scope.destruction_payment.as_mut() else {
        return Err(fail(lowering));
    };
    let Some(result) = scope.result.filter(|id| *id != u32::MAX) else {
        return Err(fail(lowering));
    };
    let ir::ObjectSet::Matching {
        objects,
        filter: ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Land),
    } = objects
    else {
        return Err(fail(lowering));
    };
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return Err(fail(lowering));
    };
    let [ir::ManaSymbol::Generic(amount)] = symbols.as_slice() else {
        return Err(fail(lowering));
    };
    if !*controllers_only
        || !matches!(players, ir::PlayerSet::All)
        || *amount == 0
        || !matches!(objects.as_ref(), ir::ObjectSet::Transition { phase: ir::ObjectPhase::Before, result } if result.0 == stage.destroyed)
        || stage.payment.is_some()
    {
        return Err(fail(lowering));
    }
    stage.payment = Some((result, *amount));
    Ok(())
}

mod destroy_selected;

/// One core action on a single object.
/// One rule-level action. The program declares the capabilities of the
/// action's contract, and a suspending action takes the next continuation
/// slot.
pub fn apply(scope: &mut Scope, kind: ActionKind, inputs: Vec<Register>, item_bound: u16) {
    scope.emitter.require(Capability::CoreAction(kind));
    for capability in kind.contract().required_capabilities {
        scope.emitter.require(*capability);
    }
    let continuation_slot = match kind.invocation_suspension(inputs.len()) {
        ActionSuspension::Never => None,
        ActionSuspension::TypedContinuation
        | ActionSuspension::TypedContinuationWithCaptures(_) => Some(scope.emitter.continuation()),
    };
    scope.emitter.push(Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot,
        item_bound,
    });
}

#[path = "prepared_selection.rs"]
mod prepared_selection;
use prepared_selection::inspect_selection;
pub(super) use prepared_selection::optional_move;

fn inspect_hand(scope: &mut Scope, viewer: Register, owner: Register, random_card: bool) {
    let random = scope.emitter.register(ValueType::Bool);
    scope.emitter.push(Operation::ConstBool {
        out: random,
        value: random_card,
    });
    apply(
        scope,
        ActionKind::InspectHand,
        vec![viewer, owner, random],
        1,
    );
}

/// Record a private observation for the ability controller. The read of the
/// observed cards follows the look, so later moves do not change it.
fn inspect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: &ir::PlayerRef,
    objects: &ir::ObjectSet,
    random_card: bool,
) -> Lowered<()> {
    if !random_card
        && let Some(result) =
            super::hand_choice::observe_event_hand(lowering, scope, player, objects)
    {
        return result;
    }
    if !random_card && super::library_decisions::observe(scope, player, objects) {
        return Ok(());
    }
    let own = matches!(player, ir::PlayerRef::AbilityController);
    // "Target opponent looks at the top cards of your library", before they
    // separate them.
    // A visited player looks at the top cards of their own library.
    let visited = scope.whole_visit
        && scope.visits(player)
        && super::card_sets::library_top_of(objects).is_some_and(|owner| scope.visits(owner));
    if !own && (random_card || !(visited || super::card_sets::own_library_top(objects))) {
        return Err(lowering.refuse(
            "PlayerRef",
            player,
            NodeCapability::Engine("private view by a player who is not the controller"),
        ));
    }
    // A look as a payment has no test of whether it can be done. It always
    // can be, also on an empty zone, and it must see the zones as they were
    // when the player accepted it.
    if scope.paying_cost && !scope.emitter.changes_nothing_yet() {
        return Err(lowering.refuse(
            "ObjectSet",
            objects,
            NodeCapability::Engine("inspection after earlier effects"),
        ));
    }
    // The instruction cursor runs a program that looks after an effect, so the
    // look reads the zone as the effect left it (rule 608.2c).
    let viewer = if own {
        scope.controller()
    } else {
        if !visited {
            scope.piles.seen_by_another();
        }
        lowering.field("player", |lowering| {
            players::lower_player(lowering, scope, player)
        })?
    };
    if own && !random_card && super::movement::face_down::look_at_exiled(scope, objects) {
        return Ok(());
    }
    if !random_card && let Some(result) = super::card_sets::look(lowering, scope, viewer, objects) {
        return result;
    }
    if !random_card
        && let ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }) = objects
        && let Some(target) = scope.bindings.target(slot.0, *index)
        && scope.bindings.face_down_targets.contains(&target.register)
    {
        apply(
            scope,
            ActionKind::InspectObject,
            vec![viewer, target.register],
            1,
        );
        return Ok(());
    }
    match lowering.field("objects", |lowering| {
        objects::inspect_zone(lowering, scope, objects)
    })? {
        objects::Inspection::Hand(owner) => {
            inspect_hand(scope, viewer, owner, random_card);
            if !random_card {
                super::card_sets::looked_at_hand(scope, owner);
                if own && let Some(players) = hand_players(objects) {
                    super::card_sets::saw_hand(scope, players, None, false);
                }
            }
        }
        objects::Inspection::LibraryTop(_, _) if random_card => {
            return Err(lowering.refuse(
                "ObjectSet",
                objects,
                NodeCapability::Slot("random library inspection"),
            ));
        }
        objects::Inspection::LibraryTop(owner, count) => {
            let amount = scope.emitter.constant(i64::from(count));
            apply(
                scope,
                ActionKind::InspectLibraryTop,
                vec![viewer, owner, amount],
                count,
            );
            super::card_sets::looked(scope, owner, amount, count);
        }
    }
    Ok(())
}

/// One player shuffles their library (rule 701.24a). The frame restricts
/// this operation to a whole spell or activated ability; a trigger would
/// have to bind the controller when it is created.
fn shuffle(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    excluding: Option<&ir::ObjectSet>,
) -> Lowered<()> {
    if let Some(super::bindings::HandExchange::Returned { player }) = scope.hand_exchange {
        let owner = lowering.field("players", |lowering| {
            super::players::lower_single_player(lowering, scope, players)
        })?;
        if owner != player || excluding.is_some() || !scope.final_step {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("hand exchange shuffle"),
            ));
        }
        let controller = scope.controller();
        let hand = movement::resolve_region(scope, RegionKind::Hand, Some(player));
        let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
        let count = scope
            .emitter
            .constant(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS));
        apply(
            scope,
            ActionKind::SearchRegion,
            vec![player, controller, hand, library, count],
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        );
        scope.hand_exchange = None;
        return Ok(());
    }
    if super::search::finish_compound(scope, players, excluding)
        || super::card_sets::shuffle_around(scope, players, excluding)
    {
        return Ok(());
    }
    if let Some(result) = super::shuffle_left_out::lower(lowering, scope, players, excluding) {
        return result;
    }
    if scope.search_single.is_some() {
        return super::search::shuffle_single(lowering, scope, operation, players, excluding);
    }
    if excluding.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("shuffle that leaves named cards out"),
        ));
    }
    if let Some(result) = super::library_transfer::finish(lowering, scope, players) {
        return result;
    }
    let player = lowering.field("players", |lowering| {
        players::lower_single_player(lowering, scope, players)
    })?;
    let bound = scope
        .object_choice
        .as_ref()
        .filter(|_| !scope.selections.is_empty())
        .map(|choice| choice.maximum)
        .or_else(|| {
            scope
                .instruction_library
                .as_ref()
                .map(|binding| binding.filter.maximum)
        })
        .or_else(|| super::card_sets::searched(scope))
        .unwrap_or(1);
    apply(scope, ActionKind::ShuffleLibrary, vec![player], bound);
    Ok(())
}

/// Mill the top cards of each affected library into that player's
/// graveyard at the same time (rules 701.17 and 608.2h).
/// The runtime's counter adjustment decision retains a single validated
/// target and asks the ability's controller once per kind present at resolution.
fn adjust_each_counter_kind(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let invalid = |lowering: &mut Lowering| {
        lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("counter adjustment decision"),
        )
    };
    // The decision reads the counters of one announced target.
    if let ir::Operation::EachCounterKind { among, .. } = operation
        && !matches!(among, ir::ObjectSet::One(ir::ObjectRef::Target { .. }))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("counter kind decision over several permanents"),
        ));
    }
    let ir::Operation::EachCounterKind {
        actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        among: ir::ObjectSet::One(ir::ObjectRef::Target { slot, index }),
        options,
        optional: false,
    } = operation
    else {
        return Err(invalid(lowering));
    };
    let [
        ir::CounterStep::PutThatKind(put),
        ir::CounterStep::RemoveThatKind(remove),
    ] = options.as_slice()
    else {
        return Err(invalid(lowering));
    };
    let same_target = |object: &ir::ObjectRef| {
        matches!(object, ir::ObjectRef::Target { slot: other_slot, index: other_index }
            if other_slot.0 == slot.0 && other_index == index)
    };
    if !same_target(put)
        || !same_target(remove)
        || scope.resolution != super::bindings::Resolution::Triggered
        || scope.extent != super::bindings::Extent::Whole
        || scope.optional_resolution
        || scope.payment.is_some()
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
    {
        return Err(invalid(lowering));
    }
    let target = scope
        .bindings
        .target(slot.0, *index)
        .filter(|t| t.permanent)
        .ok_or_else(|| invalid(lowering))?
        .register;
    let chooser = scope.controller();
    apply(
        scope,
        ActionKind::AdjustExistingCounters,
        vec![target, chooser],
        MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

mod counter_totals;
/// Removing a fixed number of counters is a negative counter change.
/// Removing all kinds from one target uses the live counter list (CR 122).
mod double_counters;
mod move_counters;
pub(super) use move_counters::chosen as counted_number;
pub(super) use move_counters::transfer_conditions;
#[cfg(test)]
mod removal_count_tests;
mod remove_counters;
use double_counters::double_counters;
pub(super) use move_counters::smaller as smaller_number;
pub(super) use remove_counters::choose_kind;
use remove_counters::remove_counters;
pub(super) use remove_counters::{marked_land_removal, replacement_event_removal};

/// One modification of the pending untap event.
pub(super) fn untap_replacement_fact(
    operation: &ir::Operation,
) -> Option<super::bindings::UntapReplacementFact> {
    use super::bindings::UntapReplacementFact as Fact;
    if matches!(
        operation,
        ir::Operation::ModifyEvent {
            change: ir::EventChange::Cancel
        }
    ) {
        Some(Fact::Cancel)
    } else {
        replacement_event_removal(operation).map(Fact::RemoveEventCounters)
    }
}

/// Emit a source counter proposal capped against the current total. The
/// resolution choice is separate from announced X and must be installed by
/// the frame before its parameter can be bound by the runtime.
fn put_counters_capped(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::PutCountersCapped {
        object: ir::ObjectRef::Source,
        kind,
        amount: ir::Expr::AnnouncedX,
        at_most: ir::Expr::Constant(maximum),
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    if u32::try_from(*maximum).is_err()
        || scope.resolution != super::bindings::Resolution::Activated
        || !scope.variable_x
        || scope.extent != super::bindings::Extent::Whole
        || !scope.final_step
        || !scope.emitter.body_is_empty()
    {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    }
    let counter = lowering.field("kind", |lowering| vocabulary::counter_kind(lowering, kind))?;
    if scope.number_choice.is_some() || scope.bindings.announces() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("resolution number choice"),
        ));
    }
    let source = lowering.field("object", |lowering| {
        objects::lower_object(lowering, scope, &ir::ObjectRef::Source)
    })?;
    let amount = scope.emitter.parameter(ValueType::Int);
    let tag = scope.emitter.constant(counter.runtime_tag());
    let maximum = scope.emitter.constant(*maximum);
    let current = scope.emitter.register(ValueType::Int);
    let remaining = scope.emitter.register(ValueType::Int);
    let excess = scope.emitter.register(ValueType::Int);
    let bounded = scope.emitter.register(ValueType::Int);
    scope.emitter.require(Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: current,
        kind: vizier_rules::QueryKind::ObjectCounterCount,
        inputs: vec![source, tag],
    });
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: remaining,
        left: maximum,
        right: current,
    });
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: excess,
        left: amount,
        right: remaining,
    });
    scope.emitter.push(Operation::CheckedSubtractFloorZero {
        out: bounded,
        left: amount,
        right: excess,
    });
    propose(
        scope,
        ProposalKind::CounterChange,
        Capability::CounterChangeProposal,
        &[source, tag, bounded],
    );
    scope
        .keywords
        .extend(crate::GrantedKeyword::from_counter(counter));
    scope.number_choice = Some(Box::new(crate::ResolutionNumberChoiceDefinition {
        variable: 1,
        minimum: crate::ResolutionNumberExpression::Constant(0),
        maximum: crate::ResolutionNumberExpression::ActivationVariable { variable: 0 },
    }));
    Ok(())
}

/// Count the battlefield Auras and Equipment attached to the source, except
/// the granting incarnation. This is the deployed action's count operand.
fn attachment_counter_amount(amount: &ir::Expr) -> bool {
    use oracle_ir_grammar::model::mtg_types::SubType;
    let ir::Expr::CountObjects(objects) = amount else {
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
    parts.len() == 3
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::AnyOf(types)
            if types.len() == 2
                && types.iter().any(|t| matches!(t, ir::ObjectFilter::Subtype(SubType::Aura)))
                && types.iter().any(|t| matches!(t, ir::ObjectFilter::Subtype(SubType::Equipment)))))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::GrantingObject))))
        && parts.iter().any(|part| matches!(part, ir::ObjectFilter::AttachedTo(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source))))
}

fn put_counters(
    lowering: &mut Lowering,
    scope: &mut Scope,
    placement: &ir::CounterPlacement,
) -> Lowered<()> {
    if source_count::place_before_count(scope, placement).is_some() {
        return Ok(());
    }
    if counter_control::consume_empty_group(scope, placement) {
        return Ok(());
    }
    if !scope.emitter.body_is_empty() {
        scope.conditional_grant_counter_prefix = None;
    }
    if scope.final_step
        && scope.extent == Extent::Step
        && scope.granting_object_available
        && placement.selection.is_none()
        && matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 1)
        )
        && matches!(&placement.recipients, ir::Recipients::Objects(ir::ObjectSet::Created(id))
            if Some(id.0) == scope.attachment_token_receipt)
        && attachment_counter_amount(&placement.amount)
        && let Some(excluded) = scope.emitter.attachment_counter_token()
    {
        scope.granting_object = Some(excluded);
        scope.attachment_token_receipt = None;
        return Ok(());
    }
    if scope.prevention_payload {
        let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
            &placement.recipients
        else {
            return Err(lowering.refuse(
                "CounterPlacement",
                placement,
                NodeCapability::Slot("prevention counter recipient"),
            ));
        };
        let Some(result) = super::values::prevention_receipt(&placement.amount) else {
            return Err(lowering.refuse(
                "Expr",
                &placement.amount,
                NodeCapability::Binding("prevention receipt"),
            ));
        };
        if placement.selection.is_some() || scope.prevention_counter.is_some() {
            return Err(lowering.refuse(
                "CounterPlacement",
                placement,
                NodeCapability::Slot("prevention counter placement"),
            ));
        }
        let counter = vocabulary::counter_kind(lowering, &placement.kind)?;
        scope.prevention_counter = Some((result, slot.0, *index, counter));
        return Ok(());
    }
    if scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == Extent::Step
        && !scope.final_step
        && scope.emitter.program_is_empty()
        && scope.bindings.has_source()
        && !scope.bindings.announces()
        && scope.attached_counter.is_none()
        && lowering.host_type() == Some(crate::PermanentType::Creature)
        && placement.selection.is_none()
        && matches!(&placement.recipients, ir::Recipients::Objects(ir::ObjectSet::One(object)) if attached_current(object))
        && matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 0)
        )
        && matches!(placement.amount, ir::Expr::Constant(1))
    {
        scope.attached_counter = Some(super::bindings::AttachedCounter::HostPlaced);
        return Ok(());
    }
    if scope.subject_role == super::event_subject::Role::AttachedAttacker
        && scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Step
        && !scope.final_step
        && scope.emitter.program_is_empty()
        && !scope.bindings.announces()
        && scope.attached_counter.is_none()
        && placement.selection.is_none()
        && matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject))
        )
        && matches!(
            placement.kind,
            oracle_ir::counter::CounterKind::PowerToughness(1, 1)
        )
        && matches!(placement.amount, ir::Expr::Constant(1))
    {
        scope.attached_counter = Some(super::bindings::AttachedCounter::Placed);
        scope.uses_attached_object = true;
        return Ok(());
    }
    if let Some(selection) = &placement.selection {
        return chosen_counters::place(lowering, scope, placement, selection);
    }
    // A source-relative proposal must not turn the source into a target:
    // the rest of the ability still resolves if that incarnation has left.
    if scope.resolution == super::bindings::Resolution::Activated
        && scope.extent == super::bindings::Extent::Step
        && !scope.final_step
        && !scope.bindings.announces()
        && lowering.single_entry_value() == Some(crate::EntryValueKind::Color)
        && scope.source_counter_choice.is_none()
        && matches!(placement.amount, ir::Expr::Constant(1))
        && matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && let Some(source) = scope.source_information_target()
    {
        let kind = vocabulary::counter_kind(lowering, &placement.kind)?;
        scope.source_counter_choice = Some(source);
        scope
            .keywords
            .extend(crate::GrantedKeyword::from_counter(kind));
        let counter = scope.emitter.constant(kind.runtime_tag());
        let amount = values::nonnegative(lowering, scope, &placement.amount)?;
        propose(
            scope,
            ProposalKind::CounterChange,
            Capability::CounterChangeProposal,
            &[source, counter, amount],
        );
        return Ok(());
    }
    if matches!(&placement.amount, ir::Expr::DistributedShare(slot) if slot.0 == 0) {
        return divided_counters::lower(lowering, scope, placement);
    }
    let first_target_placement = scope.emitter.body_is_empty();
    let source_placement = scope.resolution == super::bindings::Resolution::Triggered
        && scope.extent == super::bindings::Extent::Step
        && !scope.final_step
        && scope.emitter.body_is_empty()
        && matches!(
            placement.recipients,
            ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(placement.amount, ir::Expr::Constant(1));
    objects::each_recipient(
        lowering,
        scope,
        &placement.recipients,
        |lowering, scope| {
            let kind = lowering.field("kind", |lowering| {
                vocabulary::counter_kind(lowering, &placement.kind)
            });
            let amount = lowering.field("amount", |lowering| {
                values::nonnegative(lowering, scope, &placement.amount)
            });
            let (kind, amount) = (kind?, amount?);
            scope
                .keywords
                .extend(crate::GrantedKeyword::from_counter(kind));
            Ok((kind, scope.emitter.constant(kind.runtime_tag()), amount))
        },
        |scope, recipient, (kind, counter, amount)| {
            if source_placement {
                scope.source_counter_placement = Some((kind, recipient, counter));
            }
            if let Some(actor) = scope.other_payer {
                // A cost is its own instruction. Its receipt makes the
                // change visible to the paid branch (rules 118.12, 608.2c).
                let out = scope.emitter.register(ValueType::Int);
                scope.emitter.require(Capability::CounterChangeProposal);
                scope.emitter.push(Operation::ProposeEventWithResult {
                    out,
                    kind: ProposalKind::CounterChange,
                    inputs: vec![recipient, counter, amount, actor],
                });
            } else {
                propose(
                    scope,
                    ProposalKind::CounterChange,
                    Capability::CounterChangeProposal,
                    &[recipient, counter, amount],
                );
            }
        },
    )?;
    if scope.resolution == super::bindings::Resolution::Activated
        && scope.extent == Extent::Step
        && !scope.final_step
        && placement.selection.is_none()
        && matches!(placement.amount, ir::Expr::Constant(1))
        && let ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) =
            &placement.recipients
        && let Ok(counter) = vocabulary::counter_kind(lowering, &placement.kind)
    {
        scope.target_counter_placement = Some((slot.0, *index, counter));
        if first_target_placement {
            scope.conditional_grant_counter_prefix = Some((slot.0, *index));
        }
    }
    Ok(())
}

pub(super) fn propose(
    scope: &mut Scope,
    kind: ProposalKind,
    capability: Capability,
    inputs: &[vizier_rules::Register],
) {
    scope.emitter.require(capability);
    scope.emitter.push(Operation::ProposeEvent {
        kind,
        inputs: inputs.to_vec(),
    });
}

#[cfg(test)]
#[path = "capped_counter_tests.rs"]
mod capped_counter_tests;

#[cfg(test)]
#[path = "life_exchange_tests.rs"]
mod life_exchange_tests;

#[cfg(test)]
#[path = "variable_damage_tests.rs"]
mod variable_damage_tests;

#[cfg(test)]
#[path = "operation/effect_on_tests.rs"]
mod effect_on_tests;

#[cfg(test)]
#[path = "attached_sacrifice_and_life_tests.rs"]
mod attached_sacrifice_and_life_tests;

#[cfg(test)]
#[path = "random_combat_tests.rs"]
mod random_combat_tests;

/// The players whose hand a printed set names.
fn hand_players(objects: &ir::ObjectSet) -> Option<&ir::PlayerSet> {
    if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players,
            },
        ..
    } = objects
    {
        Some(players)
    } else {
        None
    }
}

/// The cards that the players of a loop chose from their own hands.
fn own_cards_of_each(scope: &Scope, objects: &ir::ObjectSet) -> Option<vizier_rules::Register> {
    let result = super::objects::chosen_result(objects)?;
    scope
        .joint_choices
        .get(&result)
        .filter(|joint| joint.hands)?;
    scope.selections.get(&result).map(|&(cards, _)| cards)
}

/// The cards that an earlier instruction of this resolution chose.
fn chosen_cards(scope: &Scope, objects: &ir::ObjectSet) -> Option<vizier_rules::Register> {
    let result = super::objects::chosen_result(objects)?;
    scope.offered.get(&result)?;
    scope.selections.get(&result).map(|&(cards, _)| cards)
}

fn reveal(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
) -> Lowered<()> {
    if let Some(super::bindings::HandSymbols::Selected(result)) = scope.hand_symbols
        && super::objects::selected_result(objects) == Some(result)
    {
        scope.hand_symbols = Some(super::bindings::HandSymbols::Revealed(result));
        return Ok(());
    }
    if super::search::reveal_selection(scope, objects) {
        Ok(())
    } else if !scope.paying_cost
        && let Some(result) = super::card_sets::reveal(lowering, scope, objects)
    {
        result
    } else if matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                ..
            },
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::Any,
        }
    ) {
        let objects::Inspection::Hand(owner) = objects::inspect_zone(lowering, scope, objects)?
        else {
            unreachable!("hand zone was checked")
        };
        let region = movement::resolve_region(scope, RegionKind::Hand, Some(owner));
        let cards = scope.emitter.register(ValueType::ObjectSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: cards,
            selector: vizier_rules::SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        let viewers = players::turn_order(scope);
        propose(
            scope,
            ProposalKind::Reveal,
            Capability::RevealProposal,
            &[cards, viewers],
        );
        super::card_sets::revealed_whole_hand(scope, owner, cards);
        if let Some(players) = hand_players(objects) {
            super::card_sets::saw_hand(scope, players, None, true);
        }
        scope.revealed_hand = Some((owner, cards));
        Ok(())
    } else if let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Hand,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = objects
        && !scope.paying_cost
    {
        super::card_sets::reveal_hand_part(lowering, scope, players, filter, None, false)
    } else if scope.paying_cost {
        top_card::reveal(lowering, scope, operation, objects)
    } else if let Some(cards) = own_cards_of_each(scope, objects) {
        super::card_sets::show(scope, cards);
        scope.revealed_by_each = Some(cards);
        Ok(())
    } else if let Some(cards) =
        chosen_cards(scope, objects).or_else(|| super::card_sets::chosen_union(scope, objects))
    {
        let viewers = players::turn_order(scope);
        propose(
            scope,
            ProposalKind::Reveal,
            Capability::RevealProposal,
            &[cards, viewers],
        );
        Ok(())
    } else {
        Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("reveal of cards that no instruction holds"),
        ))
    }
}

#[cfg(test)]
#[path = "printing_sacrifice_tests.rs"]
mod printing_sacrifice_tests;

#[cfg(test)]
#[path = "opponent_target_damage_tests.rs"]
mod opponent_target_damage_tests;

/// The same attached incarnation supplies all operands of the staged action.
fn attached_current(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedToCurrentOrLastKnown(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

#[cfg(test)]
#[path = "revealed_hand_tests.rs"]
mod revealed_hand_tests;

#[cfg(test)]
#[path = "operation/game_effect_tests.rs"]
mod game_effect_tests;

#[cfg(test)]
#[path = "operation/attachment_token_tests.rs"]
mod attachment_token_tests;

mod energy;
pub(super) use energy::energy_cast_fact;

mod regeneration;
use regeneration::regenerate;

#[cfg(test)]
#[path = "operation/destruction_payment_tests.rs"]
mod destruction_payment_tests;

/// One unconditional charge counter placed on the source.
#[path = "counter_source.rs"]
mod counter_source;
pub(super) use counter_source::source_charge_counter;

mod controlled_hand;

mod chosen_counters;
pub(super) use chosen_counters::each_player_places;
mod counter_control;
use counter_control::counter_control_operation;
mod spent_x;
use spent_x::spent_x_operation;
mod library_look;
use library_look::{LibraryLook, look_at_top};

#[path = "operation_aura_return.rs"]
mod aura_return;
pub(super) use aura_return::aura_return_fact;
