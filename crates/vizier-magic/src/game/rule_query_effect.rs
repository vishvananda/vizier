//! Construction and lookup of captured-subject rule-query effects.

use super::query::RulesQuery;

use super::{EngineFault, evaluator::ProgramEffect, resolve::SpellResolutionPlan};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
};
use vizier_content_magic::ProgramId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::CapturedRuleKind;

pub(super) const CANT_BLOCK: RuleTag = RuleTag(54);
pub(super) const CANT_BLOCK_SOURCE: RuleTag = RuleTag(68);
pub(super) const CONTROL_BLOCKERS: RuleTag = RuleTag(57);
pub(super) const CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT: RuleTag =
    crate::state::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT;
pub(super) const EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING: RuleTag =
    crate::state::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING;
pub(super) const CANT_ATTACK: RuleTag = RuleTag(58);
pub(super) const ASSIGNS_NO_COMBAT_DAMAGE: RuleTag = RuleTag(510_001);
/// Player-scoped spell timing permission through the recorded EOT duration.
pub(super) const CAST_SPELLS_AS_THOUGH_FLASH: RuleTag = RuleTag(701_990);
/// Provisional tags; recipient and artifact versions must be allocated together.
pub(super) const PLAYER_LIFE_TOTAL_LOCKED: RuleTag = RuleTag(104_003);
pub(super) const PLAYER_PROTECTION_FROM_EVERYTHING: RuleTag = RuleTag(702_016);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::game) enum Subject {
    Player(PlayerId),
    Object(ObjectReference),
    DirectedAttack(ObjectReference, PlayerId),
}

pub(super) fn plan_spell<'a>(
    engine: impl Into<RulesQuery<'a>>,
    spell_object: ObjectId,
    spell: &crate::state::SpellState,
    effect: &ProgramEffect,
    plan: &mut SpellResolutionPlan,
) -> Result<bool, EngineFault> {
    let ProgramEffect::CreateRuleEffect {
        rule,
        subject,
        duration,
    } = effect
    else {
        return Ok(false);
    };
    let engine = engine.into();
    let id = plan.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
    plan.mutations.extend(create(
        engine,
        QueryEffectRequest {
            id,
            source: &ObjectReference::Live(spell_object),
            controller: spell.controller,
            program: spell.program,
            subject: subject.clone(),
            duration: duration.clone(),
            rule: *rule,
        },
    )?);
    Ok(true)
}

pub(super) struct QueryEffectRequest<'a> {
    pub id: EffectId,
    pub source: &'a ObjectReference,
    pub controller: PlayerId,
    pub program: ProgramId,
    pub subject: Subject,
    pub duration: vizier_rules::DurationKind,
    pub rule: CapturedRuleKind,
}

