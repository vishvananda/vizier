use super::{
    BTreeMap, BTreeSet, GameInstanceId, MagicState, ObjectId, ObjectRole, StateValidationError,
    ZoneKind, validate_object_reference,
};
use crate::state::{ObjectReference, PriorityState};

pub(in crate::state) fn validate_stack(
    state: &MagicState,
    game: GameInstanceId,
    region: &super::super::RegionState,
    resolving: Option<&ObjectReference>,
    priority: &PriorityState,
) -> Result<(), StateValidationError> {
    for object_id in &region.loose_objects {
        let object = state
            .objects()
            .get(*object_id)
            .ok_or(StateValidationError::MissingObject)?;
        if !matches!(
            object.role,
            ObjectRole::Spell(_) | ObjectRole::StackAbility(_) | ObjectRole::InherentAbility(_)
        ) {
            return Err(StateValidationError::InvalidStackRole);
        }
    }
    match resolving {
        Some(ObjectReference::Live(object)) => {
            let Some(index) = region
                .loose_objects
                .iter()
                .position(|entry| entry == object)
            else {
                return Err(StateValidationError::InvalidResolvingObject);
            };
            // Spells cast during resolution wait on the stack until the
            // resolving object finishes and priority becomes available.
            let above = &region.loose_objects[index + 1..];
            if !above.is_empty()
                && (*priority != PriorityState::Unavailable
                    || above.iter().any(|id| {
                        !state
                            .objects()
                            .get(*id)
                            .is_some_and(|row| matches!(row.role, ObjectRole::Spell(_)))
                    }))
            {
                return Err(StateValidationError::InvalidResolvingObject);
            }
        }
        Some(ObjectReference::LastKnown(id)) => {
            let snapshot = state
                .last_known
                .get(*id)
                .ok_or(StateValidationError::InvalidResolvingObject)?;
            if snapshot.game != game
                || snapshot.object.location.region != region.id
                || state.objects().get(snapshot.object.id).is_some()
                || !matches!(
                    snapshot.object.role,
                    ObjectRole::Spell(_)
                        | ObjectRole::StackAbility(_)
                        | ObjectRole::InherentAbility(_)
                )
            {
                return Err(StateValidationError::InvalidResolvingObject);
            }
        }
        None => {}
    }
    Ok(())
}

const MAX_COMBATANTS: usize = 4_096;
const MAX_BLOCKER_HISTORY: usize = 16_384;
const MAX_DAMAGE_DIVISIONS: usize = 16_384;

pub(in crate::state) fn validate_combat(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    flow: &super::super::GameFlowState,
) -> Result<(), StateValidationError> {
    let Some(combat) = &flow.combat else {
        return Ok(());
    };
    if !game.players.contains_key(&combat.phase_owner)
        || flow.turn.phase != super::super::PhaseKind::Combat
        || flow.turn.player.id() != combat.phase_owner
        || !combat_stage_matches_step(combat.stage, flow.turn.step)
        || (!combat.declared_defenders.is_empty()
            && flow.turn.step != Some(super::super::StepKind::DeclareBlockers))
        || !unique_players(game, &combat.attacking_players)
        || !unique_players(game, &combat.defending_players)
        || !combat.attacking_players.contains(&combat.phase_owner)
        || combat
            .attacking_players
            .iter()
            .any(|player| combat.defending_players.contains(player))
        || combat.player_attacks.iter().any(|(attacker, defender)| {
            !combat.attacking_players.contains(attacker)
                || !combat.defending_players.contains(defender)
        })
        || combat.attackers.len() > MAX_COMBATANTS
        || combat.blockers.len() > MAX_COMBATANTS
        || (!combat.had_attackers && !combat.attackers.is_empty())
    {
        return Err(StateValidationError::InvalidCombat);
    }
    validate_combat_stage(combat)?;
    let mut attackers = BTreeSet::new();
    let mut history_size = 0usize;
    for attacker in &combat.attackers {
        history_size = history_size.saturating_add(attacker.blockers_seen.len());
        if history_size > MAX_BLOCKER_HISTORY {
            return Err(StateValidationError::InvalidCombat);
        }
        for blocker in &attacker.blockers_seen {
            validate_object_reference(state, game_id, blocker)?;
        }
        if !attackers.insert(attacker.attacker)
            || !combat.attacking_players.contains(&attacker.controller)
            || !combat
                .defending_players
                .contains(&attacker.defending_player)
            || attacker.declared_at >= state.next_event
        {
            return Err(StateValidationError::InvalidCombat);
        }
        validate_combat_permanent(state, game_id, game, attacker.attacker)?;
        validate_defender(
            state,
            game_id,
            game,
            &combat.defending_players,
            &attacker.declared_defender,
            false,
        )?;
        if let Some(defender) = &attacker.current_defender {
            validate_defender(
                state,
                game_id,
                game,
                &combat.defending_players,
                defender,
                true,
            )?;
        }
        if let Some(super::super::DefenderRef::Player(player)) = &attacker.current_defender
            && *player != attacker.defending_player
        {
            return Err(StateValidationError::InvalidCombat);
        }
    }
    validate_blockers(state, game_id, game, combat, &attackers)?;
    validate_damage_step(state, game_id, game, combat, &attackers)
}

