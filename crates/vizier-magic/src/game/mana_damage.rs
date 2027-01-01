//! Resolve mana-ability damage through the shared prevention planner.
use super::command::{BoundaryPlan, InitialMutation, faulted};
use super::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use super::prevention::{DamageOrderChoice, DamageResolution};
use super::{
    DamageInterception, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    CauseRef, DamageEvent, DamageSourceAssignment, MagicEventKind, ObjectReference, RulesSource,
    StackChoices,
};
use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundaryDamageResume {
    Command,
    Payment(Box<StackChoices>),
    ForcedMana(Vec<ObjectId>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDamageSelection {
    pub proposal: DamageEvent,
    pub choices: Vec<DamageInterception>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryDamageProgress {
    pub resume: BoundaryDamageResume,
    pub player: PlayerId,
    pub activations: Vec<ManaAbilityActivation>,
    pub selections: Vec<BoundaryDamageSelection>,
    pub prefix: Vec<MagicEventKind>,
}

pub(super) enum Plan {
    Complete(Box<BoundaryPlan>),
    Choice(Box<DamageOrderChoice>, Box<BoundaryDamageProgress>),
}

pub(super) fn deals_damage(engine: &MagicEngine, activation: ManaAbilityActivation) -> bool {
    engine
        .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| engine.pack.verified_program(program))
        .is_some_and(|(program, _)| {
            program
                .required_capabilities
                .contains(&vizier_rules::Capability::DamageProposal)
        })
}

pub(super) fn has_damage(engine: &MagicEngine, plan: &BoundaryPlan) -> bool {
    plan.mana_activations
        .iter()
        .any(|observation| deals_damage(engine, observation.activation))
}

pub(super) fn retain_cursor(
    engine: &mut MagicEngine,
    activations: &[super::command::ManaActivationObservation],
    cursor: Option<&InFlightAction>,
) {
    if !activations
        .iter()
        .any(|value| deals_damage(engine, value.activation))
    {
        return;
    }
    if engine.in_flight.is_none() {
        engine.in_flight = cursor.cloned();
    }
    if let Some(cursor) = engine.in_flight.as_ref()
        && cursor.boundary_damage.is_none()
        && let Ok(progress) = progress(engine, cursor.decision_player)
    {
        let cursor = engine.in_flight.as_mut().expect("retained payment cursor");
        cursor.boundary_damage = Some(Box::new(progress));
        cursor.refresh_hash();
    }
}

fn progress(engine: &MagicEngine, player: PlayerId) -> Result<BoundaryDamageProgress, EngineFault> {
    if let Some(progress) = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.boundary_damage.as_deref())
    {
        return Ok(progress.clone());
    }
    let resume = match engine.in_flight.as_ref().map(|cursor| &cursor.stage) {
        Some(InFlightStage::Payment(choices)) => {
            BoundaryDamageResume::Payment(Box::new(choices.clone()))
        }
        Some(InFlightStage::ManaAbilityChoice { lands }) => {
            BoundaryDamageResume::ForcedMana(lands.clone())
        }
        None => BoundaryDamageResume::Command,
        _ => return Err(EngineFault::InvalidInFlightCursor),
    };
    Ok(BoundaryDamageProgress {
        resume,
        player,
        activations: Vec::new(),
        selections: Vec::new(),
        prefix: Vec::new(),
    })
}

pub(super) fn prepare(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    source: &RulesSource,
    plan: BoundaryPlan,
) -> Result<Plan, EngineFault> {
    prepare_with_history(engine, meta, source, plan, |_, _| Ok(()))
}

pub(super) fn prepare_with_history(
    engine: &MagicEngine,
    meta: MagicCommandMeta,
    source: &RulesSource,
    mut plan: BoundaryPlan,
    mut visit: impl FnMut(
        &super::query::RulesQuery<'_>,
        &BoundaryDamageSelection,
    ) -> Result<(), EngineFault>,
) -> Result<Plan, EngineFault> {
    if !has_damage(engine, &plan) {
        return Ok(Plan::Complete(Box::new(plan)));
    }
    let mut progress = progress(engine, meta.player)?;
    progress.activations = plan
        .mana_activations
        .iter()
        .map(|value| value.activation)
        .collect();
    let (mut state, _) = engine.preview_initial_mutations(
        &engine.state,
        source.clone(),
        CauseRef::Command(meta.command_id),
        vec![InitialMutation::Events(plan.before.clone())],
    )?;
    let mut ordinal = 0;
    for observation in &plan.mana_activations {
        if observation.address != engine.state.active_flow_address() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if !deals_damage(engine, observation.activation) {
            continue;
        }
        let effects = engine
            .mana_effects_for(observation.player, observation.activation, None)?
            .ok_or(EngineFault::ManaAbilityEffect)?;
        for effect in effects {
            let super::evaluator::ProgramEffect::Damage { target, amount } = effect else {
                continue;
            };
            let Some(recipient) = engine.damage_recipient(&target, amount)? else {
                continue;
            };
            let proposal = DamageEvent {
                results: Vec::new(),
                assignments: vec![DamageSourceAssignment {
                    source: ObjectReference::Live(observation.activation.source),
                    combat: false,
                    deathtouch: false,
                    infect: None,
                    recipients: vec![recipient],
                    exceptions: crate::state::DamageExceptions::default(),
                }],
                prevention: Vec::new(),
            };
            if progress.selections.len() == ordinal {
                progress.selections.push(BoundaryDamageSelection {
                    proposal: proposal.clone(),
                    choices: Vec::new(),
                });
            }
            let selection = progress
                .selections
                .get(ordinal)
                .ok_or(EngineFault::InvalidInFlightChoices)?;
            if selection.proposal != proposal {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            let query = engine.query_environment().query(&state);
            visit(&query, selection)?;
            match query.damage_after_prevention(proposal, &selection.choices)? {
                DamageResolution::Choice(choice) => {
                    progress.prefix = plan.before;
                    return Ok(Plan::Choice(Box::new(choice), Box::new(progress)));
                }
                DamageResolution::Complete {
                    damage,
                    mut mutations,
                } => {
                    if let Some(damage) = damage {
                        mutations.push(MagicEventKind::DamageDealt(damage));
                    }
                    if mutations.is_empty() {
                        ordinal += 1;
                        continue;
                    }
                    let (next, _) = engine.preview_initial_mutations(
                        &state,
                        source.clone(),
                        CauseRef::Command(meta.command_id),
                        vec![InitialMutation::Events(mutations.clone())],
                    )?;
                    state = next;
                    plan.before.extend(mutations);
                }
            }
            ordinal += 1;
        }
    }
    if ordinal != progress.selections.len() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Plan::Complete(Box::new(plan)))
}

pub(super) fn suspend(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    choice: &DamageOrderChoice,
    progress: Box<BoundaryDamageProgress>,
) -> MagicOutcome {
    let subject = engine
        .in_flight
        .as_ref()
        .map_or(InFlightSubject::TurnBoundary, |cursor| cursor.subject);
    // The original payment or forced-mana stage is retained separately from the
    // ordinary damage-order decision, which keeps its normal wire protocol.
    if let Some(cursor) = engine.in_flight.as_mut() {
        cursor.stage = InFlightStage::DamageOrder {
            proposal: choice.proposal.clone(),
            choices: choice.choices.clone(),
            affected: choice.affected,
            options: choice.options.clone(),
        };
        cursor.refresh_hash();
    }
    let outcome = engine.suspend_damage_order(meta, subject, choice);
    if matches!(outcome, MagicOutcome::SuspendedDamageOrder(_)) {
        let cursor = engine.in_flight.as_mut().expect("damage cursor");
        cursor.boundary_damage = Some(progress);
        cursor.refresh_hash();
    }
    outcome
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<DamageOrderChoice, EngineFault> {
    let progress = cursor
        .boundary_damage
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let InFlightStage::DamageOrder {
        proposal, choices, ..
    } = &cursor.stage
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if progress
        .selections
        .last()
        .is_none_or(|selection| selection.proposal != *proposal || selection.choices != *choices)
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Rule(crate::state::RuleTag(605)),
        CauseRef::Command(cursor.meta.command_id),
        vec![InitialMutation::Events(progress.prefix.clone())],
    )?;
    let query = engine.query_environment().query(&state);
    let DamageResolution::Choice(choice) =
        query.damage_after_prevention(proposal.clone(), choices)?
    else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    Ok(choice)
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: &MagicCommand,
) -> MagicOutcome {
    let Some(mut cursor) = engine.in_flight.take() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::DamageOrder {
        ref proposal,
        ref choices,
        ..
    } = cursor.stage
    else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(progress) = cursor.boundary_damage.as_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let Some(selection) = progress.selections.last_mut() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if selection.proposal != *proposal {
        return faulted(EngineFault::InvalidInFlightChoices);
    }
    selection.choices.clone_from(choices);
    let resume = progress.resume.clone();
    let player = progress.player;
    let mut activations = progress.activations.clone();
    let subject = cursor.subject;
    cursor.decision_player = player;
    match &resume {
        BoundaryDamageResume::Payment(choices) => {
            cursor.stage = InFlightStage::Payment((**choices).clone());
            if let InFlightSubject::ActivatedAbility(own) = subject {
                activations.retain(|source| {
                    source.source != own.source || source.ability_ordinal != own.ability_ordinal
                });
            }
        }
        BoundaryDamageResume::ForcedMana(lands) => {
            cursor.stage = InFlightStage::ManaAbilityChoice {
                lands: lands.clone(),
            }
        }
        BoundaryDamageResume::Command => {}
    }
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    match resume {
        BoundaryDamageResume::Command => engine.execute(meta, command),
        BoundaryDamageResume::Payment(choices) => {
            engine.finish_paid_subject(meta, player, subject, &choices, &activations)
        }
        BoundaryDamageResume::ForcedMana(_) => super::forced_mana_transfer::finish(
            engine,
            meta,
            subject.object(),
            player,
            &activations,
        ),
    }
}

pub(super) fn clear_completed_cursor(engine: &mut MagicEngine) -> Option<InFlightAction> {
    if engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.boundary_damage.is_some())
    {
        engine.in_flight.take()
    } else {
        None
    }
}

