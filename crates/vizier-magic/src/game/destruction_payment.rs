//! Resumable destruction, payment offers, and one simultaneous damage event.

use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::command::{
    BoundaryPlan, BoundaryPreparation, ResolutionAnswers, ResolutionDecision, faulted,
    initial_mutations, rejected,
};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::payment::ManaSourcePaymentPlan;
use super::prevention::{DamageOrderChoice, DamageResolution};
use super::resolve::{start_resolving, stop_resolving};
use super::{
    CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    DamageEvent, DamageRecipient, MagicEventKind, ManaRequirement, ObjectReference, ObjectRole,
    RulesSource, SpellState, StackChoices, VariableId,
};

const MARKER: VariableId = VariableId(u32::MAX);
const INDEX: VariableId = VariableId(u32::MAX - 1);
const COST: VariableId = VariableId(u32::MAX - 2);
const DAMAGE: VariableId = VariableId(u32::MAX - 3);
const PLAYER_BASE: u32 = u32::MAX - 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PaymentContext {
    pub cost: i64,
    pub player: PlayerId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PaymentLedger {
    entries: Vec<PaymentEntry>,
    index: usize,
    damage: i64,
    cost: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaymentEntry {
    player: PlayerId,
    declined: bool,
}

struct AdvanceInput {
    ledger: PaymentLedger,
    declined: bool,
    source_plan: ManaSourcePaymentPlan,
    mana_change: Option<MagicEventKind>,
    suspended: Option<InFlightAction>,
}

struct BeginRequest<'a> {
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    objects: &'a [ObjectReference],
    regeneration_allowed: bool,
    damage: i64,
    payment: i64,
}

/// Begins the payment flow when a spell's resolution is exactly this effect.
pub(super) fn begin_for_effects(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    effects: &[super::evaluator::ProgramEffect],
) -> Option<MagicOutcome> {
    let [
        super::evaluator::ProgramEffect::DestroyObjectsThenDamageControllersUnlessPaid {
            objects,
            regeneration_allowed,
            damage,
            payment,
        },
    ] = effects
    else {
        return None;
    };
    Some(begin(
        engine,
        &BeginRequest {
            meta,
            spell_object,
            objects,
            regeneration_allowed: *regeneration_allowed,
            damage: *damage,
            payment: *payment,
        },
    ))
}

fn begin(engine: &mut MagicEngine, request: &BeginRequest<'_>) -> MagicOutcome {
    let meta = request.meta;
    let spell_object = request.spell_object;
    let objects = request.objects;
    let regeneration_allowed = request.regeneration_allowed;
    let damage = request.damage;
    let payment = request.payment;
    if damage <= 0 || payment <= 0 {
        return faulted(EngineFault::ProgramEvaluation);
    }
    let destruction = match super::resolution_evaluation::destruction::plan(
        engine,
        super::evaluator::DestroySelection::Objects(objects.to_vec()),
        regeneration_allowed,
        &[],
    ) {
        Ok(value) => value,
        Err(super::umbra_armor::PlanError::Fault(error)) => return faulted(error),
        Err(super::umbra_armor::PlanError::Choice { .. }) => {
            let evaluation =
                match super::resolution_evaluation::initial_evaluation(engine, spell_object) {
                    Ok(value) => value,
                    Err(error) => return faulted(error),
                };
            return super::resolution_evaluation::run(engine, meta, spell_object, evaluation, None);
        }
    };
    begin_after_replacements(engine, meta, spell_object, damage, payment, destruction)
}

pub(in crate::game) fn begin_after_replacements(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    damage: i64,
    payment: i64,
    destruction: super::resolve::DestructionPlan,
) -> MagicOutcome {
    let source = ObjectReference::Live(spell_object);
    let (mut plan, players) = match destruction_receipts(engine, meta, spell_object, destruction) {
        Ok(value) => value,
        Err(error) => return faulted(error),
    };
    let Some(player) = players.first().copied() else {
        return finish_resolution(engine, meta, spell_object, plan);
    };
    let Some(spell) = spell_state(engine, spell_object) else {
        return faulted(EngineFault::StackObject);
    };
    let ledger = PaymentLedger {
        entries: players
            .into_iter()
            .map(|player| PaymentEntry {
                player,
                declined: false,
            })
            .collect(),
        index: 0,
        damage,
        cost: payment,
    };
    plan.post_middle.push(stack_choices_event(
        spell_object,
        &spell.choices,
        &ledger.mark(&spell.choices),
    ));
    let outcome = engine.commit_resolution_pause(
        meta,
        RulesSource::Object(source),
        plan,
        ResolutionDecision {
            subject: InFlightSubject::ResolutionSpell(spell_object),
            player,
            stage: InFlightStage::Payment(ledger.mark(&StackChoices::default())),
            mana_abilities: Vec::new(),
            special_mana: Vec::new(),
            evaluation: None,
            answers: ResolutionAnswers::default(),
        },
    );
    if !matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_)
    ) {
        return outcome;
    }
    engine.pending_payment().map_or_else(
        || faulted(EngineFault::PaymentProjection),
        MagicOutcome::SuspendedPayment,
    )
}

