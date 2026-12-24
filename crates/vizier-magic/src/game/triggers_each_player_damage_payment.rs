use std::borrow::Cow;
use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};

use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, ProgramEffect, StackEffectCommit,
    conditional_stack_effects, faulted, stack_effect_boundary_plan,
};
use crate::game::command::{BoundaryPlan, ResolutionDecision};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use crate::game::prevention::{DamageOrderChoice, DamageResolution};
use crate::state::{
    Color, DamageEvent, DamageRecipient, GameInt, MagicEventKind, ManaKind, ManaRequirement,
    ObjectReference, RulesSource, StackChoices, VariableId, ZoneChangeRequest,
};

struct Step {
    effect: DamagePayment,
    receipts: Vec<Receipt>,
    player: PlayerId,
}

struct DamagePayment {
    source: ObjectReference,
    players: Vec<PlayerId>,
    amount: i64,
    colored_kind: ManaKind,
    generic_amount: i64,
}

#[derive(Debug, Clone, Copy)]
struct Receipt {
    player: PlayerId,
    paid: bool,
}

pub(super) fn begin(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    players: &[PlayerId],
) -> MagicOutcome {
    let Some(&player) = players.first() else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    engine.suspend_post_boundary_resolution_for_payment(
        meta,
        object,
        player,
        StackChoices::default(),
    )
}

pub(in crate::game) fn is_active(engine: &MagicEngine, object: ObjectId) -> bool {
    let choices = engine
        .in_flight
        .as_ref()
        .and_then(|in_flight| match &in_flight.stage {
            super::super::in_flight::InFlightStage::Payment(choices) => Some(choices.clone()),
            _ => None,
        });
    choices
        .and_then(|choices| current_step(engine, object, &choices).ok().flatten())
        .is_some()
}

