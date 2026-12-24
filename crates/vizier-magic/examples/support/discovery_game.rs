use serde_json::json;
use std::{collections::BTreeMap, error::Error, time::Instant};
use vizier_core::{ActorId, ClientCommandId, PlayerId};
use vizier_magic::{
    CardPack, HypotheticalPosition, MagicEngine, MagicOutcome, PlayerView, SimulationAction,
    SimulationActionKind, SimulationTransition, ViewerProjection,
};

use super::{
    audit,
    config::Config,
    report::{Failure, Report},
    setup::{Random, seed_bytes},
};

struct Trial<'a> {
    config: &'a Config,
    pack: &'a CardPack,
    engine: MagicEngine,
    projections: BTreeMap<PlayerId, ViewerProjection>,
    random: Random,
    seed: u64,
    step: u64,
    truncated: u64,
    families: BTreeMap<&'static str, u64>,
}

pub fn play(
    config: &Config,
    pack: &CardPack,
    engine: MagicEngine,
    seed: u64,
    report: &mut Report,
) -> Result<(), Box<dyn Error>> {
    let started = Instant::now();
    let mut trial = Trial {
        config,
        pack,
        engine,
        projections: BTreeMap::new(),
        random: Random(seed),
        seed,
        step: 0,
        truncated: 0,
        families: BTreeMap::new(),
    };
    let status = loop {
        let checked = match audit::audit(
            &trial.engine,
            pack,
            &mut trial.projections,
            seed_bytes(seed),
        ) {
            Ok(checked) => checked,
            Err(failure) => {
                report.failure(&trial.engine, &failure, seed, trial.step)?;
                break "failure";
            }
        };
        if checked
            .views
            .values()
            .any(|view| view.view().terminal.is_some())
        {
            break "terminal";
        }
        if started.elapsed().as_millis() >= u128::from(config.game_ms) {
            break "deadline";
        }
        if trial.step >= config.steps {
            break "step_limit";
        }
        let before = trial.engine.clone();
        let result = trial
            .select(&checked)
            .and_then(|(action, native)| trial.step(&action, native, checked));
        if let Err(error) = result {
            report.failure(&before, &error, seed, trial.step)?;
            break "failure";
        }
        trial.step += 1;
    };
    report.event(&json!({"kind": "game", "seed": seed, "status": status,
        "steps": trial.step, "elapsed_ms": started.elapsed().as_millis(),
        "truncated_enumerations": trial.truncated, "action_families": trial.families}))
}