pub(super) fn create<'a>(
    engine: impl Into<RulesQuery<'a>>,
    request: QueryEffectRequest<'_>,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    if matches!(request.subject, Subject::DirectedAttack(..))
        && request.rule != CapturedRuleKind::AttackIfAble
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let (kind, query) = match request.rule {
        CapturedRuleKind::AttackIfAble => {
            if let Subject::Object(object) | Subject::DirectedAttack(object, _) = &request.subject
                && !live_permanent(engine, object)
            {
                return Ok(None);
            }
            (
                RuleQueryKind::Requirement,
                super::attack_requirement::ATTACK_IF_ABLE,
            )
        }
        CapturedRuleKind::BlockSourceIfAble => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Requirement,
                super::provoke::BLOCK_SOURCE_IF_ABLE,
            )
        }
        CapturedRuleKind::Goad => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (RuleQueryKind::Requirement, super::goad_requirement::GOAD)
        }
        CapturedRuleKind::AssignsNoCombatDamage => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (RuleQueryKind::Restriction, ASSIGNS_NO_COMBAT_DAMAGE)
        }
        CapturedRuleKind::CantBlock | CapturedRuleKind::Detain => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Restriction,
                if request.rule == CapturedRuleKind::Detain {
                    super::detain::DETAIN
                } else {
                    CANT_BLOCK
                },
            )
        }
        CapturedRuleKind::CantBlockSource => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (RuleQueryKind::Restriction, CANT_BLOCK_SOURCE)
        }
        CapturedRuleKind::CantRegenerateDamagedBySource => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Restriction,
                super::regeneration_prohibition::CANT_BE_REGENERATED_BY_SOURCE,
            )
        }
        CapturedRuleKind::CantRegenerate => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Restriction,
                super::regeneration_prohibition::CANT_BE_REGENERATED,
            )
        }
        CapturedRuleKind::CantPreventOrRedirectDamageToObject
        | CapturedRuleKind::ExileDamagedBySourceInsteadOfDying => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Restriction,
                if request.rule == CapturedRuleKind::CantPreventOrRedirectDamageToObject {
                    CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT
                } else {
                    EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING
                },
            )
        }
        CapturedRuleKind::RememberLinkedExilePayment
        | CapturedRuleKind::RestoreLinkedExilePayment => {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        CapturedRuleKind::ControlBlockers => (RuleQueryKind::Permission, CONTROL_BLOCKERS),
        CapturedRuleKind::CastSpellsAsThoughFlash => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (RuleQueryKind::Permission, CAST_SPELLS_AS_THOUGH_FLASH)
        }
        CapturedRuleKind::PlayerLifeTotalLocked => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (RuleQueryKind::Restriction, PLAYER_LIFE_TOTAL_LOCKED)
        }
        CapturedRuleKind::PlayerProtectionFromEverything => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (
                RuleQueryKind::Restriction,
                PLAYER_PROTECTION_FROM_EVERYTHING,
            )
        }
        CapturedRuleKind::CantAttack => {
            // A creature that left the battlefield is a new object (CR
            // 400.7), so a restriction captured for the old one does
            // nothing. Wall of Dust restricts the creature it blocked at
            // that creature's controller's next upkeep; a Ball Lightning
            // sacrificed at the end of its turn was gone by then, and the
            // effect was created holding it anyway.
            if let Subject::Object(object) | Subject::DirectedAttack(object, _) = &request.subject
                && !live_permanent(engine, object)
            {
                return Ok(None);
            }
            (RuleQueryKind::Restriction, CANT_ATTACK)
        }
    };
    let captured = match request.subject {
        Subject::Player(player) => vec![TypedValue::Player(player)],
        Subject::Object(object) => vec![TypedValue::Object(object)],
        Subject::DirectedAttack(object, player) => {
            vec![TypedValue::Object(object), TypedValue::Player(player)]
        }
    };
    Ok(Some(MagicEventKind::EffectCreated(EffectState {
        id: request.id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(request.source.clone()),
        controller: Some(request.controller),
        created_at: engine.next_timestamp(),
        duration: if matches!(
            request.rule,
            CapturedRuleKind::Goad | CapturedRuleKind::Detain
        ) {
            Duration::UntilNextTurn {
                game: engine.address().game,
                flow: engine.active_flow_id(),
                player: request.controller,
                created_during: engine.active_flow().turn.turn,
            }
        } else {
            super::effect_creation::effect_duration(
                engine,
                request.duration,
                request.source,
                request.controller,
            )
        },
        program: request.program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind,
            query,
            predicate: None,
            priority: 0,
        }),
        captured,
    })))
}

/// Whether this player has an active, well-formed spell-only Flash permission.
pub(super) fn cast_spells_as_flash(engine: &crate::game::MagicEngine, player: PlayerId) -> bool {
    let query = engine.rules_query();
    query.effects().any(|(_, effect)| {
        let crate::state::EffectKind::Query(rule) = &effect.kind else {
            return false;
        };
        rule.kind == RuleQueryKind::Permission
            && rule.query == CAST_SPELLS_AS_THOUGH_FLASH
            && rule.predicate.is_none()
            && rule.priority == 0
            && effect.controller == Some(player)
            && matches!(effect.captured.as_slice(), [TypedValue::Player(captured)] if *captured == player)
            && query.duration_active(&effect.duration)
    })
}

