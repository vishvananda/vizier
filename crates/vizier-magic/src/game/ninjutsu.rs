//! Announcement facts and combat entry for ninjutsu activations.
use super::evaluator::RuntimeValue;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockStatus, CharacteristicRules, CombatStage, DefenderRef,
    Duration, MagicEventKind, MagicState, ObjectReference, ObjectRole, StackAbilityState,
    StackChoices, TargetRef, TypedValue, ZoneKind,
};
use std::collections::BTreeSet;
use vizier_content_magic::{AbilityDefinition, AdditionalCostDefinition};
use vizier_core::{ObjectId, PlayerId};

pub(super) use crate::state::AttackingEntry;

pub(super) fn is_ability(ability: &AbilityDefinition) -> bool {
    ability.additional_costs == [AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker]
}

pub(super) fn unblocked_attacker(
    query: RulesQuery<'_>,
    player: PlayerId,
    object: ObjectId,
) -> Option<&crate::state::AttackerAssignment> {
    let combat = query.active_flow().combat.as_ref()?;
    if !matches!(
        combat.stage,
        CombatStage::BlockersDeclared | CombatStage::Damage | CombatStage::Complete
    ) {
        return None;
    }
    let attacker = combat
        .attackers
        .iter()
        .find(|attacker| attacker.attacker == object)?;
    let permanent = query.object(object)?;
    if !matches!(permanent.role, ObjectRole::Permanent(_))
        || query.controller(object) != Some(player)
        || attacker.controller != player
        || attacker.block_status != BlockStatus::Unblocked
    {
        return None;
    }
    Some(attacker)
}

impl MagicEngine {
    pub(super) fn ninjutsu_cost_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        object: ObjectId,
    ) -> bool {
        let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
            return false;
        };
        let source_allowed = self
            .state
            .objects()
            .get(activation.source)
            .is_some_and(|source| {
                source.location == self.location(ZoneKind::Hand, Some(player))
                    || (source.location.container.is_none()
                        && self.owner(activation.source) == Some(player)
                        && self.source_ability_zone(activation.source) == Some(ZoneKind::Command)
                        && self
                            .effective_activated_ability_definition(
                                activation.source,
                                activation.ability_ordinal,
                            )
                            .is_some_and(|ability| {
                                is_ability(ability)
                                    && ability.active_zones.zones.as_slice()
                                        == [
                                            vizier_content_magic::AbilityZone::Hand,
                                            vizier_content_magic::AbilityZone::Command,
                                        ]
                            }))
            });
        source_allowed && unblocked_attacker(self.rules_query(), player, object).is_some()
    }
}

/// Lock the returned creature's actual defender before costs remove it from combat.
pub(super) fn capture_defender(
    query: RulesQuery<'_>,
    player: PlayerId,
    choices: &StackChoices,
) -> Option<Vec<TypedValue>> {
    let ObjectReference::Live(object) = choices.ordered_objects.first()? else {
        return None;
    };
    let attacker = unblocked_attacker(query, player, *object)?;
    let defender = match attacker
        .current_defender
        .as_ref()
        .unwrap_or(&attacker.declared_defender)
    {
        DefenderRef::Player(player) => TypedValue::Player(*player),
        DefenderRef::Planeswalker(object) | DefenderRef::Battle(object) => {
            TypedValue::Object(object.clone())
        }
    };
    Some(vec![
        defender,
        TypedValue::Player(attacker.defending_player),
    ])
}

pub(super) fn parameters(
    query: RulesQuery<'_>,
    ability: &StackAbilityState,
) -> Option<Vec<RuntimeValue>> {
    let source = query.reference_object(&ability.source)?.id;
    let [defender, TypedValue::Player(defending_player)] = ability.captured.as_slice() else {
        return None;
    };
    let defender = match defender {
        TypedValue::Player(player) => TargetRef::Player(*player),
        TypedValue::Object(reference) => TargetRef::Object(query.reference_object(reference)?.id),
        _ => return None,
    };
    Some(vec![
        RuntimeValue::Target(TargetRef::Object(source)),
        RuntimeValue::Player(ability.controller),
        RuntimeValue::Target(defender),
        RuntimeValue::Player(*defending_player),
    ])
}

/// The reveal is retained while this exact activated ability exists on the stack.
pub(super) fn reveal(
    query: RulesQuery<'_>,
    source: ObjectId,
    stack: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let viewers = query
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    super::knowledge::objects_mutations_with(
        query,
        &crate::state::RulesSource::Object(ObjectReference::Live(source)),
        &viewers,
        &[source],
        &super::knowledge::ObjectKnowledgeSpec {
            facts: crate::state::KnowledgeMask::ALL,
            duration: Duration::WhileSource(ObjectReference::Live(stack)),
        },
    )
}

