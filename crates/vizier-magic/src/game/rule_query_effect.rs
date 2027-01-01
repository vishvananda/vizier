//! Construction and lookup of captured-subject rule-query effects.

use super::query::RulesQuery;

use super::{EngineFault, evaluator::ProgramEffect, resolve::SpellResolutionPlan};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RuleQueryEffect, RuleQueryKind, RuleTag, RulesSource, TypedValue,
};
use vizier_content_magic::{ProgramId, StaticRestriction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::CapturedRuleKind;

pub(super) const CANT_BLOCK: RuleTag = RuleTag(54);
pub(super) const CANT_BLOCK_SOURCE: RuleTag = RuleTag(68);
pub(super) const CONTROL_BLOCKERS: RuleTag = RuleTag(57);
/// The same choice for the creatures of the player's opponents only.
pub(super) const CONTROL_OPPOSING_BLOCKERS: RuleTag = RuleTag(509_001);
pub(super) const CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT: RuleTag =
    crate::state::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT;
pub(super) const EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING: RuleTag =
    crate::state::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING;
pub(super) use crate::state::{
    EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING, EXILE_DYING_CREATURES,
    EXILE_DYING_OPPOSING_CREATURES, EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD,
};
pub(super) const EXILE_CONTROLLED_UNTIL_END_STEP: RuleTag = RuleTag(70_594);
pub(super) const CANT_ATTACK: RuleTag = RuleTag(58);
pub(super) const ASSIGNS_NO_COMBAT_DAMAGE: RuleTag = RuleTag(510_001);
/// Player-scoped spell timing permission through the recorded EOT duration.
pub(super) const CAST_SPELLS_AS_THOUGH_FLASH: RuleTag = RuleTag(701_990);
/// Provisional tags; recipient and artifact versions must be allocated together.
pub(super) const PLAYER_LIFE_TOTAL_LOCKED: RuleTag = RuleTag(104_003);
pub(super) const PLAYER_PROTECTION_FROM_EVERYTHING: RuleTag = RuleTag(702_016);

pub(in crate::game) use vizier_magic_evaluator::payloads::RuleQuerySubject as Subject;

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
        CapturedRuleKind::Goad | CapturedRuleKind::LastingGoad => {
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
            // A resolving spell names itself: the creatures that it dealt
            // damage to are exiled instead of dying (rule 614.6).
            let resolving_source = request.rule
                == CapturedRuleKind::ExileDamagedBySourceInsteadOfDying
                && object == request.source
                && resolving_spell(engine, object);
            if !resolving_source && !live_permanent(engine, object) {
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
        CapturedRuleKind::ExileDyingCreatures | CapturedRuleKind::ExileDyingOpposingCreatures => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (
                RuleQueryKind::Restriction,
                if request.rule == CapturedRuleKind::ExileDyingCreatures {
                    EXILE_DYING_CREATURES
                } else {
                    EXILE_DYING_OPPOSING_CREATURES
                },
            )
        }
        CapturedRuleKind::ExileControlledPermanentsUntilEndStep => {
            if !matches!(&request.subject, Subject::Player(player) if *player == request.controller)
                || !matches!(request.duration, vizier_rules::DurationKind::UntilEndOfTurn)
            {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (RuleQueryKind::Restriction, EXILE_CONTROLLED_UNTIL_END_STEP)
        }
        CapturedRuleKind::ExileOwnedCardsInsteadOfGraveyard => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (
                RuleQueryKind::Restriction,
                EXILE_OWNED_CARDS_INSTEAD_OF_GRAVEYARD,
            )
        }
        CapturedRuleKind::ExilePermanentsDamagedBySourceInsteadOfDying => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            if !(object == request.source && resolving_spell(engine, object)) {
                return Ok(None);
            }
            (
                RuleQueryKind::Restriction,
                EXILE_DAMAGED_PERMANENTS_INSTEAD_OF_DYING,
            )
        }
        CapturedRuleKind::MustBeBlockedIfAble | CapturedRuleKind::MustBeBlockedByAllAble => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            // A creature that left the battlefield is a new object (400.7).
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Requirement,
                if request.rule == CapturedRuleKind::MustBeBlockedIfAble {
                    super::forced_blocking::BLOCKED_IF_ABLE_REQUIREMENT
                } else {
                    super::forced_blocking::ALL_ABLE_BLOCK_REQUIREMENT
                },
            )
        }
        CapturedRuleKind::BlockIfAble => {
            let Subject::Object(object) = &request.subject else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            // A creature that left the battlefield is a new object (400.7).
            if !live_permanent(engine, object) {
                return Ok(None);
            }
            (
                RuleQueryKind::Requirement,
                super::forced_blocking::BLOCK_IF_ABLE_REQUIREMENT,
            )
        }
        CapturedRuleKind::ControlBlockers => (RuleQueryKind::Permission, CONTROL_BLOCKERS),
        CapturedRuleKind::ControlOpposingBlockers => {
            (RuleQueryKind::Permission, CONTROL_OPPOSING_BLOCKERS)
        }
        CapturedRuleKind::CastSpellsAsThoughFlash => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (RuleQueryKind::Permission, CAST_SPELLS_AS_THOUGH_FLASH)
        }
        CapturedRuleKind::PlaneswalkByDieIsChaos | CapturedRuleKind::BlankPlanarRollsAreChaos => {
            if !matches!(&request.subject, Subject::Player(_)) {
                return Err(EngineFault::InvalidResolutionEffect);
            }
            (
                RuleQueryKind::Restriction,
                if request.rule == CapturedRuleKind::PlaneswalkByDieIsChaos {
                    crate::state::PLANESWALK_BY_DIE_IS_CHAOS
                } else {
                    crate::state::BLANK_PLANAR_ROLLS_ARE_CHAOS
                },
            )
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
    Ok(Some(effect(engine, request, kind, query)))
}

