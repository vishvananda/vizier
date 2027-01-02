//! Read-only life-cost estimates for automatic mana payments.
//!
//! Reuse production trigger matching and verified effect evaluation. This is
//! deliberately a pre-prevention estimate: it does not assume future responses,
//! optional life gain, or that a finite prevention shield can protect every tap.

use vizier_core::PlayerId;
use vizier_rules::Capability;

use super::{ManaAbilityActivation, PaymentOption};
use crate::game::{MagicEngine, evaluator::ProgramEffect, triggers::ObservedTrigger};
use crate::state::{
    AbilityInstanceId, ObjectRole, PaymentRecord, StackAbilityKind, StackAbilityState,
    StackChoices, TargetRef, TriggerId, ZoneKind,
};

pub(super) struct Costs {
    observes_taps: bool,
    observes_activations: bool,
    sources: Vec<(ManaAbilityActivation, u64)>,
}

impl Costs {
    pub(super) fn new(engine: &MagicEngine) -> Self {
        let mut costs = Self {
            observes_taps: false,
            observes_activations: false,
            sources: Vec::new(),
        };
        for source in engine.objects_in(engine.location(ZoneKind::Battlefield, None)) {
            let Some(definition) = engine.card_definition(*source) else {
                continue;
            };
            costs.observes_taps |= engine
                .pack
                .permanent_tapped_trigger_definitions(definition)
                .next()
                .is_some();
            costs.observes_activations |= engine
                .pack
                .ability_activation_trigger_definitions(definition)
                .next()
                .is_some();
        }
        costs
    }

    pub(super) fn activation_loss(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        activation: ManaAbilityActivation,
    ) -> Option<u64> {
        if super::super::payment::convoke::is_tapping(activation)
            || super::super::payment::delve::is_delve(activation)
        {
            return Some(0);
        }
        let immediate = if crate::game::mana_damage::deals_damage(engine, activation)
            || changes_life(engine, activation)
        {
            effects_loss(
                player,
                &engine
                    .mana_effects_for(player, activation, None)
                    .ok()
                    .flatten()?,
            )?
        } else {
            0
        };
        if !self.observes_taps && !self.observes_activations {
            return Some(immediate);
        }
        let taps = engine
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)?
            .activation
            .as_ref()?
            .taps_source;
        if let Some((_, loss)) = self
            .sources
            .iter()
            .find(|(source, _)| *source == activation)
        {
            return Some(*loss);
        }
        let mut triggers = Vec::new();
        if taps && self.observes_taps {
            let ObjectRole::Permanent(before) =
                &engine.rules_query().object(activation.source)?.role
            else {
                return None;
            };
            let mut after = before.clone();
            after.set_tapped(true, engine.state.next_timestamp);
            crate::game::permanent_tap_triggers::collect_in_flow(
                engine.rules_query(),
                &crate::game::permanent_tap_triggers::TapObservation {
                    object: activation.source,
                    before,
                    after: &after,
                    caused_by: engine.state.next_event,
                    declaration: false,
                    pending: None,
                },
                &mut triggers,
            )
            .ok()?;
        }
        if self.observes_activations {
            crate::game::mana_activation_triggers::prospective_triggers(
                engine.rules_query(),
                player,
                activation,
                &mut triggers,
            )
            .ok()?;
        }
        let loss = triggers.iter().try_fold(immediate, |loss, trigger| {
            loss.checked_add(trigger_loss(engine, player, trigger)?)
        })?;
        self.sources.push((activation, loss));
        Some(loss)
    }
}

/// Whether the mana ability itself changes a life total, as in "add one mana.
/// Each player loses 1 life".
fn changes_life(engine: &MagicEngine, activation: ManaAbilityActivation) -> bool {
    engine
        .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
        .and_then(|ability| ability.programs.resolution)
        .and_then(|program| engine.pack.verified_program(program))
        .is_some_and(|(program, _)| {
            program
                .required_capabilities
                .contains(&Capability::LifeChangeProposal)
        })
}

