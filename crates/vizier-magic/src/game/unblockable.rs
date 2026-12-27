use super::evaluator::{PredicateInput, predicate_holds};
use super::query::RulesQuery;
use vizier_content_magic::{
    BlockOperand, ProgramId, StaticOperation, StaticRestriction, decode_static_operation,
};
use vizier_core::{ObjectId, PlayerId};

use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, RuleQueryEffect,
    RuleQueryKind, RuleTag, RulesSource, TurnIdRef, TypedValue,
};

pub(super) const CANT_BE_BLOCKED: RuleTag = RuleTag(41);
/// Its own tag: it shared 58 with "can't attack" and with "damage to this
/// can't be prevented", so each of the three read as the others.
pub(super) const CANT_BE_BLOCKED_BY_WALLS: RuleTag = RuleTag(60);
pub(super) const CAN_ATTACK_AS_THOUGH_NO_DEFENDER: RuleTag = RuleTag(56);
/// A block prohibition over described blockers. The effect's program is the
/// contribution that holds the filter.
pub(super) const CANT_BE_BLOCKED_BY_DESCRIBED: RuleTag = RuleTag(120_007);
/// A restriction of one object for a duration (rule 611.2a). The effect's
/// program is the contribution that states the restriction.
pub(super) const TIMED_OBJECT_RULE: RuleTag = RuleTag(611_003);
/// "Creatures that match block this creature this turn if able", on the
/// captured attacker (rule 509.1c).
pub(super) const TIMED_BLOCK_REQUIREMENT: RuleTag = RuleTag(120_008);

pub(super) fn effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        (RuleQueryKind::Restriction, CANT_BE_BLOCKED),
    )
}

fn targeted_restriction_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
    (kind, query): (RuleQueryKind, RuleTag),
) -> MagicEventKind {
    let engine = engine.into();
    MagicEventKind::EffectCreated(Box::new(EffectState {
        id: effect_id,
        game: engine.address().game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Object(source_object.clone()),
        controller: Some(controller),
        created_at: engine.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: engine.address().game,
            flow: engine.active_flow_id(),
            turn: engine.active_flow().turn.turn,
        }),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind,
            query,
            predicate: None,
            priority: 0,
        }),
        captured: vec![TypedValue::Object(ObjectReference::Live(target))],
    }))
}

pub(super) fn cant_be_blocked<'a>(engine: impl Into<RulesQuery<'a>>, attacker: ObjectId) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CANT_BE_BLOCKED, attacker)
}

pub(super) fn cant_be_blocked_by_walls_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        (RuleQueryKind::Restriction, CANT_BE_BLOCKED_BY_WALLS),
    )
}

pub(super) fn cant_be_blocked_by_walls<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CANT_BE_BLOCKED_BY_WALLS, attacker)
}

pub(super) fn defender_exception_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    program: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        program,
        target,
        (RuleQueryKind::Restriction, CAN_ATTACK_AS_THOUGH_NO_DEFENDER),
    )
}

pub(super) fn can_attack_as_though_no_defender<'a>(
    engine: impl Into<RulesQuery<'a>>,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    super::rule_query_effect::restricts_object(engine, CAN_ATTACK_AS_THOUGH_NO_DEFENDER, attacker)
}

pub(super) fn described_blockers_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    contribution: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        contribution,
        target,
        (RuleQueryKind::Restriction, CANT_BE_BLOCKED_BY_DESCRIBED),
    )
}

pub(super) fn timed_rule_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    contribution: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        contribution,
        target,
        (RuleQueryKind::Restriction, TIMED_OBJECT_RULE),
    )
}

pub(super) fn timed_block_requirement_effect<'a>(
    engine: impl Into<RulesQuery<'a>>,
    effect_id: EffectId,
    source_object: &ObjectReference,
    controller: PlayerId,
    contribution: ProgramId,
    target: ObjectId,
) -> MagicEventKind {
    targeted_restriction_effect(
        engine,
        effect_id,
        source_object,
        controller,
        contribution,
        target,
        (RuleQueryKind::Requirement, TIMED_BLOCK_REQUIREMENT),
    )
}

