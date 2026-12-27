//! One shared amount over several parts of a damage event (rule 615.7). A
//! part is one source and one recipient. The player whose damage it is gives
//! each part its share, one part after the other, and the effect applies once
//! each part has its share. The parts are asked in the order of their source
//! and then of their recipient: players before objects, each by identity.

use std::collections::{BTreeMap, BTreeSet};

use vizier_core::CheckedI64;
use vizier_rules::DamageAmountChange;

use super::super::matching::recipient_amount;
use super::super::{DamageInterception, EngineFault, PreventionCandidate, live_rules_source};
use super::{DamageAffected, Outcome, affected_by, decode, kind};
use crate::game::query::RulesQuery;
use crate::state::{
    DamageDealer, DamageEvent, DamageRecipient, EffectId, EffectKind, EffectState, ObjectReference,
};

/// The share of each part, by its source and its recipient.
pub(in crate::game::prevention) type Shares = BTreeMap<(DamageDealer, DamageAffected), CheckedI64>;

/// The most shares that one question offers. A wider range is refused, as
/// other choices with too many rows are.
const OFFERED_SHARES: i64 = 64;

struct Part {
    dealer: DamageDealer,
    affected: DamageAffected,
    /// The most that the effect can take from this part.
    cap: CheckedI64,
}