/// Whether a captured-player restriction is active in this flow. Source
/// identity is provenance; a resolved spell may have already left the stack.
pub(super) fn player_has_rule(query: RulesQuery<'_>, player: PlayerId, tag: RuleTag) -> bool {
    query.effects().any(|(_, effect)| {
        let EffectKind::Query(rule) = &effect.kind else { return false; };
        rule.kind == RuleQueryKind::Restriction && rule.query == tag
            && rule.predicate.is_none() && rule.priority == 0
            && matches!(effect.captured.as_slice(), [TypedValue::Player(subject)] if *subject == player)
            && query.duration_active(&effect.duration)
    })
}

/// The one player who declares this combat's blocks, when an effect moved
/// that choice away from the defending players. The most recent effect wins,
/// so a second such spell replaces the first.
pub(super) fn blocker_controller<'a>(engine: impl Into<RulesQuery<'a>>) -> Option<PlayerId> {
    let engine = engine.into();
    engine
        .effects()
        .filter(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(value)
                if value.kind == RuleQueryKind::Permission && value.query == CONTROL_BLOCKERS)
                && engine.duration_active(&effect.duration)
        })
        .filter_map(|(_, effect)| match effect.captured.first() {
            Some(TypedValue::Player(player)) => Some(*player),
            _ => None,
        })
        .last()
}

fn live_permanent(engine: RulesQuery<'_>, object: &ObjectReference) -> bool {
    let ObjectReference::Live(target) = object else {
        return false;
    };
    engine.object(*target).is_some_and(|state| {
        state.game == engine.address().game
            && matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
    })
}

pub(super) fn restricts_object<'a>(
    engine: impl Into<RulesQuery<'a>>,
    query: RuleTag,
    object: ObjectId,
) -> bool {
    let engine = engine.into();
    #[cfg(any(test, feature = "runtime-profiling"))]
    let mut scanned = 0;
    let result = engine.effects().any(|(_, effect)| {
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            scanned += 1;
        }
        matches!(&effect.kind, EffectKind::Query(value)
            if value.kind == RuleQueryKind::Restriction
                && (value.query == query || (query == CANT_BLOCK && value.query == super::detain::DETAIN)))
            && engine.duration_active(&effect.duration)
            && effect.captured.first() == Some(&TypedValue::Object(ObjectReference::Live(object)))
    });
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_captured_rule_query(scanned);
    result
}

pub(super) fn cant_block_source<'a>(
    engine: impl Into<RulesQuery<'a>>,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    engine.effects().any(|(_, effect)| {
        matches!(&effect.kind, EffectKind::Query(value)
            if value.kind == RuleQueryKind::Restriction && value.query == CANT_BLOCK_SOURCE)
            && engine.duration_active(&effect.duration)
            && source_blocking_prohibition_matches(
                &effect.source,
                &effect.captured,
                blocker,
                attacker,
            )
    })
}

fn source_blocking_prohibition_matches(
    source: &RulesSource,
    captured: &[TypedValue],
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    source == &RulesSource::Object(ObjectReference::Live(attacker))
        && captured.first() == Some(&TypedValue::Object(ObjectReference::Live(blocker)))
}

pub(super) fn attack_prohibited<'a>(engine: impl Into<RulesQuery<'a>>, object: ObjectId) -> bool {
    let engine = engine.into();
    #[cfg(any(test, feature = "runtime-profiling"))]
    let mut scanned = 0;
    let result = engine.effects().any(|(_, effect)| {
        #[cfg(any(test, feature = "runtime-profiling"))]
        {
            scanned += 1;
        }
        let EffectKind::Query(value) = &effect.kind else {
            return false;
        };
        if value.kind != RuleQueryKind::Restriction {
            return false;
        }
        let applies = match (value.query, effect.captured.as_slice()) {
            // Global restrictions use the ability controller as their capture.
            (CANT_ATTACK, [TypedValue::Player(_)]) => true,
            (
                CANT_ATTACK | super::detain::DETAIN,
                [TypedValue::Object(ObjectReference::Live(subject))],
            ) => *subject == object,
            _ => false,
        };
        applies && engine.duration_active(&effect.duration)
    });
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_captured_rule_query(scanned);
    result
}

#[cfg(test)]
#[path = "rule_query_effect_source_block_tests.rs"]
pub(in crate::game) mod source_block_tests;

#[cfg(test)]
#[path = "attached_ability_wire_tests.rs"]
pub(in crate::game) mod attached_wire_tests;