pub(in crate::state) fn combat_stage_matches_step(
    stage: super::super::CombatStage,
    step: Option<super::super::StepKind>,
) -> bool {
    match stage {
        super::super::CombatStage::Beginning => matches!(
            step,
            Some(
                super::super::StepKind::BeginningOfCombat
                    | super::super::StepKind::DeclareAttackers
            )
        ),
        super::super::CombatStage::AttackersDeclared => matches!(
            step,
            Some(
                super::super::StepKind::DeclareAttackers | super::super::StepKind::DeclareBlockers
            )
        ),
        super::super::CombatStage::BlockersDeclared => matches!(
            step,
            Some(super::super::StepKind::DeclareBlockers | super::super::StepKind::CombatDamage)
        ),
        super::super::CombatStage::Damage => matches!(
            step,
            Some(
                super::super::StepKind::DeclareBlockers
                    | super::super::StepKind::FirstStrikeCombatDamage
                    | super::super::StepKind::CombatDamage
                    | super::super::StepKind::EndOfCombat
            )
        ),
        super::super::CombatStage::Complete => matches!(
            step,
            Some(super::super::StepKind::CombatDamage | super::super::StepKind::EndOfCombat)
        ),
    }
}

pub(in crate::state) fn validate_combat_stage(
    combat: &super::super::CombatState,
) -> Result<(), StateValidationError> {
    let invalid = match combat.stage {
        super::super::CombatStage::Beginning => {
            combat.had_attackers
                || !combat.attackers.is_empty()
                || !combat.blockers.is_empty()
                || combat.damage_step.is_some()
        }
        super::super::CombatStage::AttackersDeclared => {
            combat
                .blockers
                .iter()
                .any(|blocker| !combat.declared_defenders.contains(&blocker.controller))
                || combat.damage_step.is_some()
        }
        super::super::CombatStage::BlockersDeclared => combat.damage_step.is_some(),
        super::super::CombatStage::Damage => combat.damage_step.is_none(),
        super::super::CombatStage::Complete => false,
    };
    // Only a partial declaration names who has declared, and someone is left.
    let partial = !combat.declared_defenders.is_empty()
        && (combat.stage != super::super::CombatStage::AttackersDeclared
            || combat.declared_defenders.len() >= combat.defending_players.len()
            || combat
                .declared_defenders
                .iter()
                .any(|player| !combat.defending_players.contains(player)));
    if invalid || partial {
        Err(StateValidationError::InvalidCombat)
    } else {
        Ok(())
    }
}

pub(in crate::state) fn unique_players(
    game: &super::super::GameInstanceState,
    players: &[vizier_core::PlayerId],
) -> bool {
    !players.is_empty()
        && players.len() <= MAX_COMBATANTS
        && players
            .iter()
            .all(|player| game.players.contains_key(player))
        && strictly_unique(players)
}

pub(in crate::state) fn strictly_unique<T: Ord + Clone>(values: &[T]) -> bool {
    values.iter().cloned().collect::<BTreeSet<_>>().len() == values.len()
}

pub(in crate::state) fn validate_combat_permanent(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    object: ObjectId,
) -> Result<(), StateValidationError> {
    let object = state
        .objects()
        .get(object)
        .ok_or(StateValidationError::InvalidCombat)?;
    let battlefield = game
        .regions
        .get(object.location.region)
        .is_some_and(|region| region.kind == ZoneKind::Battlefield);
    if object.game == game_id
        && battlefield
        && matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    {
        Ok(())
    } else {
        Err(StateValidationError::InvalidCombat)
    }
}