/// The restrictions that resolved effects put on `object` now. One pass over
/// the live effects; each timed rule decodes its own small program.
pub(super) fn timed_object_rules<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
) -> Vec<StaticRestriction> {
    let engine = engine.into();
    if !engine.has_effects() {
        return Vec::new();
    }
    engine
        .effects()
        .filter(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(value)
                if value.kind == RuleQueryKind::Restriction && value.query == TIMED_OBJECT_RULE)
                && effect.captured.first()
                    == Some(&TypedValue::Object(ObjectReference::Live(object)))
                && engine.duration_active(&effect.duration)
        })
        .filter_map(|(_, effect)| {
            let program = engine.pack.catalog().program(effect.program)?;
            vizier_content_magic::decode_timed_object_rule(program).map(|(_, rule)| rule)
        })
        .collect()
}

/// Whether an active prohibition on `attacker` covers this blocker (rule
/// 509.1b). The blocker's characteristics are read now. Each effect visits
/// each atom of its filter once, and the catalog bounds the atoms.
pub(super) fn described_blockers_prohibit<'a>(
    engine: impl Into<RulesQuery<'a>>,
    blocker: ObjectId,
    attacker: ObjectId,
) -> bool {
    let engine = engine.into();
    if !engine.has_effects() {
        return false;
    }
    engine.effects().any(|(_, effect)| {
        matches!(&effect.kind, EffectKind::Query(value)
            if value.kind == RuleQueryKind::Restriction
                && value.query == CANT_BE_BLOCKED_BY_DESCRIBED)
            && effect.captured.first() == Some(&TypedValue::Object(ObjectReference::Live(attacker)))
            && engine.duration_active(&effect.duration)
            && covers(engine, effect.program, blocker)
    })
}

/// A contribution that cannot be read forbids the block.
fn covers(engine: RulesQuery<'_>, contribution: ProgramId, blocker: ObjectId) -> bool {
    let operation = engine
        .pack
        .catalog()
        .program(contribution)
        .and_then(|program| decode_static_operation(program).ok());
    let Some(StaticOperation::CantBeBlockedByObjects {
        blockers, words, ..
    }) = operation
    else {
        return true;
    };
    !allows_blocker(engine, &blockers, &words, blocker)
}

/// Whether `blocker` does not satisfy the predicate of a block prohibition
/// (rule 509.1b). A predicate that cannot be read forbids the block.
pub(super) fn allows_blocker(
    engine: RulesQuery<'_>,
    blockers: &vizier_rules::ObjectPredicate,
    words: &[String],
    blocker: ObjectId,
) -> bool {
    let inputs = words
        .iter()
        .map(|word| PredicateInput::SubtypeName(word))
        .collect::<Vec<_>>();
    satisfies_none(engine, blockers, &inputs, blocker)
}

/// [`allows_blocker`] for a rule of a static ability, whose inputs the
/// source of the rule gave. The tested object is the other side of the pair
/// from the one that the rule binds.
pub(super) fn allows_other(
    engine: RulesQuery<'_>,
    predicate: &vizier_rules::ObjectPredicate,
    operands: &[BlockOperand],
    other: ObjectId,
) -> bool {
    let inputs = operands
        .iter()
        .map(|operand| match operand {
            BlockOperand::Word(word) => PredicateInput::SubtypeName(word),
            BlockOperand::Player(player) => PredicateInput::Player(*player),
            BlockOperand::Number(number) => PredicateInput::Int(*number),
        })
        .collect::<Vec<_>>();
    satisfies_none(engine, predicate, &inputs, other)
}

fn satisfies_none(
    engine: RulesQuery<'_>,
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[PredicateInput<'_>],
    object: ObjectId,
) -> bool {
    !predicate_holds(
        &engine,
        &ObjectReference::Live(object),
        predicate,
        inputs,
        &[],
    )
    .unwrap_or(true)
}
