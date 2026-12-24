//! Resumable per-object destruction with an any-player life payment offer.

use std::collections::BTreeSet;

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{
    BoundaryPlan, InitialMutation, ResolutionAnswers, ResolutionDecision, faulted, rejected,
};
use super::evaluator::{DestroySelection, ProgramEffect};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::resolve::{start_resolving, stop_resolving};
use super::{CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, MagicEventKind, ObjectReference, ObjectRole, RulesSource, StackChoices, VariableId,
};

const MARKER: VariableId = VariableId(u32::MAX - 100);
const OBJECT_INDEX: VariableId = VariableId(u32::MAX - 101);
const PLAYER_INDEX: VariableId = VariableId(u32::MAX - 102);
const LIFE: VariableId = VariableId(u32::MAX - 103);
const REGENERATION: VariableId = VariableId(u32::MAX - 104);
const PLAYER_COUNT: VariableId = VariableId(u32::MAX - 105);
const PLAYER_BASE: u32 = u32::MAX - 1_000;
const UNPAID_BASE: u32 = PLAYER_BASE - vizier_rules::MAXIMUM_BOUNDED_ITEMS as u32;
const UNPAID_WORD_BITS: usize = i64::BITS as usize - 1;
const UNPAID_WORDS: usize =
    (vizier_rules::MAXIMUM_BOUNDED_ITEMS as usize).div_ceil(UNPAID_WORD_BITS);

#[path = "destruction_life_payment_queries.rs"]
mod queries;
pub(super) use queries::{current_payer, payment_life, valid_payment_choices};

#[path = "destruction_life_payment_choice.rs"]
pub(super) mod choice;

#[path = "destruction_life_allocation.rs"]
pub(super) mod allocation;

#[cfg(test)]
#[path = "destruction_life_payment_tests.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Order,
    Payment,
    Destruction,
}

struct PaymentContext {
    phase: Phase,
    objects: Vec<ObjectId>,
    object_index: usize,
    unpaid: BTreeSet<usize>,
    players: Vec<PlayerId>,
    player_index: usize,
    life: i64,
    regeneration_allowed: bool,
}

impl PaymentContext {
    fn current_object(&self) -> Option<ObjectId> {
        self.objects.get(self.object_index).copied()
    }

    fn current_player(&self) -> Option<PlayerId> {
        self.players.get(self.player_index).copied()
    }
}

pub(super) fn begin_for_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    effects: &[ProgramEffect],
) -> Option<MagicOutcome> {
    let [
        ProgramEffect::LifePaymentProtectedObjectSet {
            objects,
            regeneration_allowed,
            life,
        },
    ] = effects
    else {
        return None;
    };
    Some(allocation::resolve(
        engine,
        meta,
        spell_object,
        objects,
        *regeneration_allowed,
        *life,
    ))
}

pub(super) fn is_active(engine: &MagicEngine, spell_object: ObjectId) -> bool {
    current(engine, spell_object).is_some()
}

