//! A created replacement of the next draw whose text is an event body (rules
//! 614.1a and 614.11), such as "The next time you would draw a card this turn,
//! you gain 5 life instead."
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::ProposalKind;

use super::command::BoundaryPlan;
use super::{EngineFault, MagicEngine, event_body};
use crate::state::{
    EffectId, EffectKind, EffectState, GameInt, MagicEventKind, NEXT_DRAW_BODY_CLASS,
    ReplacementEffect, RulesSource, TypedValue, duration_active,
};

/// Replace the first draw of each instruction whose player has such an effect.
/// The effect ends, its body is queued, and the later draws of the
/// instruction belong to the body, as their number.
///
/// An effect that a resolution created for one draw applies before the static
/// rules of the same draw, as the other created draw replacements do. The work
/// is linear in the draw instructions times the active effects.
pub(super) fn plan(
    engine: &MagicEngine,
    mut plan: BoundaryPlan,
) -> Result<BoundaryPlan, EngineFault> {
    let mut used = BTreeSet::new();
    let mut records = Vec::new();
    let mut taken = Vec::new();
    for instruction in &mut plan.draws {
        if instruction.count <= 0 {
            continue;
        }
        let Some((id, effect)) = next(engine, instruction.player, &used) else {
            continue;
        };
        // A draw that can't happen is not replaced (rule 614.17c).
        if super::skip_replacement::cant_draw(engine, instruction.player)? {
            continue;
        }
        // The ability, and the target that its body names.
        let [TypedValue::AbilityDefinition(ability), named @ ..] = effect.captured.as_slice()
        else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let query = engine.rules_query();
        let body =
            event_body::BodyRule::created(query, *ability, source.clone(), instruction.player)?;
        used.insert(id);
        taken.push(instruction.player);
        records.push(MagicEventKind::EffectRemoved {
            effect: id,
            before: Box::new(effect.clone()),
        });
        let mut values = vec![TypedValue::Integer(GameInt::new(instruction.count - 1))];
        values.extend(named.iter().cloned());
        event_body::record(query, &mut records, vec![body], &values)?;
        instruction.count = 0;
    }
    plan.draws.retain(|instruction| instruction.count > 0);
    plan.before.append(&mut records);
    for player in taken {
        super::skip_replacement::draw_proposals::note_taken(engine, &mut plan, player);
    }
    Ok(plan)
}

/// Whether an effect replaces the next draw of `player`. Its body takes the
/// later draws of the instruction with it, and they happen after it (rules
/// 614.11 and 614.11a).
pub(super) fn watches(engine: &MagicEngine, player: PlayerId) -> bool {
    next(engine, player, &BTreeSet::new()).is_some()
}

/// Whether an instruction of `player` is carried out one card at a time,
/// because a card can be offered or dredged between two of them.
pub(super) fn draws_one_at_a_time(engine: &MagicEngine, player: PlayerId, interrupt: bool) -> bool {
    (interrupt || super::dredge::in_pack(engine)) && !watches(engine, player)
}

/// The first unused effect that watches the next draw of `player`.
fn next<'a>(
    engine: &'a MagicEngine,
    player: PlayerId,
    used: &BTreeSet<EffectId>,
) -> Option<(EffectId, &'a EffectState)> {
    engine.state.active_effects().find(|(id, effect)| {
        matches!(
            &effect.kind,
            EffectKind::Replacement(ReplacementEffect {
                proposal_kind: ProposalKind::Draw,
                predicate: None,
                priority: NEXT_DRAW_BODY_CLASS,
                ..
            })
        ) && effect.controller == Some(player)
            && !used.contains(id)
            && duration_active(&engine.state, &effect.duration)
    })
}