fn destruction_receipts(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    spell: ObjectId,
    destruction: super::resolve::DestructionPlan,
) -> Result<(BoundaryPlan, Vec<PlayerId>), EngineFault> {
    let reference = ObjectReference::Live(spell);
    let mut before = (engine.active_flow().stack.resolving.as_ref() != Some(&reference))
        .then(|| start_resolving(engine, spell))
        .into_iter()
        .collect::<Vec<_>>();
    before.extend(destruction.mutations);
    let plan = BoundaryPlan {
        before,
        before_zone_change_batches: if destruction.requests.is_empty() {
            Vec::new()
        } else {
            vec![destruction.requests]
        },
        ..BoundaryPlan::default()
    };
    if plan.before_zone_change_batches.is_empty() {
        return Ok((plan, Vec::new()));
    }
    let (_, events) = engine.preview_boundary_prefix_events(
        meta,
        RulesSource::Object(reference),
        plan.clone(),
    )?;
    let land = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for(vizier_content_magic::PermanentType::Land.oracle_name())
        .ok_or(EngineFault::Characteristics)?;
    let battlefield = engine.location(crate::state::ZoneKind::Battlefield, None);
    let players = events
        .iter()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            transition.from.location == battlefield
                && transition
                    .last_known
                    .characteristics
                    .type_line
                    .card_types
                    .contains(&land)
        })
        .map(|transition| {
            transition
                .last_known
                .characteristics
                .controller
                .ok_or(EngineFault::SpellController)
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok((plan, in_apnap_order(engine, players)))
}

/// Orders one payment offer per destroyed object by CR 101.4, so each
/// controller answers in turn order while keeping one offer per object.
fn in_apnap_order(engine: &MagicEngine, players: Vec<PlayerId>) -> Vec<PlayerId> {
    let order = engine.players_in_apnap_order();
    let mut ordered = players;
    ordered.sort_by_key(|player| {
        order
            .iter()
            .position(|candidate| candidate == player)
            .unwrap_or(order.len())
    });
    ordered
}

pub(super) fn is_active(engine: &MagicEngine, spell_object: ObjectId) -> bool {
    current_payment(engine, spell_object).is_some()
}

pub(super) fn valid_payment_choices(
    engine: &MagicEngine,
    spell_object: ObjectId,
    choices: &StackChoices,
) -> bool {
    let Some(spell) = spell_state(engine, spell_object) else {
        return false;
    };
    current_ledger(engine, spell_object).is_some_and(|ledger| {
        PaymentLedger::parse(choices).as_ref() == Some(&ledger)
            && PaymentLedger::parse(&spell.choices).as_ref() == Some(&ledger)
            && ledger.matches_program(engine, &spell)
    })
}

pub(super) fn current_payment(
    engine: &MagicEngine,
    spell_object: ObjectId,
) -> Option<PaymentContext> {
    let ledger = current_ledger(engine, spell_object)?;
    Some(PaymentContext {
        player: ledger.payer()?,
        cost: ledger.cost,
    })
}

fn current_ledger(engine: &MagicEngine, spell_object: ObjectId) -> Option<PaymentLedger> {
    let cursor = engine.in_flight.as_ref()?;
    if cursor.subject != InFlightSubject::ResolutionSpell(spell_object) {
        return None;
    }
    let InFlightStage::Payment(choices) = &cursor.stage else {
        return None;
    };
    let ledger = PaymentLedger::parse(choices)?;
    (ledger.payer()? == cursor.decision_player).then_some(ledger)
}

pub(super) fn is_damage_order_active(engine: &MagicEngine, spell_object: ObjectId) -> bool {
    let query = engine.rules_query();
    query.is_resolving_object(spell_object)
        && engine.in_flight.as_ref().is_none_or(|cursor| {
            cursor.subject == InFlightSubject::ResolutionSpell(spell_object)
                && cursor.boundary_damage.is_none()
                && matches!(cursor.stage, InFlightStage::DamageOrder { .. })
        })
        && query
            .stack_spell(spell_object)
            .and_then(|spell| PaymentLedger::parse(&spell.choices))
            .is_some_and(|ledger| ledger.payer().is_none())
}

pub(super) fn validate_damage_proposal(
    engine: &MagicEngine,
    spell_object: ObjectId,
    proposed: &DamageEvent,
) -> Result<(), EngineFault> {
    if is_damage_order_active(engine, spell_object) {
        let spell = engine
            .rules_query()
            .stack_spell(spell_object)
            .ok_or(EngineFault::StackObject)?;
        if expected_damage_proposal(engine, spell_object, spell)?.as_ref() != Some(proposed) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
    }
    Ok(())
}

fn expected_damage_proposal(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &SpellState,
) -> Result<Option<DamageEvent>, EngineFault> {
    let Some(ledger) = PaymentLedger::parse(&spell.choices) else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if ledger.payer().is_some() || !ledger.matches_program(engine, spell) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let recipients = ledger.damage_recipients(engine)?;
    Ok((!recipients.is_empty())
        .then(|| super::trigger_damage::proposal(&ObjectReference::Live(spell_object), recipients)))
}

pub(super) fn resume_damage_order(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    spell: &SpellState,
) -> MagicOutcome {
    let proposal = match expected_damage_proposal(engine, spell_object, spell) {
        Ok(Some(proposal)) => proposal,
        Ok(None) => return faulted(EngineFault::InvalidInFlightCursor),
        Err(error) => return faulted(error),
    };
    match engine.damage_after_prevention(proposal) {
        Ok(DamageResolution::Complete { damage, mutations }) => {
            let suspended = engine.in_flight.take();
            let mut plan = BoundaryPlan::default();
            append_damage(&mut plan, damage, mutations);
            let outcome = finish_resolution(engine, meta, spell_object, plan);
            restore_on_refusal(engine, suspended, outcome)
        }
        Ok(DamageResolution::Choice(choice)) => engine.suspend_damage_order(
            meta,
            InFlightSubject::ResolutionSpell(spell_object),
            &choice,
        ),
        Err(error) => faulted(error),
    }
}

pub(super) fn finish_paid(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    decision_player: PlayerId,
    spell_object: ObjectId,
    sources: &[ManaAbilityActivation],
) -> MagicOutcome {
    let Some(ledger) = current_ledger(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    if ledger.payer() != Some(decision_player) {
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.decision_player != decision_player
            || value.subject != InFlightSubject::ResolutionSpell(spell_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    if spell_state(engine, spell_object).is_none() {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    }
    let Some(player) = engine.player(decision_player) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::UnknownPlayer);
    };
    let before_mana = player.mana.clone();
    let unlimited = engine.unlimited_mana_for(decision_player);
    // Only the floating mana the payer chose is spent, with what the
    // chosen sources make; the rest stays in the pool.
    let crate::game::mana_floating::Floating {
        chosen: floating_chosen,
        kept: floating_kept,
    } = engine.floating_for(suspended.as_ref(), decision_player);
    let mut payable_mana = floating_chosen;
    let special_sources = suspended
        .as_ref()
        .map_or(&[][..], |value| value.activated_special_mana.as_slice());
    let subject = InFlightSubject::ResolutionSpell(spell_object);
    let source_plan = match engine.source_activation_plan_for_subject(
        decision_player,
        subject,
        sources,
        special_sources,
        suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
        &mut payable_mana,
    ) {
        Ok(plan) => plan,
        Err(code) => {
            engine.in_flight = suspended;
            return rejected(code);
        }
    };
    let permissions = engine.mana_spend_permissions_for_subject(decision_player, subject);
    let Some(spent) = super::mana::spend_mana(
        &payable_mana,
        &[ManaRequirement::Generic(CheckedI64::new(ledger.cost))],
        &super::mana::ManaSpendKind::Other,
        &permissions,
        unlimited,
    ) else {
        engine.in_flight = suspended;
        return rejected(CommandRejection::CannotPay);
    };
    let mana_change = MagicEventKind::ManaChanged {
        game: engine.state.active_game_id(),
        player: decision_player,
        before: before_mana,
        after: floating_kept.into_iter().chain(spent.remaining).collect(),
    };
    advance(
        engine,
        meta,
        spell_object,
        AdvanceInput {
            ledger,
            declined: false,
            source_plan,
            mana_change: Some(mana_change),
            suspended,
        },
    )
}

pub(super) fn finish_declined(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
) -> MagicOutcome {
    let Some(ledger) = current_ledger(engine, spell_object) else {
        return rejected(CommandRejection::IllegalPaymentDecision);
    };
    let suspended = engine.in_flight.take();
    if suspended.as_ref().is_none_or(|value| {
        !value.matches_resume_meta(meta)
            || value.subject != InFlightSubject::ResolutionSpell(spell_object)
    }) {
        engine.in_flight = suspended;
        return rejected(CommandRejection::IllegalPaymentDecision);
    }
    advance(
        engine,
        meta,
        spell_object,
        AdvanceInput {
            ledger,
            declined: true,
            source_plan: ManaSourcePaymentPlan::default(),
            mana_change: None,
            suspended,
        },
    )
}

fn advance(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    input: AdvanceInput,
) -> MagicOutcome {
    let AdvanceInput {
        mut ledger,
        declined,
        source_plan,
        mana_change,
        suspended,
    } = input;
    let Some(spell) = spell_state(engine, spell_object) else {
        engine.in_flight = suspended;
        return faulted(EngineFault::StackObject);
    };
    if PaymentLedger::parse(&spell.choices).as_ref() != Some(&ledger) {
        engine.in_flight = suspended;
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    ledger.entries[ledger.index].declined = declined;
    ledger.index += 1;
    let source = RulesSource::Object(ObjectReference::Live(spell_object));
    let continuation_meta = suspended.as_ref().map_or(meta, |cursor| cursor.meta);
    let plan = BoundaryPlan {
        before: source_plan.mutations,
        before_zone_change_batches: source_plan.zone_change_batches,
        middle: mana_change.into_iter().collect(),
        post_middle: vec![stack_choices_event(
            spell_object,
            &spell.choices,
            &ledger.mark(&spell.choices),
        )],
        mana_activations: source_plan.mana_activations,
        ..BoundaryPlan::default()
    };
    super::mana_damage::retain_cursor(engine, &plan.mana_activations, suspended.as_ref());
    let plan = match super::mana_damage::prepare(engine, continuation_meta, &source, plan) {
        Ok(super::mana_damage::Plan::Complete(plan)) => *plan,
        Ok(super::mana_damage::Plan::Choice(choice, progress)) => {
            return super::mana_damage::suspend(engine, continuation_meta, &choice, progress);
        }
        Err(error) => return restore_on_refusal(engine, suspended, faulted(error)),
    };
    engine.in_flight = None;
    let outcome = if let Some(player) = ledger.payer() {
        let stage = InFlightStage::Payment(ledger.mark(&StackChoices::default()));
        pause(engine, continuation_meta, spell_object, plan, player, stage)
    } else {
        finish_after_payments(engine, continuation_meta, spell_object, plan, &ledger)
    };
    restore_on_refusal(engine, suspended, outcome)
}

fn restore_on_refusal(
    engine: &mut MagicEngine,
    suspended: Option<InFlightAction>,
    outcome: MagicOutcome,
) -> MagicOutcome {
    if matches!(
        outcome,
        MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
    ) {
        engine.in_flight = suspended;
    }
    outcome
}

fn finish_after_payments(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    mut plan: BoundaryPlan,
    ledger: &PaymentLedger,
) -> MagicOutcome {
    let recipients = match ledger.damage_recipients(engine) {
        Ok(recipients) => recipients,
        Err(error) => return faulted(error),
    };
    if recipients.is_empty() {
        return finish_resolution(engine, meta, spell_object, plan);
    }
    let source = ObjectReference::Live(spell_object);
    let staged = match engine.preview_boundary_prefix(
        meta,
        RulesSource::Object(source.clone()),
        plan.clone(),
    ) {
        Ok(state) => state,
        Err(error) => return faulted(error),
    };
    let proposal = super::trigger_damage::proposal(&source, recipients);
    match engine.query_staged_state(staged, |staged| staged.damage_after_prevention(proposal)) {
        Ok(DamageResolution::Complete { damage, mutations }) => {
            append_damage(&mut plan, damage, mutations);
            finish_resolution(engine, meta, spell_object, plan)
        }
        Ok(DamageResolution::Choice(DamageOrderChoice {
            player,
            proposal,
            choices,
            affected,
            options,
            ..
        })) => pause(
            engine,
            meta,
            spell_object,
            plan,
            player,
            InFlightStage::DamageOrder {
                proposal,
                choices,
                affected,
                options,
            },
        ),
        Err(error) => faulted(error),
    }
}

fn append_damage(
    plan: &mut BoundaryPlan,
    damage: Option<DamageEvent>,
    mutations: Vec<MagicEventKind>,
) {
    plan.post_middle.extend(mutations);
    plan.post_middle
        .extend(damage.map(MagicEventKind::DamageDealt));
}

fn pause(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    plan: BoundaryPlan,
    player: PlayerId,
    stage: InFlightStage,
) -> MagicOutcome {
    let payment = matches!(stage, InFlightStage::Payment(_));
    let outcome = engine.commit_resolution_pause_initial(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        initial_mutations(plan),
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
    if !matches!(
        outcome,
        MagicOutcome::Committed(_) | MagicOutcome::WorkYield(_)
    ) {
        return outcome;
    }
    let Some(cursor) = &mut engine.in_flight else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    cursor.meta.base_revision = engine.state.revision;
    cursor.refresh_hash();
    if payment {
        engine.pending_payment().map_or_else(
            || faulted(EngineFault::PaymentProjection),
            MagicOutcome::SuspendedPayment,
        )
    } else {
        engine.pending_damage_order().map_or_else(
            || faulted(EngineFault::DecisionRouting),
            MagicOutcome::SuspendedDamageOrder,
        )
    }
}

impl PaymentLedger {
    fn payer(&self) -> Option<PlayerId> {
        self.entries.get(self.index).map(|entry| entry.player)
    }

    fn matches_program(&self, engine: &MagicEngine, spell: &SpellState) -> bool {
        use vizier_rules::{ActionKind, inspect_invocations};
        engine.pack.verified_program(spell.program).is_some_and(|(program, _)| {
            let invocations = inspect_invocations(program);
            matches!(invocations.actions.as_slice(), [action]
                if action.kind == ActionKind::PayOrTakeDamageForDestroyedObjects
                    && action.integer_inputs.as_slice() == [None, None, Some(self.damage), Some(self.cost)])
        })
    }

    fn damage_recipients(&self, engine: &MagicEngine) -> Result<Vec<DamageRecipient>, EngineFault> {
        // Each controller pays separately for each land. Damage to a player
        // from this spell is one instance, with all recipients in APNAP order.
        let mut recipients = Vec::new();
        for group in self
            .entries
            .chunk_by(|left, right| left.player == right.player)
        {
            let count = group.iter().filter(|entry| entry.declined).count();
            if count > 0 {
                let amount = self
                    .damage
                    .checked_mul(i64::try_from(count).map_err(|_| EngineFault::ProgramEvaluation)?)
                    .ok_or(EngineFault::ProgramEvaluation)?;
                recipients.push(DamageRecipient::Player {
                    game: engine.state.active_game_id(),
                    player: group[0].player,
                    amount: CheckedI64::new(amount),
                });
            }
        }
        Ok(recipients)
    }

    fn mark(&self, base: &StackChoices) -> StackChoices {
        let mut choices = base.clone();
        choices.modes.clear();
        choices.target_groups.clear();
        choices.divisions.clear();
        choices.ordered_objects.clear();
        choices.variables.insert(MARKER, CheckedI64::new(1));
        choices.variables.insert(
            INDEX,
            CheckedI64::new(i64::try_from(self.index).expect("bounded payment index")),
        );
        choices.variables.insert(COST, CheckedI64::new(self.cost));
        choices
            .variables
            .insert(DAMAGE, CheckedI64::new(self.damage));
        for (index, entry) in self.entries.iter().enumerate() {
            // Each entry retains the controller and whether that object was
            // unpaid. The sign distinguishes a decline even for player zero.
            let player = i64::from(entry.player.0);
            let value = if entry.declined { -player - 1 } else { player };
            choices
                .variables
                .insert(player_key(index), CheckedI64::new(value));
        }
        choices
    }

    fn parse(choices: &StackChoices) -> Option<Self> {
        if !choices.modes.is_empty()
            || !choices.target_groups.is_empty()
            || !choices.divisions.is_empty()
            || !choices.ordered_objects.is_empty()
            || choices.variables.get(&MARKER)?.get() != 1
        {
            return None;
        }
        let index = usize::try_from(choices.variables.get(&INDEX)?.get()).ok()?;
        let damage = choices.variables.get(&DAMAGE)?.get();
        let cost = choices.variables.get(&COST)?.get();
        let mut entries = Vec::new();
        for offset in 0..usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            let Some(value) = choices
                .variables
                .get(&player_key(offset))
                .map(|value| value.get())
            else {
                break;
            };
            let declined = value < 0;
            if declined && offset >= index {
                return None;
            }
            let player = if declined { -(value + 1) } else { value };
            entries.push(PaymentEntry {
                player: PlayerId(u32::try_from(player).ok()?),
                declined,
            });
        }
        if entries.is_empty() || index > entries.len() || damage <= 0 || cost <= 0 {
            return None;
        }
        Some(Self {
            entries,
            index,
            damage,
            cost,
        })
    }
}

impl crate::SemanticPendingPayment {
    /// The number of consecutive offers for this payer in a spell that charges
    /// separately for each object it just destroyed.
    #[must_use]
    pub fn consecutive_destruction_costs(&self) -> Option<usize> {
        if !matches!(
            self.subject,
            crate::SemanticPendingSubject::ResolutionSpell(_)
        ) {
            return None;
        }
        let choices = self.announcement.choices.as_ref()?;
        let ledger = PaymentLedger::parse(&StackChoices {
            variables: choices.variables.iter().copied().collect(),
            ..StackChoices::default()
        })?;
        if ledger.payer()? != self.decision_player
            || self.remaining.as_slice() != [ManaRequirement::Generic(ledger.cost.into())]
        {
            return None;
        }
        Some(
            ledger.entries[ledger.index..]
                .iter()
                .take_while(|entry| entry.player == self.decision_player)
                .count(),
        )
    }
}

fn player_key(index: usize) -> VariableId {
    VariableId(PLAYER_BASE - u32::try_from(index).expect("bounded payment index"))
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

fn finish_resolution(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    spell_object: ObjectId,
    mut plan: BoundaryPlan,
) -> MagicOutcome {
    let Some(owner) = engine.owner(spell_object) else {
        return faulted(EngineFault::SpellOwner);
    };
    let request = match super::adventure_layout::resolved_spell_move(
        engine.rules_query(),
        spell_object,
        owner,
    ) {
        Ok(request) => request,
        Err(error) => return faulted(error),
    };
    plan.zone_change_batches.push(vec![request]);
    plan.after.push(stop_resolving(engine, spell_object));
    let plan = match engine.prepare_boundary_plan(plan) {
        Ok(BoundaryPreparation::Ready(plan)) => *plan,
        Ok(
            BoundaryPreparation::Discard { .. }
            | BoundaryPreparation::DrawSelection { .. }
            | BoundaryPreparation::OutsideCard { .. }
            | BoundaryPreparation::DrawReplacement { .. },
        ) => return faulted(EngineFault::ProgramEvaluation),
        Err(error) => return faulted(error),
    };
    engine.commit_prepared_plan(
        meta,
        RulesSource::Object(ObjectReference::Live(spell_object)),
        plan,
        Some(engine.priority_starter()),
    )
}

fn spell_state(engine: &MagicEngine, spell_object: ObjectId) -> Option<SpellState> {
    match &engine.state.objects().get(spell_object)?.role {
        ObjectRole::Spell(spell) => Some(spell.as_ref().clone()),
        _ => None,
    }
}