/// A token that this plan creates must attack that player this turn. It is
/// not a permanent yet, so nothing is asked of it here.
pub(super) fn entering_attack_requirement(
    engine: RulesQuery<'_>,
    request: QueryEffectRequest<'_>,
) -> MagicEventKind {
    effect(
        engine,
        request,
        RuleQueryKind::Requirement,
        super::attack_requirement::ATTACK_IF_ABLE,
    )
}

fn effect(
    engine: RulesQuery<'_>,
    request: QueryEffectRequest<'_>,
    kind: RuleQueryKind,
    query: RuleTag,
) -> MagicEventKind {
    let captured = match request.subject {
        Subject::Player(player) => vec![TypedValue::Player(player)],
        Subject::Object(object) => vec![TypedValue::Object(object)],
        Subject::DirectedAttack(object, player) => {
            vec![TypedValue::Object(object), TypedValue::Player(player)]
        }
    };
    MagicEventKind::EffectCreated(Box::new(EffectState {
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
            super::effect_creation::query_duration(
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
    }))
}

/// Whether this player has an active, well-formed spell-only Flash permission.
pub(super) fn cast_spells_as_flash(engine: &crate::game::MagicEngine, player: PlayerId) -> bool {
    let query = engine.rules_query();
    if !query.has_effects() {
        return false;
    }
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
#[inline]
pub(super) fn player_has_rule(query: RulesQuery<'_>, player: PlayerId, tag: RuleTag) -> bool {
    if !query.has_effects() {
        return false;
    }
    player_has_rule_slow(query, player, tag)
}

#[cold]
#[inline(never)]
fn player_has_rule_slow(query: RulesQuery<'_>, player: PlayerId, tag: RuleTag) -> bool {
    query.effects().any(|(_, effect)| {
        let EffectKind::Query(rule) = &effect.kind else { return false; };
        rule.kind == RuleQueryKind::Restriction && rule.query == tag
            && rule.predicate.is_none() && rule.priority == 0
            && matches!(effect.captured.as_slice(), [TypedValue::Player(subject)] if *subject == player)
            && query.duration_active(&effect.duration)
    })
}

/// The player other than `defender` who declares the blocks of `defender`,
/// when an effect moved that choice. The most recent effect that covers the
/// creatures of `defender` wins. An effect of a player who left the game
/// covers nothing (rule 800.4a).
pub(super) fn blocker_controller<'a>(
    engine: impl Into<RulesQuery<'a>>,
    defender: PlayerId,
) -> Option<PlayerId> {
    let engine = engine.into();
    if !engine.has_effects() {
        return attacking_player_chooses(engine);
    }
    engine
        .effects()
        .filter_map(|(_, effect)| {
            let EffectKind::Query(value) = &effect.kind else {
                return None;
            };
            if value.kind != RuleQueryKind::Permission
                || (value.query != CONTROL_BLOCKERS && value.query != CONTROL_OPPOSING_BLOCKERS)
                || !engine.duration_active(&effect.duration)
            {
                return None;
            }
            let Some(TypedValue::Player(player)) = effect.captured.first() else {
                return None;
            };
            (engine.participating_players().contains(player)
                && (value.query == CONTROL_BLOCKERS || *player != defender))
                .then_some(*player)
        })
        .last()
        .or_else(|| attacking_player_chooses(engine))
}

/// The player who declares the blocks of `defender` (rule 509.1).
pub(super) fn block_declarer<'a>(
    engine: impl Into<RulesQuery<'a>>,
    defender: PlayerId,
) -> PlayerId {
    blocker_controller(engine, defender).unwrap_or(defender)
}

/// The active player, when a static rule gives the choice of blocks to the
/// attacking player. A rule that cannot be read gives no one the choice.
fn attacking_player_chooses(engine: RulesQuery<'_>) -> Option<PlayerId> {
    let live = engine.live_static_restrictions().ok()?;
    live.iter()
        .any(|rule| rule.restriction == StaticRestriction::AttackingPlayerChoosesBlocks)
        .then(|| engine.active_flow().turn.player.id())
}

fn resolving_spell(engine: RulesQuery<'_>, object: &ObjectReference) -> bool {
    let ObjectReference::Live(spell) = object else {
        return false;
    };
    engine.object(*spell).is_some_and(|state| {
        state.game == engine.address().game && matches!(state.role, ObjectRole::Spell(_))
    })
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
    if engine.magic_state().effects().is_empty() {
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_captured_rule_query(0);
        return false;
    }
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
    let result = super::live_rules::binds(engine, object, vizier_rules::LiveRule::CantAttack)
        || engine.effects().any(|(_, effect)| {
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