fn trigger_loss(engine: &MagicEngine, player: PlayerId, trigger: &ObservedTrigger) -> Option<u64> {
    let Some(program) = trigger.ability.programs.resolution else {
        return Some(0);
    };
    let (definition, _) = engine.pack.verified_program(program)?;
    if !definition
        .required_capabilities
        .contains(&Capability::DamageProposal)
        && !definition
            .required_capabilities
            .contains(&Capability::LifeChangeProposal)
    {
        return Some(0);
    }
    // Only an evaluation input: no stack object, trigger ID, event, or choice is
    // allocated in the authoritative state by an affordability query.
    let ability = StackAbilityState {
        is_copy: false,
        instance: AbilityInstanceId(0),
        owner: trigger.controller,
        controller: trigger.controller,
        kind: StackAbilityKind::Triggered {
            trigger: TriggerId(0),
        },
        definition: trigger.ability.id,
        source: trigger.source.clone(),
        captured: trigger.captured.clone(),
        program,
        choices: StackChoices::default(),
        activation_cost: None,
        source_tap_epoch: None,
        source_control_epoch: None,
        payment: PaymentRecord {
            payments: Vec::new(),
        },
        created_by: trigger.caused_by,
    };
    let effects = crate::game::triggers::conditional_stack_effects(
        engine.rules_query(),
        &ability,
        &trigger.ability,
        true,
        None,
        &StackChoices::default(),
    )
    .ok()?;
    effects_loss(player, &effects)
}

fn effects_loss(player: PlayerId, effects: &[ProgramEffect]) -> Option<u64> {
    effects.iter().try_fold(0_u64, |loss, effect| {
        let amount = match effect {
            ProgramEffect::Damage {
                target: TargetRef::Player(recipient),
                amount,
            }
            | ProgramEffect::DamageWithResult {
                target: TargetRef::Player(recipient),
                amount,
                ..
            } if *recipient == player => u64::try_from(*amount).ok()?,
            ProgramEffect::LifeChange {
                player: recipient,
                amount,
            } if *recipient == player && *amount < 0 => amount.unsigned_abs(),
            _ => 0,
        };
        loss.checked_add(amount)
    })
}

type Candidate = (Vec<ManaAbilityActivation>, PaymentRecord);

/// Keep the least damaging candidates across source counts. Counts are visited
/// in ascending order, so equal-damage larger payments cannot replace a winner.
#[derive(Default)]
pub(super) struct BestPlans {
    loss: Option<u64>,
    candidates: Vec<Candidate>,
}

impl BestPlans {
    pub(super) fn consider(&mut self, available: &[PaymentOption], candidates: Vec<Candidate>) {
        if candidates.is_empty() {
            return;
        }
        if available.iter().all(|option| option.life_loss == 0) {
            self.loss = Some(0);
            self.candidates = candidates;
            return;
        }
        for candidate in candidates {
            let loss = candidate.0.iter().fold(0_u64, |sum, activation| {
                // Manually selected activations are binding and common to all
                // candidates; only newly selected sources affect the ranking.
                sum.checked_add(
                    available
                        .iter()
                        .find(|option| option.activation == *activation)
                        .map_or(0, |option| option.life_loss),
                )
                .expect("candidate loss was checked during search")
            });
            let key = (loss, candidate.0.len());
            let best = self.loss.map(|loss| (loss, self.candidates[0].0.len()));
            if best.is_none_or(|best| key < best) {
                self.loss = Some(loss);
                self.candidates.clear();
            }
            if self.loss == Some(loss)
                && self
                    .candidates
                    .first()
                    .is_none_or(|best| best.0.len() == key.1)
            {
                self.candidates.push(candidate);
            }
        }
    }

    pub(super) fn ceiling(&self) -> u64 {
        self.loss.map_or(u64::MAX, |loss| loss.saturating_sub(1))
    }

    pub(super) fn is_safe(&self) -> bool {
        self.loss == Some(0)
    }

    pub(super) fn finish(
        self,
        request: &super::PlanRequest<'_>,
    ) -> Option<Vec<ManaAbilityActivation>> {
        super::preferred_plan(request, self.candidates)
    }
}