/// The parts of the damage that the effect covers, in a fixed order. Linear in
/// the recipients of the event, with one ordered lookup for each.
fn parts(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
) -> Result<Vec<Part>, EngineFault> {
    let coverage = decode(query, effect)?;
    let mut caps = Shares::new();
    for assignment in &damage.assignments {
        if !coverage.damage.covers(assignment.combat)
            || !coverage.covers_source(query, &assignment.source)?
            || coverage.stopped(query, assignment)
        {
            continue;
        }
        for recipient in &assignment.recipients {
            if !coverage.changes(query, &assignment.source, recipient)? {
                continue;
            }
            let amount = recipient_amount(recipient);
            let cap = match &coverage.outcome {
                // A change of the amount that prevents nothing takes nothing
                // from a shared amount.
                Outcome::Change(change) => match change.of(amount.get()) {
                    Some(DamageAmountChange::Prevent(count)) => CheckedI64::new(count),
                    Some(DamageAmountChange::Replace(_)) | None => continue,
                },
                Outcome::Redirect(_) | Outcome::RedirectToSourceController => amount,
            };
            let key = (
                DamageDealer::from(&assignment.source),
                affected_by(recipient),
            );
            let total = caps.entry(key).or_insert(CheckedI64::ZERO);
            *total = total
                .checked_add(cap)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(caps
        .into_iter()
        .map(|((dealer, affected), cap)| Part {
            dealer,
            affected,
            cap,
        })
        .collect())
}

/// The shares that the player gave this effect so far.
fn given(consumed: &BTreeSet<DamageInterception>, wanted: EffectId) -> Shares {
    consumed
        .iter()
        .filter_map(|interception| match *interception {
            DamageInterception::EffectPart {
                effect,
                dealer,
                affected,
                amount,
            } if effect == wanted => Some(((dealer, affected), amount)),
            DamageInterception::EffectPart { .. }
            | DamageInterception::Effect(_)
            | DamageInterception::EffectForObject { .. }
            | DamageInterception::DeclineForObject { .. }
            | DamageInterception::StaticAbility { .. }
            | DamageInterception::StaticAbilityForOccurrence { .. }
            | DamageInterception::StaticAbilityForAffected { .. }
            | DamageInterception::CounterBacked { .. }
            | DamageInterception::ShieldCounter { .. } => None,
        })
        .collect()
}

/// The effect whose parts have some shares but not yet all of them.
pub(in crate::game::prevention) fn unfinished(
    consumed: &BTreeSet<DamageInterception>,
) -> Option<EffectId> {
    consumed
        .iter()
        .find_map(|interception| match *interception {
            DamageInterception::EffectPart { effect, .. }
                if !consumed.contains(&DamageInterception::Effect(effect)) =>
            {
                Some(effect)
            }
            DamageInterception::EffectPart { .. }
            | DamageInterception::Effect(_)
            | DamageInterception::EffectForObject { .. }
            | DamageInterception::DeclineForObject { .. }
            | DamageInterception::StaticAbility { .. }
            | DamageInterception::StaticAbilityForOccurrence { .. }
            | DamageInterception::StaticAbilityForAffected { .. }
            | DamageInterception::CounterBacked { .. }
            | DamageInterception::ShieldCounter { .. } => None,
        })
}

/// The offers for the next part of a shared amount. `None` means that the
/// effect asks nothing: all that it covers fits into the amount, or there is
/// one part, or the parts are not the damage of one player.
pub(in crate::game::prevention) fn offers(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    (id, effect): (EffectId, &EffectState),
    consumed: &BTreeSet<DamageInterception>,
) -> Result<Option<Vec<PreventionCandidate>>, EngineFault> {
    let EffectKind::Prevention(prevention) = &effect.kind else {
        return Ok(None);
    };
    let shield = prevention.shield;
    if shield <= CheckedI64::ZERO || shield == CheckedI64::new(i64::MAX) {
        return Ok(None);
    }
    let parts = parts(query, damage, effect)?;
    let shares = given(consumed, id);
    let started = !shares.is_empty();
    if !started {
        let total = parts
            .iter()
            .try_fold(CheckedI64::ZERO, |total, part| total.checked_add(part.cap))
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if parts.len() < 2 || total <= shield {
            return Ok(None);
        }
    }
    let mut choosers = BTreeSet::new();
    for part in &parts {
        choosers.insert(query.damage_choice_player(part.affected)?);
    }
    let (Some(&chooser), 1) = (choosers.first(), choosers.len()) else {
        return Ok(None);
    };
    let candidate = |interception, kind| PreventionCandidate {
        interception,
        affected: DamageAffected::Player(chooser),
        priority: prevention.priority,
        kind,
        source: live_rules_source(&effect.source),
    };
    let kind = kind(query, effect)?;
    let mut open = parts
        .iter()
        .filter(|part| !shares.contains_key(&(part.dealer, part.affected)));
    let Some(part) = open.next() else {
        // A recipient left after its share was given: the others apply.
        return Ok(Some(vec![candidate(DamageInterception::Effect(id), kind)]));
    };
    let later = open
        .try_fold(CheckedI64::ZERO, |total, part| total.checked_add(part.cap))
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let used = parts
        .iter()
        .filter_map(|part| shares.get(&(part.dealer, part.affected)))
        .try_fold(CheckedI64::ZERO, |total, share| total.checked_add(*share))
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let left = shield.get().saturating_sub(used.get()).max(0);
    // What the later parts can't take must be taken here: the amount is used
    // as far as the damage allows.
    let most = part.cap.get().min(left);
    let least = left.saturating_sub(later.get()).clamp(0, most);
    if most.saturating_sub(least) >= OFFERED_SHARES {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(Some(
        (least..=most)
            .map(|amount| {
                candidate(
                    DamageInterception::EffectPart {
                        effect: id,
                        dealer: part.dealer,
                        affected: part.affected,
                        amount: CheckedI64::new(amount),
                    },
                    kind,
                )
            })
            .collect(),
    ))
}

/// The shares to apply now that `selected` is chosen, or `None` while a part
/// has no share yet.
pub(in crate::game::prevention) fn complete(
    query: &RulesQuery<'_>,
    damage: &DamageEvent,
    effect: &EffectState,
    consumed: &BTreeSet<DamageInterception>,
    selected: DamageInterception,
) -> Result<Option<Shares>, EngineFault> {
    let mut chosen = consumed.clone();
    chosen.insert(selected);
    let shares = given(&chosen, effect.id);
    Ok(parts(query, damage, effect)?
        .iter()
        .all(|part| shares.contains_key(&(part.dealer, part.affected)))
        .then_some(shares))
}

/// The amount that the effect takes from this recipient's damage: its share
/// of what is still owed, or without shares what is left of the whole amount.
pub(in crate::game::prevention) fn take(
    owed: Option<&mut Shares>,
    remaining: CheckedI64,
    source: &ObjectReference,
    recipient: &DamageRecipient,
    most: CheckedI64,
) -> Result<CheckedI64, EngineFault> {
    let Some(owed) = owed else {
        return Ok(remaining.min(most));
    };
    let Some(share) = owed.get_mut(&(DamageDealer::from(source), affected_by(recipient))) else {
        return Ok(CheckedI64::ZERO);
    };
    let taken = (*share).min(most);
    *share = share
        .checked_sub(taken)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(taken)
}
