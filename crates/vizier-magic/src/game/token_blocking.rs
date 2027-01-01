//! Tokens that an effect puts onto the battlefield blocking (rules 506.3e
//! and 509.4).
//!
//! The token is a blocking creature that was never declared: it does not
//! "block" (rules 509.3a and 509.3b), and no restriction, requirement or cost
//! of a declaration applies to it. The attacker becomes blocked if it was
//! not (rules 509.1h and 509.3c), and it becomes blocked by the token (rule
//! 509.3d).
//!
//! The observers read the token's characteristics, so they run on a staged
//! copy of the engine that holds the token. Only this instruction pays for
//! that copy.

use vizier_core::{ObjectId, PlayerId};

use super::combat_pair_triggers::{CombatPairObservation, observe_pair};
use super::command::InitialMutation;
use super::{EngineFault, MagicEngine};
use crate::state::{
    BlockOrigin, BlockStatus, BlockerAssignment, MagicEventKind, ObjectReference, RuleTag,
    RulesSource,
};
use vizier_content_magic::TriggerSubject;

/// Plan the blocks of the tokens that `creations` put onto the battlefield.
/// The work is linear in the attackers and in the blockers for each token.
pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    (controller, attacker): (PlayerId, ObjectId),
    pending: &[MagicEventKind],
    creations: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    // Several creations of one instruction share the combat record.
    let combat = pending
        .iter()
        .rev()
        .find_map(|event| {
            if let MagicEventKind::CombatChanged { after, .. } = event {
                Some(after.as_deref())
            } else {
                None
            }
        })
        .unwrap_or_else(|| engine.active_flow().combat.as_deref());
    // A creature that does not attack this player, one of its planeswalkers
    // or a battle that it protects is not blocked (rules 506.3e and 509.4a).
    let Some(before) = combat.filter(|combat| {
        combat.attackers.iter().any(|assignment| {
            assignment.attacker == attacker && assignment.defending_player == controller
        })
    }) else {
        return Ok(Vec::new());
    };
    let mut staged = pending.to_vec();
    staged.extend_from_slice(creations);
    let (state, _) = engine.preview_initial_mutations(
        &engine.state,
        RulesSource::Object(source.clone()),
        crate::state::CauseRef::Rule(RuleTag(31)),
        vec![InitialMutation::Events(staged)],
    )?;
    let mut view = engine.clone();
    view.state = state;
    crate::state::forget_derived(&view.state);
    // A permanent that is no creature never blocks (rule 506.3a).
    let tokens = creations
        .iter()
        .filter_map(|event| {
            if let MagicEventKind::ObjectCreated { object, .. } = event {
                Some(object.id)
            } else {
                None
            }
        })
        .filter(|token| view.is_current_creature(*token))
        .collect::<Vec<_>>();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let caused_by = engine.state.next_event;
    let mut after = before.clone();
    // Rule 702.22h: a creature that blocks one of a band blocks all of it.
    let attackers = super::combat::band_members(&after, attacker);
    let mut newly_blocked = Vec::new();
    for assignment in &mut after.attackers {
        if attackers.contains(&assignment.attacker)
            && assignment.block_status == BlockStatus::Unblocked
        {
            assignment.block_status = BlockStatus::BecameBlocked { event: caused_by };
            newly_blocked.push(assignment.attacker);
        }
    }
    for &blocker in &tokens {
        after.blockers.push(BlockerAssignment {
            blocker,
            controller,
            attackers: attackers.clone(),
            origin: BlockOrigin::PutBlocking,
            declared_at: caused_by,
        });
    }
    after.record_blockers();
    let mut observed = Vec::new();
    super::combat_pair_triggers::observe_pairs(
        &view,
        &after,
        &tokens.iter().flat_map(|&blocker| {
            attackers
                .iter()
                .map(move |&attacker| (attacker, blocker, BlockOrigin::PutBlocking))
        }),
        caused_by,
        &mut observed,
    )?;
    for &blocker in &tokens {
        for &attacker in &attackers {
            observe_pair(
                &view,
                attacker,
                blocker,
                CombatPairObservation {
                    role: TriggerSubject::CombatAttacker,
                    origin: BlockOrigin::PutBlocking,
                },
                caused_by,
                &mut observed,
            )?;
        }
        observed.extend(super::delayed_destruction::put_blocking_triggers(
            &view, blocker, caused_by, &after,
        )?);
    }
    if !newly_blocked.is_empty() {
        super::described_subjects::observe_blocks(&view, &after, &[], caused_by, &mut observed)?;
        for attacker in newly_blocked {
            observed.extend(super::delayed_destruction::becomes_blocked_triggers(
                &view, &after, attacker, caused_by,
            )?);
        }
    }
    super::trigger_rule::apply_uncaused(view.rules_query(), &mut observed, 0)?;
    view.retain_declaration_triggers(&mut observed)?;
    let mut events = vec![MagicEventKind::CombatChanged {
        game: engine.state.active_game_id(),
        flow: engine.active_flow_id(),
        before: Some(vizier_core::Shared::new(before.clone())),
        after: Some(vizier_core::Shared::new(after.clone())),
    }];
    events.extend(view.combat_block_history_mutations(&after)?);
    events.extend(super::combat_opponents::record(&view, &after)?);
    events.extend(super::triggers::enqueue_triggers(&view.state, observed)?);
    Ok(events)
}