impl CanonicalEncode for BoundaryDamageProgress {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        match &self.resume {
            BoundaryDamageResume::Command => hash.tag(0),
            BoundaryDamageResume::Payment(choices) => {
                hash.tag(1);
                hash.value(choices.as_ref());
            }
            BoundaryDamageResume::ForcedMana(lands) => {
                hash.tag(2);
                hash.u64(lands.len().try_into().expect("land count"));
                for land in lands {
                    hash.value(land);
                }
            }
        }
        hash.u32(self.player.0);
        hash.u64(self.activations.len().try_into().expect("activation count"));
        for activation in &self.activations {
            hash.value(&activation.source);
            hash.u32(activation.ability_ordinal);
            super::in_flight::hash_optional_mana_pick(hash, activation.mana_kind);
            activation.hash_cost_choices(hash);
        }
        hash.u64(self.selections.len().try_into().expect("damage count"));
        for selection in &self.selections {
            hash.value(&MagicEventKind::DamageDealt(selection.proposal.clone()));
            hash.u64(
                selection
                    .choices
                    .len()
                    .try_into()
                    .expect("interception count"),
            );
            for choice in &selection.choices {
                hash.value(choice);
            }
        }
        hash.u64(self.prefix.len().try_into().expect("prefix count"));
        for mutation in &self.prefix {
            hash.value(mutation);
        }
    }
}
