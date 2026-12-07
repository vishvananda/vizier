//! Complete the final payment before proposing one damage event.

use super::{
    BoundaryPlan, DamageEvent, DamageOrderChoice, DamageRecipient, DamageResolution, EngineFault,
    InFlightStage, InFlightSubject, MagicCommandMeta, MagicEngine, MagicEventKind, MagicOutcome,
    ObjectId, PlayerId, ResolutionDecision, RulesSource, ZoneChangeRequest, damage_payment,
    faulted, next_payer, receipts, recipients,
};

pub(super) enum FinalDamage {
    Complete,
    Choice(Box<DamageOrderChoice>),
}

pub(super) fn decision(
    object: ObjectId,
    player: PlayerId,
    stage: InFlightStage,
) -> ResolutionDecision {
    ResolutionDecision {
        subject: InFlightSubject::ResolutionAbility(object),
        player,
        stage,
        mana_abilities: Vec::new(),
        special_mana: Vec::new(),
        evaluation: None,
        answers: crate::game::command::ResolutionAnswers::default(),
    }
}

pub(super) fn pause(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    source: RulesSource,
    plan: BoundaryPlan,
    decision: ResolutionDecision,
) -> MagicOutcome {
    let payment = matches!(decision.stage, InFlightStage::Payment(_));
    let outcome = engine.commit_resolution_pause_initial(
        meta,
        source,
        crate::game::command::initial_mutations(plan),
        decision,
    );
    if !matches!(outcome, MagicOutcome::Committed(_)) {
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

pub(super) fn prepare_final_damage(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    source: &RulesSource,
    plan: BoundaryPlan,
) -> Result<(BoundaryPlan, FinalDamage), EngineFault> {
    let staged = engine.preview_boundary_prefix(meta, source.clone(), plan.clone())?;
    engine.query_staged_state(staged, |staged| final_damage(staged, object, plan))
}

fn final_damage(
    engine: &MagicEngine,
    object: ObjectId,
    plan: BoundaryPlan,
) -> Result<(BoundaryPlan, FinalDamage), EngineFault> {
    let proposal = damage_proposal(engine, object)?.ok_or(EngineFault::InvalidInFlightChoices)?;
    plan_damage(engine, object, plan, proposal)
}

fn resolve_proposal(
    engine: &MagicEngine,
    proposal: DamageEvent,
) -> Result<DamageResolution, EngineFault> {
    if damage_anchor(&proposal).is_none() {
        return Ok(DamageResolution::Complete {
            damage: None,
            mutations: Vec::new(),
        });
    }
    engine.damage_after_prevention(proposal)
}

fn plan_damage(
    engine: &MagicEngine,
    object: ObjectId,
    mut plan: BoundaryPlan,
    proposal: DamageEvent,
) -> Result<(BoundaryPlan, FinalDamage), EngineFault> {
    let resolution = resolve_proposal(engine, proposal)?;
    match resolution {
        DamageResolution::Complete { damage, mutations } => {
            plan.post_middle.extend(mutations);
            plan.post_middle
                .extend(damage.map(MagicEventKind::DamageDealt));
            plan.zone_change_batches
                .push(vec![ZoneChangeRequest::retire(object)]);
            plan.after
                .push(crate::game::resolve::stop_resolving(engine, object));
            Ok((plan, FinalDamage::Complete))
        }
        DamageResolution::Choice(choice) => Ok((plan, FinalDamage::Choice(Box::new(choice)))),
    }
}

fn damage_decision(object: ObjectId, choice: &DamageOrderChoice) -> ResolutionDecision {
    decision(
        object,
        choice.player,
        InFlightStage::DamageOrder {
            proposal: choice.proposal.clone(),
            choices: choice.choices.clone(),
            affected: choice.affected,
            options: choice.options.clone(),
        },
    )
}

pub(super) fn commit_final_damage(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    source: RulesSource,
    plan: BoundaryPlan,
    finish: FinalDamage,
) -> MagicOutcome {
    match finish {
        FinalDamage::Complete => {
            let plan = match engine.prepare_boundary_plan(plan) {
                Ok(crate::game::command::BoundaryPreparation::Ready(plan)) => *plan,
                Ok(
                    crate::game::command::BoundaryPreparation::Discard { .. }
                    | crate::game::command::BoundaryPreparation::DrawSelection { .. }
                    | crate::game::command::BoundaryPreparation::OutsideCard { .. }
                    | crate::game::command::BoundaryPreparation::DrawReplacement { .. },
                ) => return faulted(EngineFault::ProgramEvaluation),
                Err(error) => return faulted(error),
            };
            engine.in_flight = None;
            engine.commit_prepared_plan(meta, source, plan, Some(engine.priority_starter()))
        }
        FinalDamage::Choice(choice) => {
            pause(engine, meta, source, plan, damage_decision(object, &choice))
        }
    }
}

pub(in crate::game) fn damage_proposal(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<DamageEvent>, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Ok(None);
    }
    let Some(effect) = damage_payment(engine, object)? else {
        return Ok(None);
    };
    let ability = engine
        .rules_query()
        .resolution_ability(object)
        .ok_or(EngineFault::StackObject)?;
    let Some(receipts) = receipts(engine, &effect.players, &ability.choices) else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if next_payer(&effect.players, &receipts).is_some() {
        return Ok(None);
    }
    Ok(Some(crate::game::trigger_damage::proposal(
        &effect.source,
        recipients(engine, &effect, &receipts),
    )))
}

pub(in crate::game) fn damage_anchor(proposal: &DamageEvent) -> Option<PlayerId> {
    let [assignment] = proposal.assignments.as_slice() else {
        return None;
    };
    let DamageRecipient::Player { player, .. } = assignment.recipients.first()? else {
        return None;
    };
    Some(*player)
}

pub(in crate::game) fn resume_damage(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
) -> Option<MagicOutcome> {
    let cursor = engine.in_flight.as_ref()?;
    let InFlightStage::DamageOrder { proposal, .. } = &cursor.stage else {
        return None;
    };
    if cursor.subject != InFlightSubject::ResolutionAbility(object) {
        return None;
    }
    let expected = match damage_proposal(engine, object) {
        Ok(expected) => expected?,
        Err(error) => return Some(faulted(error)),
    };
    if expected != *proposal {
        return Some(faulted(EngineFault::InvalidInFlightChoices));
    }
    let source = RulesSource::Object(engine.rules_query().resolution_reference(object)?);
    Some(
        match final_damage(engine, object, BoundaryPlan::default()) {
            Ok((plan, FinalDamage::Complete)) => {
                commit_final_damage(engine, meta, object, source, plan, FinalDamage::Complete)
            }
            Ok((_, FinalDamage::Choice(choice))) => engine.suspend_damage_order(
                meta,
                InFlightSubject::ResolutionAbility(object),
                &choice,
            ),
            Err(error) => faulted(error),
        },
    )
}

pub(in crate::game) fn departure_damage(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<(BoundaryPlan, Option<ResolutionDecision>), EngineFault> {
    let (plan, finish) = final_damage(engine, object, BoundaryPlan::default())?;
    Ok((
        plan,
        match finish {
            FinalDamage::Complete => None,
            FinalDamage::Choice(choice) => Some(damage_decision(object, &choice)),
        },
    ))
}
