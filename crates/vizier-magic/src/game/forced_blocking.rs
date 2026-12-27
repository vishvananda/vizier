mod described;
mod requirements;

#[cfg(test)]
pub(super) fn assert_requirement_search() {
    requirements::tests::supporting_blockers_and_capacity_preserve_global_maxima();
}

use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::LiveRule;

use super::resolve::SpellResolutionPlan;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CombatState, Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TargetRef, TurnIdRef, TypedValue,
    duration_active,
};

pub(super) const UNLIMITED_BLOCK_CAPACITY: RuleTag = RuleTag(39);
pub(super) const BLOCK_EACH_ATTACKER_REQUIREMENT: RuleTag = RuleTag(40);
/// A captured creature must be blocked while it attacks (rule 509.1c).
pub(super) const BLOCKED_IF_ABLE_REQUIREMENT: RuleTag = RuleTag(69);
/// Every creature able to block the captured creature does so (rule 509.1c).
pub(super) const ALL_ABLE_BLOCK_REQUIREMENT: RuleTag = RuleTag(70);
/// A captured creature blocks at least one attacker (rule 509.1c).
pub(super) const BLOCK_IF_ABLE_REQUIREMENT: RuleTag = RuleTag(71);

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
        MagicEventKind::EffectCreated(Box::new(EffectState {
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
        }))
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
    let captured = captured_requirements(engine, ALL_ABLE_BLOCK_REQUIREMENT, members);
    let printed: usize = members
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
            each + described::each_count(engine, blocker, std::slice::from_ref(attacker))
                + super::live_rules::pair_requirements(engine, blocker, *attacker)
                + usize::from(all)
                + usize::from(all_flying)
                + live_count(engine, *attacker, LiveRule::MustBeBlockedByAllAble)
        })
        .sum();
    printed + captured
}

/// The live rules of one kind that bind a creature. Each one is a requirement
/// of its own.
fn live_count(engine: &MagicEngine, object: ObjectId, wanted: LiveRule) -> usize {
    super::live_rules::requirements(engine, object, move |rule| rule == wanted).count()
}

/// The requirements on a creature to block at all. Each is met once, by a
/// block of any attacker, however many attackers it blocks.
pub(super) fn any_block_requirement_count(engine: &MagicEngine, blocker: ObjectId) -> usize {
    let stated = crate::state::static_combat_requirements(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        blocker,
    )
    .map_or(0, |requirements| requirements.blocks);
    let live = live_count(engine, blocker, LiveRule::BlocksIfAble);
    captured_requirements(engine, BLOCK_IF_ABLE_REQUIREMENT, &[blocker]) + stated + live
}

/// The requirements about one described creature that a block of this band by
/// `blocker` can meet.
pub(super) fn described_one_count(
    engine: &MagicEngine,
    blocker: ObjectId,
    members: &[ObjectId],
) -> usize {
    described::one_count(engine, blocker, members)
}

/// "Must be blocked by two or more creatures if able": requirements that the
/// second blocker of a band meets.
pub(super) fn two_blocker_count(engine: &MagicEngine, members: &[ObjectId]) -> usize {
    members
        .iter()
        .flat_map(|member| engine.static_restrictions(*member).unwrap_or_default())
        .filter(|restriction| {
            matches!(
                restriction,
                vizier_content_magic::StaticRestriction::Prohibition {
                    act: vizier_rules::ProhibitedAct::RequireTwoBlockers,
                    ..
                }
            )
        })
        .count()
}

/// Requirements on an attacker are met once per blocked band, not per blocker.
pub(super) fn required_block_count(engine: &MagicEngine, members: &[ObjectId]) -> usize {
    let captured = captured_requirements(engine, BLOCKED_IF_ABLE_REQUIREMENT, members);
    let printed: usize = members
        .iter()
        .map(|object| {
            crate::state::required_block_instances(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                *object,
            )
            .unwrap_or(0)
                + live_count(engine, *object, LiveRule::MustBeBlocked)
        })
        .sum();
    printed + captured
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
    super::attack_cap::Caps::read(engine).is_some_and(|caps| caps.blockers.is_some())
        || combat.attackers.iter().any(|attack| required_block_count(engine, &[attack.attacker]) != 0
        || two_blocker_count(engine, &[attack.attacker]) != 0
        || described::requirements(engine, &[attack.attacker]).iter().any(|rule| !rule.each)
        || engine.object_has_keyword(attack.attacker, "Menace")
        || super::combat_blocker_count::maximum(engine, attack.attacker).is_some())
        || engine.creatures().iter().any(|blocker| {
            engine.static_restrictions(*blocker).unwrap_or_default().iter().any(|restriction| {
                matches!(restriction,
                    vizier_content_magic::StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
                    | vizier_content_magic::StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
                    | vizier_content_magic::StaticRestriction::DescribedBlock {
                        act: vizier_rules::ProhibitedAct::BlockNeedsCompanion,
                        ..
                    }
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

/// The requirements that resolved effects place on these creatures. Each
/// effect is a requirement of its own. One pass over the active effects.
fn captured_requirements(engine: &MagicEngine, query: RuleTag, members: &[ObjectId]) -> usize {
    engine
        .state
        .active_effects()
        .filter(|(_, effect)| {
            effect_is_query(engine, effect, RuleQueryKind::Requirement, query)
                && matches!(
                    effect.captured.as_slice(),
                    [TypedValue::Object(ObjectReference::Live(object))] if members.contains(object)
                )
        })
        .count()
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