/// The exact current payer comes from the same native sequence as payment.
pub(in crate::game) fn current_payer(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<PlayerId> {
    current_step(engine, object, choices)
        .ok()
        .flatten()
        .map(|step| step.player)
}

/// The trigger offers each payer two fixed costs, so it publishes both. The
/// generic payment paths try them in printed order.
pub(in crate::game) fn requirement_alternatives(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<Vec<ManaRequirement>>> {
    let step = current_step(engine, object, choices).ok().flatten()?;
    let color = match step.effect.colored_kind {
        ManaKind::White => Color::White,
        ManaKind::Blue => Color::Blue,
        ManaKind::Black => Color::Black,
        ManaKind::Red => Color::Red,
        ManaKind::Green => Color::Green,
        ManaKind::Colorless => return None,
    };
    Some(vec![
        vec![ManaRequirement::Colored(color, GameInt::new(1))],
        vec![ManaRequirement::Generic(GameInt::new(
            step.effect.generic_amount,
        ))],
    ])
}

pub(in crate::game) fn requirements(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Option<Vec<ManaRequirement>> {
    requirement_alternatives(engine, object, choices)?
        .into_iter()
        .next()
}

pub(in crate::game) fn finish_step(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    choices: StackChoices,
    source_plan: super::super::payment::ManaSourcePaymentPlan,
    payment_change: Option<MagicEventKind>,
    paid: bool,
) -> MagicOutcome {
    let Some(mut step) = current_step(engine, object, &choices).ok().flatten() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    let mut next_choices = choices;
    next_choices.variables.insert(
        VariableId(u32::try_from(step.receipts.len()).expect("bounded payment receipt count")),
        encode_receipt(step.player, paid),
    );
    step.receipts.push(Receipt {
        player: step.player,
        paid,
    });
    let Some(reference) = engine.rules_query().resolution_reference(object) else {
        return faulted(EngineFault::StackObject);
    };
    let Ok(mut plan) = stack_effect_boundary_plan(
        engine,
        &reference,
        StackEffectCommit {
            reveal_grants: Vec::new(),
            finalize: false,
            source_plan,
            payment_change: payment_change.into_iter().collect(),
            mutations: Vec::new(),
            after: Vec::new(),
            damage: DamageResolution::Complete {
                damage: None,
                mutations: Vec::new(),
            },
            draws: Vec::new(),
            random_discards: Vec::new(),
            requests: Vec::new(),
            payment_zone_changes: Vec::new(),
            conditional_zone_moves: Vec::new(),
            library_edits: Vec::new(),
        },
    ) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    let Some(ability) = engine.rules_query().resolution_ability(object) else {
        return faulted(EngineFault::StackObject);
    };
    plan.post_middle.push(MagicEventKind::StackChoicesChanged {
        object,
        before: Box::new(ability.choices.clone()),
        after: Box::new(next_choices.clone()),
    });
    let source = RulesSource::Object(reference);
    // Damage dealt by mana abilities is part of the payment. Prepare it
    // before determining the Hex damage from the post-payment position.
    let plan = match crate::game::mana_damage::prepare(engine, meta, &source, plan) {
        Ok(crate::game::mana_damage::Plan::Complete(plan)) => *plan,
        Ok(crate::game::mana_damage::Plan::Choice(choice, progress)) => {
            return crate::game::mana_damage::suspend(engine, meta, &choice, progress);
        }
        Err(error) => return faulted(error),
    };
    if let Some(next) = next_payer(&step.effect.players, &step.receipts) {
        return pause(
            engine,
            meta,
            source,
            plan,
            decision(object, next, InFlightStage::Payment(next_choices)),
        );
    }
    let prepared = prepare_final_damage(engine, meta, object, &source, plan);
    match prepared {
        Ok((plan, final_damage)) => {
            commit_final_damage(engine, meta, object, source, plan, final_damage)
        }
        Err(error) => faulted(error),
    }
}

#[path = "triggers_each_player_damage_completion.rs"]
mod completion;
use completion::{commit_final_damage, decision, pause, prepare_final_damage};
pub(in crate::game) use completion::{damage_anchor, damage_proposal, resume_damage};

fn current_step(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Result<Option<Step>, EngineFault> {
    let Some(effect) = damage_payment(engine, object)? else {
        return Ok(None);
    };
    if engine
        .rules_query()
        .resolution_ability(object)
        .is_none_or(|ability| ability.choices != *choices)
    {
        return Ok(None);
    }
    let Some(receipts) = receipts(engine, &effect.players, choices) else {
        return Ok(None);
    };
    Ok(next_payer(&effect.players, &receipts).map(|player| Step {
        effect,
        receipts,
        player,
    }))
}

fn damage_payment(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<Option<DamagePayment>, EngineFault> {
    let Some(ability) = engine
        .rules_query()
        .resolution_ability(object)
        .map(Cow::into_owned)
    else {
        return Ok(None);
    };
    let Some(definition) = engine.pack.catalog().ability(ability.definition) else {
        return Err(EngineFault::AbilityDefinition);
    };
    let effects = conditional_stack_effects(
        engine.rules_query(),
        &ability,
        definition,
        true,
        None,
        &StackChoices::default(),
    )?;
    let [
        ProgramEffect::DamageEachPlayerUnlessPays {
            players,
            amount,
            colored_kind,
            generic_amount,
        },
    ] = effects.as_slice()
    else {
        return Ok(None);
    };
    Ok(Some(DamagePayment {
        source: ability.source,
        players: players.clone(),
        amount: *amount,
        colored_kind: *colored_kind,
        generic_amount: *generic_amount,
    }))
}

fn encode_receipt(player: PlayerId, paid: bool) -> GameInt {
    let id = i64::from(player.0) + 1;
    GameInt::new(if paid { id } else { -id })
}

fn receipts(
    engine: &MagicEngine,
    players: &[PlayerId],
    choices: &StackChoices,
) -> Option<Vec<Receipt>> {
    if choices.variables.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        || *choices
            != (StackChoices {
                variables: choices.variables.clone(),
                ..StackChoices::default()
            })
    {
        return None;
    }
    let mut seen = BTreeSet::new();
    let receipts = choices
        .variables
        .iter()
        .enumerate()
        .map(|(index, (key, value))| {
            let value = value.get();
            let player = PlayerId(u32::try_from(value.unsigned_abs().checked_sub(1)?).ok()?);
            (usize::try_from(key.0).ok()? == index
                && engine.player(player).is_some()
                && seen.insert(player))
            .then_some(Receipt {
                player,
                paid: value > 0,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let past = receipts
        .iter()
        .map(|receipt| receipt.player)
        .filter(|player| players.contains(player));
    players
        .starts_with(&past.collect::<Vec<_>>())
        .then_some(receipts)
}

fn next_payer(players: &[PlayerId], receipts: &[Receipt]) -> Option<PlayerId> {
    players
        .iter()
        .copied()
        .find(|player| !receipts.iter().any(|receipt| receipt.player == *player))
}

fn recipients(
    engine: &MagicEngine,
    payment: &DamagePayment,
    receipts: &[Receipt],
) -> Vec<DamageRecipient> {
    receipts
        .iter()
        .filter_map(|receipt| {
            (!receipt.paid && payment.players.contains(&receipt.player)).then_some(
                DamageRecipient::Player {
                    game: engine.state.active_game_id(),
                    player: receipt.player,
                    amount: GameInt::new(payment.amount),
                },
            )
        })
        .collect()
}

/// The next living payer is rederived from the receipts, never a shifted seat index.
pub(in crate::game) fn departure_decision(
    engine: &MagicEngine,
    object: ObjectId,
    choices: &StackChoices,
) -> Result<Option<ResolutionDecision>, EngineFault> {
    Ok(current_step(engine, object, choices)?
        .map(|step| decision(object, step.player, InFlightStage::Payment(choices.clone()))))
}

pub(in crate::game) use completion::departure_damage;

#[cfg(test)]
#[path = "triggers_each_player_damage_payment_tests.rs"]
mod tests;