pub(super) fn pays_life_on_resolution(engine: &MagicEngine, subject: InFlightSubject) -> bool {
    let InFlightSubject::ResolutionSpell(object) = subject else {
        return false;
    };
    current(engine, object).is_some()
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    spell_object: ObjectId,
    sources: &[super::ManaAbilityActivation],
) -> MagicOutcome {
    let Some(context) = current(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if context.current_player() != Some(decision_player)
        || !sources.is_empty()
        || !can_pay(engine, decision_player, context.life)
    {
        return rejected(CommandRejection::CannotPay);
    }
    let Some(suspended) = take_valid_cursor(engine, meta, spell_object, Some(decision_player))
    else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let Some(before) = engine.player(decision_player).map(|player| player.life) else {
        engine.in_flight = Some(suspended);
        return rejected(CommandRejection::UnknownPlayer);
    };
    let life_change = MagicEventKind::LifeChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before,
        after: before
            .checked_sub(CheckedI64::new(context.life))
            .expect("affordable bounded life payment"),
    };
    continue_after_answer(
        engine,
        spell_object,
        context,
        true,
        Some(life_change),
        suspended,
    )
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
) -> MagicOutcome {
    let Some(context) = current(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let Some(suspended) = take_valid_cursor(engine, meta, spell_object, None) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    continue_after_answer(engine, spell_object, context, false, None, suspended)
}

fn take_valid_cursor(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    player: Option<PlayerId>,
) -> Option<InFlightAction> {
    let suspended = engine.in_flight.take()?;
    let valid = suspended.matches_resume_meta(meta)
        && suspended.subject == InFlightSubject::ResolutionSpell(spell_object)
        && player.is_none_or(|player| suspended.decision_player == player);
    if valid {
        Some(suspended)
    } else {
        engine.in_flight = Some(suspended);
        None
    }
}

fn continue_after_answer(
    engine: &mut MagicEngine,
    spell_object: ObjectId,
    mut context: PaymentContext,
    paid: bool,
    life_change: Option<MagicEventKind>,
    suspended: InFlightAction,
) -> MagicOutcome {
    let object_finished =
        paid || context.player_index.checked_add(1) == Some(context.players.len());
    if object_finished {
        if !paid {
            context.unpaid.insert(context.object_index);
        }
        context.next_object();
    } else {
        context.player_index += 1;
    }
    let continuing = advance_to_offer(engine, &mut context, life_change.as_ref());
    let plan = BoundaryPlan {
        middle: life_change.into_iter().collect(),
        ..BoundaryPlan::default()
    };
    let continuation_meta = suspended.meta;
    let outcome = if continuing {
        suspend(engine, continuation_meta, spell_object, &context, plan)
    } else {
        finish_unpaid(
            engine,
            continuation_meta,
            spell_object,
            context,
            plan,
            Vec::new(),
        )
    };
    if matches!(
        outcome,
        MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
    ) {
        engine.in_flight = Some(suspended);
    }
    outcome
}

fn advance_to_offer(
    engine: &MagicEngine,
    context: &mut PaymentContext,
    life_change: Option<&MagicEventKind>,
) -> bool {
    if context.current_object().is_none() {
        return false;
    }
    let new_object = context.players.is_empty();
    if new_object {
        context.players = eligible_players(engine, context.life);
        // The payment and next offer commit in one boundary. Do not offer
        // the following object to a player who just spent their last life.
        if let Some(MagicEventKind::LifeChanged { player, after, .. }) = life_change {
            context
                .players
                .retain(|candidate| candidate != player || after.get() >= context.life);
        }
    }
    if context.current_player().is_some() {
        context.phase = if new_object && context.objects.len() - context.object_index > 1 {
            Phase::Order
        } else {
            Phase::Payment
        };
        return true;
    }
    // No future payment is possible until the state changes. With no live
    // offer, every unvisited object therefore contributes an unpaid receipt.
    context
        .unpaid
        .extend(context.object_index..context.objects.len());
    context.object_index = context.objects.len();
    false
}

impl PaymentContext {
    fn next_object(&mut self) {
        // This only advances from an index within the frozen vector.
        self.object_index += 1;
        self.player_index = 0;
        self.players.clear();
    }
}

fn eligible_players(engine: &MagicEngine, life: i64) -> Vec<PlayerId> {
    engine
        .players_in_apnap_order()
        .into_iter()
        .filter(|player| can_pay(engine, *player, life))
        .collect()
}

fn can_pay(engine: &MagicEngine, player: PlayerId, life: i64) -> bool {
    u64::try_from(life)
        .is_ok_and(|life| super::life_paid_mana::can_pay_life(engine.rules_query(), player, life))
}

fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    context: &PaymentContext,
    plan: BoundaryPlan,
) -> MagicOutcome {
    let Some(player) = context.current_player() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let stage = match context.phase {
        Phase::Order => InFlightStage::ObjectChoice {
            candidates: context.objects[context.object_index..].to_vec(),
            chosen: Vec::new(),
        },
        Phase::Payment => InFlightStage::Payment(marked_choices(
            &match spell_state(engine, spell_object) {
                Some(spell) => spell.choices,
                None => return faulted(EngineFault::StackObject),
            },
            context,
        )),
        Phase::Destruction => return faulted(EngineFault::InvalidInFlightCursor),
    };
    suspend_phase(engine, meta, spell_object, context, plan, player, stage)
}

fn suspend_phase(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    context: &PaymentContext,
    mut plan: BoundaryPlan,
    player: PlayerId,
    stage: InFlightStage,
) -> MagicOutcome {
    let Some(spell) = spell_state(engine, spell_object) else {
        return faulted(EngineFault::StackObject);
    };
    let choices = marked_choices(&spell.choices, context);
    let changes = stack_choices_event(spell_object, &spell.choices, &choices);
    if plan.before.is_empty() {
        plan.middle.push(changes);
    } else {
        plan.before.push(changes);
    }
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        plan,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell_object),
            player,
            stage,
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    );
    if !matches!(outcome, MagicOutcome::Committed(_)) {
        return outcome;
    }
    let Some(cursor) = engine.in_flight.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    cursor.meta.base_revision = engine.state.revision;
    cursor.refresh_hash();
    match context.phase {
        Phase::Payment => engine.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        ),
        Phase::Order | Phase::Destruction => engine.pending_object_choice_decision().map_or_else(
            || faulted(EngineFault::DecisionRouting),
            MagicOutcome::SuspendedObjectChoice,
        ),
    }
}