impl Trial<'_> {
    fn select(&mut self, checked: &audit::Audit) -> Result<(SimulationAction, bool), Failure> {
        let reference = HypotheticalPosition::from_engine(self.engine.clone());
        let actor = reference.actor();
        let actions = reference
            .legal_actions(self.config.actions)
            .map_err(|error| Failure::new("enumeration", error))?;
        self.truncated += u64::from(!actions.complete || !actions.enumeration_complete);
        if actions.actions.is_empty() {
            return Err(Failure::new(
                "enumeration",
                "no actions in a nonterminal position",
            ));
        }
        let view = checked
            .views
            .get(&actor)
            .ok_or_else(|| Failure::new("payment", "missing actor view"))?;
        if view.view().payment.is_some() {
            // Elect optional costs before a whole payment. Never dispatch a
            // search-only PaySource/PayFloating fragment to the live host.
            let options = actions
                .actions
                .iter()
                .filter(|action| {
                    matches!(
                        action.kind,
                        SimulationActionKind::Bargain
                            | SimulationActionKind::Kick
                            | SimulationActionKind::KickSecond
                            | SimulationActionKind::Buyback
                    )
                })
                .collect::<Vec<_>>();
            if !options.is_empty() && self.random.index(3) == 0 {
                return Ok((options[self.random.index(options.len())].clone(), true));
            }
            let planned = plan_payment(self.pack, view, self.seed, self.config.work).map_err(
                |mut failure| {
                    // A payment failure keeps the actor's view so replay can rerun the same plan.
                    failure.player = Some(actor.0);
                    failure.view = Some(Box::new(view.clone()));
                    failure
                },
            )?;
            self.truncated += u64::from(planned.truncated);
            if let Some(action) = planned.action {
                return Ok((action, false));
            }
            let cancel = actions
                .actions
                .iter()
                .find(|action| action.kind == SimulationActionKind::CancelPayment)
                .ok_or_else(|| {
                    let mut failure = Failure::new("payment", "unpayable payment has no decline");
                    failure.player = Some(actor.0);
                    failure.view = Some(Box::new(view.clone()));
                    failure
                })?;
            return Ok((cancel.clone(), true));
        }
        Ok((
            actions.actions[choose(&actions.actions, &mut self.random)].clone(),
            true,
        ))
    }

    fn step(
        &mut self,
        action: &SimulationAction,
        native: bool,
        checked: audit::Audit,
    ) -> Result<(), Failure> {
        let projection = self
            .projections
            .get_mut(&action.player)
            .ok_or_else(|| Failure::new("dispatch", "missing actor projection"))?;
        let actor = ActorId(u64::from(action.player.0));
        let id = ClientCommandId(1_000_000 + self.step);
        let (meta, command) = if native {
            self.engine.semantic_dispatch(action, actor, id)
        } else {
            self.engine
                .player_view_dispatch(projection, action, actor, id)
        }
        .map_err(|error| Failure::new("native_binding", error))?;
        let decorate = |mut failure: Failure| {
            failure.player = Some(action.player.0);
            failure.view = checked.views.get(&action.player).cloned().map(Box::new);
            failure.command = Some(Box::new((meta, command.clone())));
            failure.source_card = failure
                .view
                .as_ref()
                .and_then(|view| view.view().decision_source.as_ref())
                .and_then(|source| self.pack.name_for_definition(source.definition))
                .map(str::to_owned);
            failure
        };
        // Native enumeration is the coverage oracle. Every selected command
        // must also bind to a currently issued recipient action; no fallback.
        let issued = self
            .engine
            .player_view_action_for_command(projection, action.player, &command)
            .map_err(|error| decorate(Failure::new("action_binding", error)))?;
        let bytes = vizier_magic_wire::encode_recipient_action(&issued);
        let decoded = vizier_magic_wire::decode_recipient_action(&bytes)
            .map_err(|error| decorate(Failure::new("action_decode", error)))?;
        let (meta, bound) = self
            .engine
            .player_view_dispatch(projection, &decoded, actor, id)
            .map_err(|error| decorate(Failure::new("dispatch", error)))?;
        if bound != command {
            return Err(decorate(Failure::new(
                "dispatch",
                "recipient intent changed",
            )));
        }
        let with_action = |failure| {
            let mut failure = decorate(failure);
            failure.action = Some(Box::new(decoded.clone()));
            failure
        };
        let outcome = super::command::submit(&mut self.engine, meta, bound, self.config.work);
        match outcome {
            MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_) => {
                return Err(with_action(Failure::new("engine", outcome)));
            }
            MagicOutcome::WorkYield(_) => {
                return Err(with_action(Failure::new("work_limit", outcome)));
            }
            MagicOutcome::Committed(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::SuspendedVariables(_)
            | MagicOutcome::SuspendedModes(_)
            | MagicOutcome::Suspended(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::SuspendedPayment(_) => {}
        }
        let root = checked
            .actor_root
            .ok_or_else(|| with_action(Failure::new("root", "no actor root")))?;
        match root.fork_after(&decoded, self.config.work) {
            Ok(SimulationTransition::Complete { .. }) => {}
            Ok(SimulationTransition::WorkLimit { work_used }) => {
                return Err(with_action(Failure::new("root_work_limit", work_used)));
            }
            Ok(SimulationTransition::Illegal { .. }) => {
                return Err(with_action(Failure::new(
                    "root_transition",
                    "recipient refused a native legal command",
                )));
            }
            Err(error) => return Err(with_action(Failure::new("root_transition", error))),
        }
        *self.families.entry(family(&action.kind)).or_default() += 1;
        Ok(())
    }
}

fn choose(actions: &[SimulationAction], random: &mut Random) -> usize {
    let weights = actions
        .iter()
        .map(|action| match action.kind {
            SimulationActionKind::Cast(_) | SimulationActionKind::PlayBackFace(_) => 12,
            SimulationActionKind::PlayLand(_) => 10,
            SimulationActionKind::ActivateAbility { .. } => 5,
            SimulationActionKind::Pass => 2,
            _ => 4,
        })
        .collect::<Vec<_>>();
    let mut draw = random.index(weights.iter().sum());
    for (index, weight) in weights.into_iter().enumerate() {
        if draw < weight {
            return index;
        }
        draw -= weight;
    }
    unreachable!("positive weighted domain")
}

fn family(kind: &SimulationActionKind) -> &'static str {
    match kind {
        SimulationActionKind::Cast(_) | SimulationActionKind::PlayBackFace(_) => "cast",
        SimulationActionKind::PlayLand(_) => "land",
        SimulationActionKind::ActivateAbility { .. } => "ability",
        SimulationActionKind::ActivateMana { .. } => "mana",
        SimulationActionKind::Pass => "pass",
        SimulationActionKind::Attack { .. } => "attack",
        SimulationActionKind::Block(_) => "block",
        _ => "choice",
    }
}

/// Plan with the same recipient-only owner in live discovery and frozen replay.
pub fn plan_payment(
    pack: &CardPack,
    view: &PlayerView,
    seed: u64,
    work: u32,
) -> Result<super::payment::PlannedPayment, Failure> {
    super::payment::plan_payment(pack, view, seed_bytes(seed), work).map_err(|error| {
        let stage = if error == vizier_magic::SimulationError::WorkBudget {
            "payment_work_limit"
        } else {
            "payment"
        };
        Failure::new(stage, error)
    })
}
