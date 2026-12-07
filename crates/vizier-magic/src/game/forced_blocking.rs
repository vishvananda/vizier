mod requirements;

#[cfg(test)]
pub(super) fn assert_requirement_search() {
    requirements::tests::supporting_blockers_and_capacity_preserve_global_maxima();
}

use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};

use super::resolve::SpellResolutionPlan;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CombatState, Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TargetRef, TurnIdRef, TypedValue,
    duration_active,
};

pub(super) const UNLIMITED_BLOCK_CAPACITY: RuleTag = RuleTag(39);
pub(super) const BLOCK_EACH_ATTACKER_REQUIREMENT: RuleTag = RuleTag(40);

pub(super) fn plan(
    engine: &MagicEngine,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    target: &TargetRef,
    plan: &mut SpellResolutionPlan,
) -> Result<(), EngineFault> {
    let ids = [
        plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
        plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
    ];
    plan.mutations.extend(effect_events(
        engine,
        ids,
        spell_object,
        spell.controller,
        spell.program,
        target,
    )?);
    Ok(())
}

struct QueryEventContext<'a> {
    engine: &'a MagicEngine,
    source: RulesSource,
    controller: PlayerId,
    duration: Duration,
    program: ProgramId,
    captured: Vec<TypedValue>,
}

impl QueryEventContext<'_> {
    fn event(&self, id: EffectId, kind: RuleQueryKind, query: RuleTag) -> MagicEventKind {
        MagicEventKind::EffectCreated(EffectState {
            id,
            game: self.engine.state.active_game_id(),
            flow: Some(self.engine.active_flow_id()),
            source: self.source.clone(),
            controller: Some(self.controller),
            created_at: self.engine.state.next_timestamp,
            duration: self.duration.clone(),
            program: self.program,
            kind: EffectKind::Query(RuleQueryEffect {
                kind,
                query,
                predicate: None,
                priority: 0,
            }),
            captured: self.captured.clone(),
        })
    }
}

pub(super) fn effect_events(
    engine: &MagicEngine,
    ids: [EffectId; 2],
    spell: ObjectId,
    controller: PlayerId,
    program: ProgramId,
    target: &TargetRef,
) -> Result<[MagicEventKind; 2], EngineFault> {
    let TargetRef::Object(target) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let context = QueryEventContext {
        engine,
        source: RulesSource::Object(ObjectReference::Live(spell)),
        controller,
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        captured: vec![TypedValue::Object(ObjectReference::Live(*target))],
    };
    Ok([
        context.event(ids[0], RuleQueryKind::Permission, UNLIMITED_BLOCK_CAPACITY),
        context.event(
            ids[1],
            RuleQueryKind::Requirement,
            BLOCK_EACH_ATTACKER_REQUIREMENT,
        ),
    ])
}

pub(super) fn grants_unlimited_block_capacity(engine: &MagicEngine, blocker: ObjectId) -> bool {
    query_targets(
        engine,
        RuleQueryKind::Permission,
        UNLIMITED_BLOCK_CAPACITY,
        blocker,
    )
}

/// Count the existing typed requirements met by one blocker blocking a band.
/// Independent requirements add, including a temporary must-block-each effect.
pub(super) fn requirement_count(
    engine: &MagicEngine,
    blocker: ObjectId,
    members: &[ObjectId],
) -> usize {
    let each = engine
        .state
        .active_effects()
        .filter(|(_, effect)| {
            effect_is_query(
                engine,
                effect,
                RuleQueryKind::Requirement,
                BLOCK_EACH_ATTACKER_REQUIREMENT,
            ) && effect.captured.first()
                == Some(&TypedValue::Object(ObjectReference::Live(blocker)))
        })
        .count();
    let flying = engine.object_has_keyword(blocker, "Flying");
    members
        .iter()
        .map(|attacker| {
            let all = crate::state::must_be_blocked_by_all_able(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *attacker,
            )
            .unwrap_or(false);
            let all_flying = flying
                && crate::state::must_be_blocked_by_all_flying(
                    &engine.state,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    *attacker,
                )
                .unwrap_or(false);
            each + super::provoke::requirement_count(engine, blocker, *attacker)
                + usize::from(all)
                + usize::from(all_flying)
        })
        .sum()
}

/// Requirements on an attacker are met once per blocked band, not per blocker.
pub(super) fn required_block_count(engine: &MagicEngine, members: &[ObjectId]) -> usize {
    members
        .iter()
        .map(|object| {
            crate::state::required_block_instances(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *object,
            )
            .unwrap_or(0)
        })
        .sum()
}

pub(super) fn requirements_satisfied(
    engine: &MagicEngine,
    player: PlayerId,
    combat: &CombatState,
) -> bool {
    requirements::satisfied(engine, player, combat)
}

pub(super) fn preview_minima(
    engine: &MagicEngine,
    combat: &CombatState,
) -> std::collections::BTreeMap<ObjectId, usize> {
    requirements::preview_minima(engine, combat)
}

/// These restrictions require a complete declaration to derive the per-blocker
/// minima rather than treating each blocker's choices independently.
pub(super) fn has_joint_restrictions(engine: &MagicEngine, combat: &CombatState) -> bool {
    combat.attackers.iter().any(|attack| required_block_count(engine, &[attack.attacker]) != 0
        || engine.object_has_keyword(attack.attacker, "Menace")
        || super::combat_blocker_count::maximum(engine, attack.attacker).is_some())
        || engine.creatures().iter().any(|blocker| {
            engine.static_restrictions(*blocker).unwrap_or_default().iter().any(|restriction| {
                matches!(restriction,
                    vizier_content_magic::StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
                    | vizier_content_magic::StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
                )
            })
        })
}

/// Requirements (CR 509.1c) cannot demand an assignment forbidden by menace.
/// Count distinct available creatures, including ones able to block another
/// member of a band, rather than creatures unable to block this group.
pub(super) fn group_has_enough_blockers(
    engine: &MagicEngine,
    defender: PlayerId,
    group: &[ObjectId],
) -> bool {
    if group
        .iter()
        .any(|member| engine.object_has_keyword(*member, "Menace"))
        && group
            .iter()
            .any(|member| super::combat_blocker_count::maximum(engine, *member).is_some())
    {
        return false;
    }
    !group
        .iter()
        .any(|member| engine.object_has_keyword(*member, "Menace"))
        || engine
            .creatures()
            .into_iter()
            .filter(|blocker| {
                engine.can_block(*blocker, defender)
                    && engine.block_capacity(*blocker) != 0
                    && group
                        .iter()
                        .any(|member| engine.can_block_attacker(*blocker, *member))
            })
            .take(2)
            .count()
            == 2
}

fn query_targets(
    engine: &MagicEngine,
    kind: RuleQueryKind,
    query: RuleTag,
    object: ObjectId,
) -> bool {
    engine.state.active_effects().any(|(_, effect)| {
        effect_is_query(engine, effect, kind, query)
            && effect.captured.first() == Some(&TypedValue::Object(ObjectReference::Live(object)))
    })
}

fn effect_is_query(
    engine: &MagicEngine,
    effect: &EffectState,
    kind: RuleQueryKind,
    query: RuleTag,
) -> bool {
    matches!(
        effect.kind,
        EffectKind::Query(RuleQueryEffect {
            kind: effect_kind,
            query: effect_query,
            ..
        }) if effect_kind == kind && effect_query == query
    ) && duration_active(&engine.state, &effect.duration)
}