fn finish_unpaid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    mut context: PaymentContext,
    mut plan: BoundaryPlan,
    chosen: Vec<ObjectId>,
) -> MagicOutcome {
    match stage_unpaid(engine, meta, spell_object, &context, &mut plan, &chosen) {
        Ok(None) => finish_with_destruction(engine, meta, spell_object, plan),
        Ok(Some((chooser, candidates))) => {
            context.phase = Phase::Destruction;
            context.players.clear();
            context.player_index = 0;
            suspend_phase(
                engine,
                meta,
                spell_object,
                &context,
                plan,
                chooser,
                InFlightStage::ObjectChoice { candidates, chosen },
            )
        }
        Err(error) => faulted(error),
    }
}

fn stage_unpaid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    context: &PaymentContext,
    plan: &mut BoundaryPlan,
    chosen: &[ObjectId],
) -> Result<Option<(PlayerId, Vec<ObjectId>)>, EngineFault> {
    if context.unpaid.is_empty() {
        return Ok(None);
    }
    let destruction = if plan.middle.is_empty() {
        plan_destruction(engine, context, chosen)
    } else {
        // The final payment can change conditions relevant to destruction.
        // Determine the batch from the state after that life payment.
        match engine.preview_initial_mutations(
            &engine.state,
            RulesSource::Object(ObjectReference::Live(spell_object)),
            CauseRef::Command(meta.command_id),
            vec![InitialMutation::Events(plan.middle.clone())],
        ) {
            Ok((state, _)) => {
                engine.query_staged_state(state, |view| plan_destruction(view, context, chosen))
            }
            Err(error) => Err(error.into()),
        }
    };
    match destruction {
        Ok(destruction) => {
            plan.middle.extend(destruction.mutations);
            if !destruction.requests.is_empty() {
                plan.middle_zone_change_batches.push(destruction.requests);
            }
            Ok(None)
        }
        Err(error) => super::resolution_evaluation::destruction::offered(engine, error).map(Some),
    }
}

fn plan_destruction(
    engine: &MagicEngine,
    context: &PaymentContext,
    chosen: &[ObjectId],
) -> Result<super::resolve::DestructionPlan, super::umbra_armor::PlanError> {
    let selection = DestroySelection::Objects(
        context
            .unpaid
            .iter()
            .map(|index| ObjectReference::Live(context.objects[*index]))
            .collect(),
    );
    super::resolution_evaluation::destruction::plan(
        engine,
        selection,
        context.regeneration_allowed,
        chosen,
    )
}

fn finish_with_destruction(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    plan: BoundaryPlan,
) -> MagicOutcome {
    let plan = match final_plan(engine, spell_object, plan) {
        Ok(plan) => plan,
        Err(error) => return faulted(error),
    };
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        plan,
        engine.priority_starter(),
    )
}

fn final_plan(
    engine: &MagicEngine,
    spell: ObjectId,
    mut plan: BoundaryPlan,
) -> Result<BoundaryPlan, EngineFault> {
    let owner = engine.owner(spell).ok_or(EngineFault::SpellOwner)?;
    let request = super::adventure_layout::resolved_spell_move(engine.rules_query(), spell, owner)?;
    plan.zone_change_batches.push(vec![request]);
    plan.after.push(stop_resolving(engine, spell));
    Ok(plan)
}
fn current(engine: &MagicEngine, spell_object: ObjectId) -> Option<PaymentContext> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionSpell(spell_object) {
        return None;
    }
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    queries::validated_context(engine, spell_object, choices)
}