pub(in crate::state) fn validate_defender(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    defending_players: &[vizier_core::PlayerId],
    defender: &super::super::DefenderRef,
    require_live: bool,
) -> Result<(), StateValidationError> {
    match defender {
        super::super::DefenderRef::Player(player) => {
            if defending_players.contains(player) && game.players.contains_key(player) {
                Ok(())
            } else {
                Err(StateValidationError::InvalidCombat)
            }
        }
        super::super::DefenderRef::Planeswalker(reference)
        | super::super::DefenderRef::Battle(reference) => {
            validate_object_reference(state, game_id, reference)?;
            match reference {
                super::super::ObjectReference::Live(object) => {
                    validate_combat_permanent(state, game_id, game, *object)
                }
                super::super::ObjectReference::LastKnown(last_known) if !require_live => {
                    if state.last_known.get(*last_known).is_some_and(|value| {
                        matches!(value.object.role, super::super::ObjectRole::Permanent(_))
                    }) {
                        Ok(())
                    } else {
                        Err(StateValidationError::InvalidCombat)
                    }
                }
                super::super::ObjectReference::LastKnown(_) => {
                    Err(StateValidationError::InvalidCombat)
                }
            }
        }
    }
}

pub(in crate::state) fn validate_blockers(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    combat: &super::super::CombatState,
    attackers: &BTreeSet<ObjectId>,
) -> Result<(), StateValidationError> {
    let mut blocker_ids = BTreeSet::new();
    let mut edges = BTreeMap::<ObjectId, BTreeSet<ObjectId>>::new();
    for blocker in &combat.blockers {
        if !blocker_ids.insert(blocker.blocker)
            || !combat.defending_players.contains(&blocker.controller)
            || !strictly_unique(&blocker.attackers)
            || blocker
                .attackers
                .iter()
                .any(|attacker| !attackers.contains(attacker))
            || blocker.declared_at >= state.next_event
        {
            return Err(StateValidationError::InvalidCombat);
        }
        validate_combat_permanent(state, game_id, game, blocker.blocker)?;
        for attacker in &blocker.attackers {
            edges.entry(*attacker).or_default().insert(blocker.blocker);
        }
    }
    for attacker in &combat.attackers {
        let actual = edges.remove(&attacker.attacker).unwrap_or_default();
        if actual.iter().any(|blocker| {
            !attacker
                .blockers_seen
                .contains(&super::super::ObjectReference::Live(*blocker))
        }) {
            return Err(StateValidationError::InvalidCombat);
        }
        if !actual.is_empty()
            && !matches!(
                attacker.block_status,
                super::super::BlockStatus::BecameBlocked { .. }
            )
        {
            return Err(StateValidationError::InvalidCombat);
        }
    }
    Ok(())
}

pub(in crate::state) fn validate_damage_step(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &super::super::GameInstanceState,
    combat: &super::super::CombatState,
    attackers: &BTreeSet<ObjectId>,
) -> Result<(), StateValidationError> {
    let Some(damage) = &combat.damage_step else {
        return Ok(());
    };
    let blockers = combat
        .blockers
        .iter()
        .map(|blocker| blocker.blocker)
        .collect::<BTreeSet<_>>();
    let participants = attackers.union(&blockers).copied().collect::<BTreeSet<_>>();
    if !damage.first_step_occurred
        && (matches!(damage.kind, super::super::DamageStepKind::FirstStrike)
            || !damage.first_step_non_strikers.is_empty())
        || !strictly_unique(&damage.first_step_non_strikers)
        || damage
            .first_step_non_strikers
            .iter()
            .any(|object| !participants.contains(object))
        || damage.assignments.len() > MAX_COMBATANTS
    {
        return Err(StateValidationError::InvalidCombat);
    }
    let mut sources = BTreeSet::new();
    let mut divisions = 0_usize;
    for assignment in &damage.assignments {
        if !sources.insert(assignment.source)
            || !participants.contains(&assignment.source)
            || assignment.recipients.is_empty()
            || (damage.assignment_phase == super::super::DamageAssignmentPhase::Attackers
                && !attackers.contains(&assignment.source))
        {
            return Err(StateValidationError::InvalidCombat);
        }
        let mut recipients = BTreeSet::new();
        for division in &assignment.recipients {
            divisions = divisions.saturating_add(1);
            if division.amount.get() < 0 || !recipients.insert(division.recipient.clone()) {
                return Err(StateValidationError::InvalidCombat);
            }
            match &division.recipient {
                super::super::CombatDamageRecipient::Object(
                    super::super::ObjectReference::Live(object),
                ) => {
                    validate_combat_permanent(state, game_id, game, *object)?;
                }
                super::super::CombatDamageRecipient::Defender(defender) => validate_defender(
                    state,
                    game_id,
                    game,
                    &combat.defending_players,
                    defender,
                    true,
                )?,
                super::super::CombatDamageRecipient::Object(
                    super::super::ObjectReference::LastKnown(_),
                ) => return Err(StateValidationError::InvalidCombat),
            }
        }
    }
    if divisions > MAX_DAMAGE_DIVISIONS {
        Err(StateValidationError::InvalidCombat)
    } else {
        Ok(())
    }
}