/// Runs after the successful zone transition, against its new incarnation.
pub(super) fn enter_attacking(
    state: &MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    entry: &AttackingEntry,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let query = RulesQuery::new(state, pack, rules);
    let Some(permanent) = query.object(target) else {
        return Ok(Vec::new());
    };
    if !matches!(permanent.role, ObjectRole::Permanent(_))
        || query.controller(target) != Some(entry.controller)
        || !query
            .current_characteristics(target)
            .map_err(|_| EngineFault::Characteristics)?
            .type_line
            .card_types
            .contains(&pack.creature_type().ok_or(EngineFault::Characteristics)?)
    {
        return Ok(Vec::new());
    }
    let Some(before) = query.active_flow().combat.as_ref() else {
        return Ok(Vec::new());
    };
    enter_attacking_in_combat(query, target, entry, before)
}

/// A creature put onto the battlefield attacking makes the player whom it
/// attacks a defending player, also when no declared creature attacks that
/// player (rule 508.4). The work is linear in the players of the combat.
pub(super) fn add_defending_player(combat: &mut crate::state::CombatState, player: PlayerId) {
    if !combat.defending_players.contains(&player) {
        combat.defending_players.push(player);
    }
}

/// A creature that starts to attack or block during the first combat damage
/// step had neither first strike nor double strike as that step began, so it
/// assigns damage in the second step (rule 510.4). The work is linear in the
/// combatants.
pub(super) fn join_second_damage_step(combat: &mut crate::state::CombatState, object: ObjectId) {
    if let Some(damage) = combat.damage_step.as_mut()
        && damage.kind == crate::state::DamageStepKind::FirstStrike
        && !damage.first_step_non_strikers.contains(&object)
    {
        damage.first_step_non_strikers.push(object);
    }
}

pub(super) fn enter_attacking_in_combat(
    query: RulesQuery<'_>,
    target: ObjectId,
    entry: &AttackingEntry,
    before: &crate::state::CombatState,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    // A permanent under a player who is not attacking enters, but it is never
    // an attacking creature (rule 506.3b).
    if !before.attacking_players.contains(&entry.controller) {
        return Ok(Vec::new());
    }
    let defender = match &entry.defender {
        TargetRef::Player(player) => DefenderRef::Player(*player),
        TargetRef::Object(object) => super::attack_defenders::permanent_defender(query, *object),
        TargetRef::Team(_) => return Err(EngineFault::InvalidResolutionEffect),
    };
    let current_defender = match &entry.defender {
        TargetRef::Object(object) if query.object(*object).is_none() => return Ok(Vec::new()),
        TargetRef::Player(player) if !query.player_is_playing(*player) => return Ok(Vec::new()),
        _ => Some(defender.clone()),
    };
    let mut after = before.clone();
    after.attackers.push(AttackerAssignment {
        attacker: target,
        controller: entry.controller,
        origin: AttackOrigin::PutAttacking,
        declared_defender: defender,
        current_defender,
        defending_player: entry.defending_player,
        declared_at: query.next_event(),
        block_status: BlockStatus::Unblocked,
        band: None,
        blockers_seen: BTreeSet::new(),
    });
    after.had_attackers = true;
    add_defending_player(&mut after, entry.defending_player);
    join_second_damage_step(&mut after, target);
    Ok(vec![MagicEventKind::CombatChanged {
        game: query.address().game,
        flow: query.active_flow_id(),
        before: Some(vizier_core::Shared::new(before.clone())),
        after: Some(vizier_core::Shared::new(after)),
    }])
}

#[cfg(test)]
#[path = "ninjutsu_tests.rs"]
pub(crate) mod tests;

impl MagicEngine {
    pub(super) fn activation_captures(
        &self,
        ability: &AbilityDefinition,
        source: &ObjectReference,
        choices: &StackChoices,
        locked_choices: &StackChoices,
    ) -> Option<Vec<TypedValue>> {
        let query = self.rules_query();
        let mut captured =
            super::activation_announcement::resolution_captures(ability, source, locked_choices)?;
        if let Some(words) =
            super::activation_announcement::color_words(query.pack.catalog(), ability)
        {
            let substitutions = super::text_words::ability_substitutions(query, source, ability.id);
            let mask = super::text_words::color_bits(words, &substitutions);
            captured.extend(
                super::activation_announcement::resolved_colors(mask).map(TypedValue::Color),
            );
        }
        if is_ability(ability) {
            captured.extend(capture_defender(
                query,
                query.reference_owner(source)?,
                choices,
            )?);
        }
        Some(captured)
    }
}