fn marked_choices(base: &StackChoices, context: &PaymentContext) -> StackChoices {
    let mut choices = base.clone();
    choices.modes.clear();
    choices.target_groups.clear();
    choices.divisions.clear();
    choices.ordered_objects = context
        .objects
        .iter()
        .copied()
        .map(ObjectReference::Live)
        .collect();
    choices.variables.retain(|key, _| !is_marker(*key));
    choices.variables.insert(
        MARKER,
        CheckedI64::new(match context.phase {
            Phase::Order => 1,
            Phase::Payment => 2,
            Phase::Destruction => 3,
        }),
    );
    choices.variables.insert(
        OBJECT_INDEX,
        CheckedI64::new(i64::try_from(context.object_index).expect("bounded object index")),
    );
    choices.variables.insert(
        PLAYER_INDEX,
        CheckedI64::new(i64::try_from(context.player_index).expect("bounded player index")),
    );
    choices
        .variables
        .insert(LIFE, CheckedI64::new(context.life));
    choices.variables.insert(
        REGENERATION,
        CheckedI64::new(i64::from(context.regeneration_allowed)),
    );
    choices.variables.insert(
        PLAYER_COUNT,
        CheckedI64::new(i64::try_from(context.players.len()).expect("bounded player count")),
    );
    for (index, player) in context.players.iter().enumerate() {
        choices
            .variables
            .insert(player_key(index), CheckedI64::new(i64::from(player.0)));
    }
    let mut words = [0_i64; UNPAID_WORDS];
    for index in &context.unpaid {
        words[index / UNPAID_WORD_BITS] |= 1_i64 << (index % UNPAID_WORD_BITS);
    }
    for (word, bits) in words.into_iter().enumerate().filter(|(_, bits)| *bits != 0) {
        choices
            .variables
            .insert(unpaid_key(word), CheckedI64::new(bits));
    }
    choices
}

fn parse_choices(choices: &StackChoices) -> Option<PaymentContext> {
    let phase = match choices.variables.get(&MARKER)?.get() {
        1 => Phase::Order,
        2 => Phase::Payment,
        3 => Phase::Destruction,
        _ => return None,
    };
    let player_count = index(choices, PLAYER_COUNT)?;
    let object_index = index(choices, OBJECT_INDEX)?;
    let player_index = index(choices, PLAYER_INDEX)?;
    let life = choices.variables.get(&LIFE)?.get();
    let regeneration_allowed = choices.variables.get(&REGENERATION)?.get() == 1;
    (life > 0).then_some(())?;
    let count = choices.ordered_objects.len();
    match phase {
        Phase::Order => {
            (player_index == 0 && player_count > 0 && object_index + 1 < count).then_some(())?;
        }
        Phase::Payment => (player_index < player_count && object_index < count).then_some(())?,
        Phase::Destruction => {
            (player_index == 0 && player_count == 0 && object_index == count).then_some(())?;
        }
    }
    let objects = choices
        .ordered_objects
        .iter()
        .map(|reference| match reference {
            ObjectReference::Live(object) => Some(*object),
            ObjectReference::LastKnown(_) => None,
        })
        .collect::<Option<Vec<_>>>()?;
    let players = (0..player_count)
        .map(|index| choices.variables.get(&player_key(index)))
        .map(|value| value.and_then(|value| u32::try_from(value.get()).ok()))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .map(PlayerId)
        .collect();
    let unpaid = (0..object_index)
        .filter(|index| {
            choices
                .variables
                .get(&unpaid_key(index / UNPAID_WORD_BITS))
                .is_some_and(|word| word.get() & (1_i64 << (index % UNPAID_WORD_BITS)) != 0)
        })
        .collect();
    Some(PaymentContext {
        phase,
        objects,
        object_index,
        unpaid,
        players,
        player_index,
        life,
        regeneration_allowed,
    })
}

fn index(choices: &StackChoices, key: VariableId) -> Option<usize> {
    usize::try_from(choices.variables.get(&key)?.get())
        .ok()
        .filter(|value| *value <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
}

fn is_marker(key: VariableId) -> bool {
    key.0 >= unpaid_key(UNPAID_WORDS - 1).0 && key.0 <= MARKER.0
}

fn unpaid_key(index: usize) -> VariableId {
    VariableId(UNPAID_BASE - u32::try_from(index).expect("bounded unpaid word index"))
}

fn player_key(index: usize) -> VariableId {
    VariableId(PLAYER_BASE - u32::try_from(index).expect("bounded player index"))
}

fn stack_choices_event(
    object: ObjectId,
    before: &StackChoices,
    after: &StackChoices,
) -> MagicEventKind {
    MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(before.clone()),
        after: Box::new(after.clone()),
    }
}

fn spell_state(engine: &MagicEngine, spell_object: ObjectId) -> Option<crate::state::SpellState> {
    match &engine.state.objects().get(spell_object)?.role {
        ObjectRole::Spell(spell) => Some(spell.as_ref().clone()),
        _ => None,
    }
}
