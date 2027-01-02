//! Changes that a resolving effect makes to a spell (rules 601.2 and 611.2).
//!
//! One effect record names its changes by the program that declares them. A
//! record either awaits the next spell of one player or is bound to one spell.
//! An awaiting record changes how its player casts a spell that it describes
//! (rules 601.2f-h), and it is bound to the spell that becomes cast (rule
//! 601.2i). The record does not depend on its source. One reading of the
//! announced spell, `cost_spell_filter::announced`, serves both times.
//!
//! The captures of an awaiting record are its player and the position of its
//! `ChangeSpell` operation in the program, and where needed the linked
//! trigger or the ability that offered a cost. A bound record holds its
//! spell and that position. All are public. A granted trigger becomes an
//! ability of the cast spell instead of a bound record. Each reader makes
//! one pass over the effects and, for each record of its kind, one pass
//! over that record's program.
//!
//! The same readers of a payment and of a counter request also read the
//! static rules of permanents, which `standing_spells` owns.

#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AffinityQuality, GRANTED_SPELL_LINK_ROLE, PermanentType,
    ProgramId, StaticGenericCostModification,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    CounterKind, EntryTerm, NextSpell, Operation, ProhibitedPlayers, Register, ResolveInstead,
    SpellAbility, SpellAffinity, SpellChange, SpellFrequency, StandingSpan,
};

use super::cost_spell_filter::{self, AsCast};
use super::in_flight::InFlightSubject;
use super::query::RulesQuery;
use super::{EngineFault, MagicEngine};
use crate::state::{
    CounterKindId, CurrentCharacteristics, Duration, EffectId, EffectKind, EffectState, GameInt,
    MagicEventKind, ManaRequirement, ObjectReference, ObjectRole, RuleQueryEffect, RuleQueryKind,
    RuleTag, RulesSource, StackChoices, TurnIdRef, TypedValue, ZoneChangeBatch, ZoneKind,
};

/// A record that awaits the next spell of its player.
pub(super) const AWAITED_SPELL_CHANGE: RuleTag = RuleTag(601_001);
/// A record that changes one spell.
pub(super) const BOUND_SPELL_CHANGE: RuleTag = RuleTag(601_002);

pub(in crate::game) use vizier_magic_evaluator::payloads::{
    SpellChangeRequested as Requested, SpellChangeSubject as Subject,
};

/// The stack object whose resolution creates the record.
pub(super) struct Origin<'a> {
    pub source: &'a ObjectReference,
    pub controller: PlayerId,
    /// The program that the resolution runs.
    pub program: ProgramId,
    /// The resolving ability, which declares the modes and links a granted
    /// trigger.
    pub ability: Option<&'a AbilityDefinition>,
}

/// The operation that a record names, with the words that its inputs hold.
struct Declared<'a> {
    next: Option<&'a NextSpell>,
    changes: &'a [SpellChange],
    words: Vec<&'a str>,
}

fn declarations<'a>(operations: &'a [Operation], found: &mut Vec<&'a Operation>) {
    for operation in operations {
        // A play permission with an entry term also declares a change.
        if matches!(operation, Operation::ChangeSpell { .. })
            || matches!(operation, Operation::EmitPlayPermission { permission, .. }
                if permission.terms.entry != EntryTerm::None)
        {
            found.push(operation);
        }
        for block in vizier_rules::register_flow::blocks(operation) {
            declarations(block, found);
        }
    }
}

fn word(operations: &[Operation], register: Register) -> Option<&str> {
    operations.iter().find_map(|operation| {
        if let Operation::ConstSubtype { out, value } = operation
            && *out == register
        {
            return Some(value.as_str());
        }
        vizier_rules::register_flow::blocks(operation)
            .into_iter()
            .find_map(|block| word(block, register))
    })
}

fn declared<'a>(query: RulesQuery<'a>, effect: &EffectState) -> Option<Declared<'a>> {
    let [_, TypedValue::Integer(position), ..] = effect.captured.as_slice() else {
        return None;
    };
    let program = query.pack.catalog().program(effect.program)?;
    let mut found = Vec::new();
    declarations(&program.operations, &mut found);
    let declaration = found.get(usize::try_from(position.get()).ok()?).copied()?;
    if let Operation::EmitPlayPermission { permission, .. } = declaration {
        return Some(Declared {
            next: None,
            changes: entry_changes(permission.terms.entry),
            words: Vec::new(),
        });
    }
    let Operation::ChangeSpell {
        inputs,
        next,
        changes,
    } = declaration
    else {
        return None;
    };
    let (_, words, _) = vizier_rules::spell_change_operands(inputs, changes)?;
    let words = words
        .iter()
        .map(|register| word(&program.operations, *register))
        .collect::<Option<Vec<_>>>()?;
    Some(Declared {
        next: next.as_ref(),
        changes,
        words,
    })
}

/// The change that an entry term of a play permission makes to the spell.
const fn entry_changes(entry: EntryTerm) -> &'static [SpellChange] {
    const FINALITY: &[SpellChange] = &[SpellChange::EntersWithCounters {
        kind: CounterKind::Finality,
        count: 1,
    }];
    const ONE: &[SpellChange] = &[SpellChange::EntersWithCounters {
        kind: CounterKind::PlusOnePlusOne,
        count: 1,
    }];
    const TWO: &[SpellChange] = &[SpellChange::EntersWithCounters {
        kind: CounterKind::PlusOnePlusOne,
        count: 2,
    }];
    match entry {
        EntryTerm::None => &[],
        EntryTerm::Finality => FINALITY,
        EntryTerm::PlusOne | EntryTerm::PlusOneCreature => ONE,
        EntryTerm::TwoPlusOne => TWO,
        EntryTerm::Tapped => &[SpellChange::EntersTapped],
    }
}

/// The record that binds the entry term of the permission program to the
/// spell that it allowed.
pub(super) fn bound_permission(
    query: RulesQuery<'_>,
    controller: PlayerId,
    source: ObjectReference,
    program: ProgramId,
    spell: ObjectId,
) -> Result<MagicEventKind, EngineFault> {
    let declared = query
        .pack
        .catalog()
        .program(program)
        .ok_or(EngineFault::ProgramEvaluation)?;
    let mut found = Vec::new();
    declarations(&declared.operations, &mut found);
    let position = found
        .iter()
        .position(|operation| matches!(operation, Operation::EmitPlayPermission { .. }))
        .and_then(|position| i64::try_from(position).ok())
        .ok_or(EngineFault::ProgramEvaluation)?;
    Ok(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: query
            .next_effect_ids(1)?
            .pop()
            .ok_or(EngineFault::EffectIdentity)?,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        source: RulesSource::Object(source),
        controller: Some(controller),
        created_at: query.next_timestamp(),
        duration: until_end_of_turn(query),
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: BOUND_SPELL_CHANGE,
            predicate: None,
            priority: 0,
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(spell)),
            TypedValue::Integer(GameInt::new(position)),
        ],
    })))
}

fn records(query: RulesQuery<'_>, tag: RuleTag) -> impl Iterator<Item = (EffectId, &EffectState)> {
    let address = query.address();
    (!query.magic_state().effects().is_empty())
        .then(move || query.rule_effects(tag))
        .into_iter()
        .flatten()
        .filter(move |(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(rule) if rule.query == tag)
                && effect.game == address.game
                && effect.flow == Some(address.flow)
                && query.duration_active(&effect.duration)
        })
}

fn until_end_of_turn(query: RulesQuery<'_>) -> Duration {
    Duration::UntilEndOfTurn(TurnIdRef {
        game: query.address().game,
        flow: query.active_flow_id(),
        turn: query.active_flow().turn.turn,
    })
}

/// The record that a resolution creates. A change to an object that is not a
/// spell on the stack any more does nothing (rule 608.2b).
pub(super) fn create(
    query: RulesQuery<'_>,
    ids: &mut impl Iterator<Item = EffectId>,
    origin: &Origin<'_>,
    requested: &Requested,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let (tag, subject, duration) = match &requested.subject {
        Subject::Next(player) => {
            let next = requested
                .next
                .as_ref()
                .ok_or(EngineFault::InvalidResolutionEffect)?;
            let duration = match next.standing.map(|standing| standing.span) {
                Some(StandingSpan::ThisTurn) => until_end_of_turn(query),
                Some(StandingSpan::UntilYourNextTurn) => Duration::UntilNextTurn {
                    game: query.address().game,
                    flow: query.active_flow_id(),
                    player: origin.controller,
                    created_during: query.active_flow().turn.turn,
                },
                Some(StandingSpan::Static) => return Err(EngineFault::InvalidResolutionEffect),
                None if next.this_turn => until_end_of_turn(query),
                None => Duration::Permanent,
            };
            (AWAITED_SPELL_CHANGE, TypedValue::Player(*player), duration)
        }
        Subject::Spell(reference) => {
            let ObjectReference::Live(spell) = reference else {
                return Ok(None);
            };
            if query.stack_spell(*spell).is_none() {
                return Ok(None);
            }
            (
                BOUND_SPELL_CHANGE,
                TypedValue::Object(reference.clone()),
                until_end_of_turn(query),
            )
        }
    };
    let (program, position) = declaring_program(query, origin, requested)?;
    let mut captured = vec![subject, TypedValue::Integer(GameInt::new(position))];
    // A cost reduction is of a spell that is not cast yet, and entry counters
    // are of the changed spell itself. A negative number is zero (rule
    // 107.1b).
    if let Some(amount) = requested.amount {
        let reader = if requested.changes.contains(&SpellChange::ReduceGenericRead) {
            AWAITED_SPELL_CHANGE
        } else {
            BOUND_SPELL_CHANGE
        };
        if tag != reader {
            return Err(EngineFault::InvalidResolutionEffect);
        }
        captured.push(TypedValue::Integer(GameInt::new(amount.max(0))));
    }
    if requested.changes == [SpellChange::OfferLifeByManaValue] {
        let ability = origin.ability.ok_or(EngineFault::AbilityDefinition)?;
        captured.push(TypedValue::AbilityDefinition(ability.id));
    }
    if requested.changes.iter().any(SpellChange::grants_trigger) {
        let linked = origin
            .ability
            .and_then(|ability| {
                query
                    .pack
                    .catalog()
                    .linked_ability_with_role(ability.id, GRANTED_SPELL_LINK_ROLE)
            })
            .ok_or(EngineFault::AbilityDefinition)?;
        captured.push(TypedValue::AbilityDefinition(linked));
    }
    Ok(Some(MagicEventKind::EffectCreated(Box::new(EffectState {
        id: ids.next().ok_or(EngineFault::EffectIdentity)?,
        game: query.address().game,
        flow: Some(query.active_flow_id()),
        source: RulesSource::Object(origin.source.clone()),
        controller: Some(origin.controller),
        created_at: query.next_timestamp(),
        duration,
        program,
        kind: EffectKind::Query(RuleQueryEffect {
            kind: RuleQueryKind::Permission,
            query: tag,
            predicate: None,
            priority: 0,
        }),
        captured,
    }))))
}

/// The program that declares the requested operation, the resolution or one
/// selected mode, and the position of the operation in it.
fn declaring_program(
    query: RulesQuery<'_>,
    origin: &Origin<'_>,
    requested: &Requested,
) -> Result<(ProgramId, i64), EngineFault> {
    let modes = origin
        .ability
        .and_then(|ability| ability.mode_choice.as_ref())
        .into_iter()
        .flat_map(|choice| choice.modes.iter().map(|mode| mode.program));
    for id in std::iter::once(origin.program).chain(modes) {
        let Some(program) = query.pack.catalog().program(id) else {
            continue;
        };
        let mut found = Vec::new();
        declarations(&program.operations, &mut found);
        let position = found.iter().position(|operation| {
            matches!(
                operation,
                Operation::ChangeSpell { inputs, next, changes }
                    if *inputs == requested.inputs
                        && *next == requested.next
                        && *changes == requested.changes
                        && vizier_rules::spell_change_operands(inputs, changes).is_some_and(
                            |(_, words, _)| {
                                words
                                    .iter()
                                    .map(|register| word(&program.operations, *register))
                                    .eq(requested.words.iter().map(|word| Some(word.as_str())))
                            },
                        )
            )
        });
        if let Some(position) = position {
            let position =
                i64::try_from(position).map_err(|_| EngineFault::InvalidResolutionEffect)?;
            return Ok((id, position));
        }
    }
    Err(EngineFault::InvalidResolutionEffect)
}

/// One awaiting record and the changes that it holds.
type AwaitedChange<'a> = (EffectId, &'a EffectState, &'a [SpellChange]);

/// The awaiting records of `caster` whose description accepts the spell.
fn awaiting(
    query: RulesQuery<'_>,
    caster: PlayerId,
    accepts: impl Fn(&NextSpell, &[&str]) -> bool,
) -> Result<Vec<AwaitedChange<'_>>, EngineFault> {
    let mut accepted = Vec::new();
    for (id, record) in records(query, AWAITED_SPELL_CHANGE) {
        let Some(TypedValue::Player(player)) = record.captured.first() else {
            continue;
        };
        let declared = declared(query, record).ok_or(EngineFault::ProgramEvaluation)?;
        let next = declared.next.ok_or(EngineFault::ProgramEvaluation)?;
        // A record for the next spell is of one player. A rule about each
        // spell names its players from the player that the record holds.
        let binds = next
            .standing
            .map_or(*player == caster, |standing| match standing.players {
                ProhibitedPlayers::EachPlayer => true,
                ProhibitedPlayers::Controller => *player == caster,
                ProhibitedPlayers::Opponents => query.players_are_opponents(*player, caster),
                ProhibitedPlayers::EnchantedPlayer
                | ProhibitedPlayers::DefendingPlayer
                | ProhibitedPlayers::NotActive => false,
            });
        if binds && accepts(next, &declared.words) {
            accepted.push((id, record, declared.changes));
        }
    }
    Ok(accepted)
}

/// Whether the description of an awaiting record accepts the spell which
/// `caster` casts. A rule about each spell can name the zone of the cast.
fn accepts(
    query: RulesQuery<'_>,
    caster: PlayerId,
    (spell, object): (&AsCast<'_>, ObjectId),
    next: &NextSpell,
    words: &[&str],
) -> bool {
    next.standing
        .and_then(|standing| standing.origin)
        .or(next.origin)
        .is_none_or(|origin| super::standing_spells::cast_from(query, caster, object, origin))
        && next
            .predicate
            .as_ref()
            .is_none_or(|predicate| cost_spell_filter::describes(spell, object, predicate, words))
}

/// The verified offer names the next spell without a filter. Several such
/// records offer the same price and all bind on the first cast, so the
/// election only needs one stable ability ID (rule 118.9a).
pub(super) fn life_offer(query: RulesQuery<'_>, caster: PlayerId) -> Option<AbilityDefId> {
    records(query, AWAITED_SPELL_CHANGE)
        .filter_map(|(_, record)| {
            let [
                TypedValue::Player(player),
                _,
                TypedValue::AbilityDefinition(id),
            ] = record.captured.as_slice()
            else {
                return None;
            };
            if *player != caster
                || declared(query, record)?.changes != [SpellChange::OfferLifeByManaValue]
            {
                return None;
            }
            let ability = query.pack.catalog().ability(*id)?;
            (ability.programs.resolution == Some(record.program)
                || ability.mode_choice.as_ref().is_some_and(|choice| {
                    choice
                        .modes
                        .iter()
                        .any(|mode| mode.program == record.program)
                }))
            .then_some(*id)
        })
        .min()
}

/// Whether an awaiting record lets `caster` cast the described spell as
/// though it had flash (rule 601.3b). Casting the spell takes the record.
pub(super) fn awaited_flash(
    query: RulesQuery<'_>,
    caster: PlayerId,
    object: ObjectId,
    spell: &AsCast<'_>,
) -> bool {
    records(query, AWAITED_SPELL_CHANGE).next().is_some()
        && awaiting(query, caster, |next, words| {
            accepts(query, caster, (spell, object), next, words)
        })
        .is_ok_and(|records| {
            records
                .iter()
                .any(|(_, _, changes)| changes.contains(&SpellChange::AsThoughFlash))
        })
}

/// The awaiting records of `caster` that accept the spell being cast.
fn awaiting_cast<'a>(
    engine: &'a MagicEngine,
    subject: InFlightSubject,
    object: ObjectId,
    characteristics: &CurrentCharacteristics,
    caster: PlayerId,
    choices: &StackChoices,
) -> Result<Vec<AwaitedChange<'a>>, EngineFault> {
    if engine.state.effects().is_empty() {
        return Ok(Vec::new());
    }
    let query = engine.rules_query();
    if records(query, AWAITED_SPELL_CHANGE).next().is_none() {
        return Ok(Vec::new());
    }
    let face = cost_spell_filter::chosen_face(engine, subject, object);
    let spell =
        cost_spell_filter::announced(query, object, face, characteristics, &choices.variables)
            .ok_or(EngineFault::Characteristics)?;
    awaiting(query, caster, |next, words| {
        accepts(query, caster, (&spell, object), next, words)
    })
}

/// Whether an awaiting record or a static rule gives the spell that `player`
/// is casting an ability which applies to its payment (rules 702.51, 702.66
/// and 702.126).
pub(super) fn grants_while_cast(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    ability: &SpellAbility,
) -> bool {
    let InFlightSubject::Cast(object) = subject else {
        return false;
    };
    let query = engine.rules_query();
    if !crate::state::verifying_memos() && query.has_observer_free_battlefield() {
        return false;
    }
    let granted = SpellChange::GrantAbility(ability.clone());
    let live = engine.live_static_restrictions().unwrap_or_default();
    let standing = if live.is_empty() {
        Vec::new()
    } else {
        super::standing_spells::rules(query, &live, player, |change| *change == granted)
    };
    if standing.is_empty() && records(query, AWAITED_SPELL_CHANGE).next().is_none() {
        return false;
    }
    let Ok(characteristics) = engine.current_characteristics(object) else {
        return false;
    };
    let choices =
        super::cost_increase_targeting::subject_target_choices(engine.in_flight.as_ref(), subject)
            .cloned()
            .unwrap_or_default();
    let face = cost_spell_filter::chosen_face(engine, subject, object);
    let Some(spell) =
        cost_spell_filter::announced(query, object, face, &characteristics, &choices.variables)
    else {
        return false;
    };
    !super::standing_spells::changes_to(query, &standing, player, object, &spell, |change| {
        *change == granted
    })
    .is_empty()
        || awaiting(query, player, |next, words| {
            accepts(query, player, (&spell, object), next, words)
        })
        .is_ok_and(|records| {
            records
                .iter()
                .any(|(_, _, changes)| changes.contains(&granted))
        })
}

fn affinity_quality(affinity: &SpellAffinity) -> Option<AffinityQuality> {
    match affinity {
        SpellAffinity::PermanentType(bit) => PermanentType::ALL
            .into_iter()
            .find(|kind| kind.runtime_bit() == *bit)
            .map(AffinityQuality::PermanentType),
        SpellAffinity::Subtype(name) => Some(AffinityQuality::Subtype(name.clone())),
        SpellAffinity::Tokens => Some(AffinityQuality::Tokens),
    }
}

/// The change that one awaited change makes to the cost of `object` (rule
/// 601.2f). A change that does not alter the total is `Some(None)`; `None`
/// refuses the cost.
#[expect(
    clippy::option_option,
    reason = "the outer option refuses the cost and the inner one changes nothing"
)]
pub(super) fn cost_change(
    engine: &MagicEngine,
    object: ObjectId,
    caster: PlayerId,
    record: Option<&EffectState>,
    change: &SpellChange,
) -> Option<Option<StaticGenericCostModification>> {
    let reduction = match change {
        SpellChange::IncreaseGeneric(amount) => {
            return Some(Some(StaticGenericCostModification::Increase(*amount)));
        }
        SpellChange::ReduceGeneric(amount) => *amount,
        SpellChange::ReduceGenericRead => {
            let [_, _, TypedValue::Integer(amount)] = record?.captured.as_slice() else {
                return None;
            };
            u32::try_from(amount.get()).ok()?
        }
        SpellChange::GrantAbility(ability) => match ability {
            // Each artifact or other permanent of the quality (rule 702.41a).
            SpellAbility::Affinity(affinity) => {
                engine.affinity_permanent_count(object, caster, &affinity_quality(affinity)?)?
            }
            // Each opponent (rule 702.125a).
            SpellAbility::Undaunted => engine.opponent_count(caster)?,
            // These apply to the payment or to the cast spell.
            SpellAbility::Convoke
            | SpellAbility::Improvise
            | SpellAbility::Delve
            | SpellAbility::Cascade
            | SpellAbility::Storm
            | SpellAbility::Replicate
            | SpellAbility::Prowl(_)
            | SpellAbility::Freerunning(_)
            | SpellAbility::Emerge
            | SpellAbility::Demonstrate
            | SpellAbility::Ripple
            | SpellAbility::Rebound
            | SpellAbility::Casualty(_) => 0,
        },
        SpellChange::CantBeCountered
        | SpellChange::CantBeCounteredBySpells { .. }
        | SpellChange::EntersWithCounters { .. }
        | SpellChange::EntersWithCountersRead { .. }
        | SpellChange::AsThoughFlash
        | SpellChange::OfferLifeByManaValue
        | SpellChange::EntersTapped
        // `keyword_cost::modifications` reads how the spell is cast.
        | SpellChange::KeywordCost { .. }
        | SpellChange::ResolvesInstead(_) => 0,
    };
    Some(
        (reduction > 0).then_some(StaticGenericCostModification::Reduce {
            amount: reduction,
            minimum_total_mana: 0,
        }),
    )
}

/// The cost changes that awaiting records make to the spell that `caster`
/// is casting. `None` refuses the cost.
pub(super) fn cost_modifications(
    engine: &MagicEngine,
    subject: InFlightSubject,
    characteristics: &CurrentCharacteristics,
    caster: Option<PlayerId>,
    choices: &StackChoices,
    matched: &mut Vec<(RulesSource, StaticGenericCostModification)>,
) -> Option<()> {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return Some(());
    };
    let Some(caster) = caster else {
        return Some(());
    };
    standing_cost_modifications(
        engine,
        subject,
        object,
        characteristics,
        caster,
        choices,
        matched,
    )?;
    super::play_grant_cost::modifications(engine, object, caster, matched)?;
    let accepted = awaiting_cast(engine, subject, object, characteristics, caster, choices).ok()?;
    for (_, record, changes) in accepted {
        for change in changes {
            if let Some(modification) = cost_change(engine, object, caster, Some(record), change)? {
                matched.push((RulesSource::Rule(AWAITED_SPELL_CHANGE), modification));
            }
        }
    }
    Some(())
}

/// The reductions that the static spell rules give the spell that `caster` is
/// casting: each instance of affinity and of undaunted counts by itself
/// (rules 702.41b and 702.125c).
fn standing_cost_modifications(
    engine: &MagicEngine,
    subject: InFlightSubject,
    object: ObjectId,
    characteristics: &CurrentCharacteristics,
    caster: PlayerId,
    choices: &StackChoices,
    matched: &mut Vec<(RulesSource, StaticGenericCostModification)>,
) -> Option<()> {
    if !engine.pack.has_standing_spell_rules() {
        return Some(());
    }
    let query = engine.rules_query();
    if !crate::state::verifying_memos() && query.has_observer_free_battlefield() {
        return Some(());
    }
    let live = engine.live_static_restrictions().unwrap_or_default();
    let standing = super::standing_spells::rules(query, &live, caster, reduces_cost);
    if standing.is_empty() {
        return Some(());
    }
    let face = cost_spell_filter::chosen_face(engine, subject, object);
    let spell =
        cost_spell_filter::announced(query, object, face, characteristics, &choices.variables)?;
    let changes =
        super::standing_spells::changes_to(query, &standing, caster, object, &spell, reduces_cost);
    super::keyword_cost::modifications(engine, object, caster, choices, &changes, matched);
    for change in &changes {
        if let Some(modification) = cost_change(engine, object, caster, None, change)? {
            matched.push((RulesSource::Rule(AWAITED_SPELL_CHANGE), modification));
        }
    }
    Some(())
}

/// Whether a granted ability of a spell lowers its cost.
fn reduces_cost(change: &SpellChange) -> bool {
    matches!(
        change,
        SpellChange::GrantAbility(SpellAbility::Affinity(_) | SpellAbility::Undaunted)
            | SpellChange::KeywordCost { .. }
    )
}

/// The cost of casting `object` face down (rule 702.37c), with the changes
/// that permanents and the awaiting records of `caster` make to it. A
/// face-down spell has none of the card's characteristics (rule 708.4).
pub(super) fn face_down_requirements(
    engine: &MagicEngine,
    caster: PlayerId,
    object: ObjectId,
) -> Option<Vec<ManaRequirement>> {
    let mut requirements = super::morph::cast_requirements();
    let query = engine.rules_query();
    let spell = cost_spell_filter::face_down_spell(query);
    let live = engine.live_static_restrictions().unwrap_or_default();
    let standing = super::standing_spells::rules(query, &live, caster, reduces_cost);
    // A standing rule is no record: none of its changes reads one.
    let mut changes: Vec<(Option<&EffectState>, SpellChange)> =
        super::standing_spells::changes_to(query, &standing, caster, object, &spell, reduces_cost)
            .into_iter()
            .map(|change| (None, change))
            .collect();
    if records(query, AWAITED_SPELL_CHANGE).next().is_some() {
        let accepted = awaiting(query, caster, |next, words| {
            accepts(query, caster, (&spell, object), next, words)
        })
        .ok()?;
        for (_, record, awaited) in accepted {
            changes.extend(awaited.iter().map(|change| (Some(record), change.clone())));
        }
    }
    let mut modifications = Vec::new();
    for (record, change) in changes {
        modifications.extend(cost_change(engine, object, caster, record, &change)?);
    }
    let (mut reductions, mut floor) = (0_u32, 0);
    for modification in modifications {
        match modification {
            StaticGenericCostModification::Increase(amount) => {
                requirements.push(ManaRequirement::Generic(GameInt::new(i64::from(amount))));
            }
            StaticGenericCostModification::Reduce {
                amount,
                minimum_total_mana,
            } => {
                reductions = reductions.checked_add(amount)?;
                floor = floor.max(minimum_total_mana);
            }
            // Neither changes what a face-down spell costs.
            StaticGenericCostModification::IncreaseColored { .. }
            | StaticGenericCostModification::LoyaltyCounters(_) => return None,
        }
    }
    let mut permanent = super::face_down_cost::Reductions {
        generic: reductions,
        colored: Vec::new(),
    };
    super::face_down_cost::apply(
        engine,
        caster,
        object,
        &spell,
        &mut requirements,
        &mut permanent,
    )?;
    super::cost_colored::apply(&mut requirements, &permanent.colored);
    super::cost_increase::reduce_generic_cost(&mut requirements, permanent.generic, floor)?;
    Some(requirements)
}

/// Whether a zone change can cast a spell that a record awaits or that a
/// static rule gives a trigger.
pub(super) fn awaits_cast(query: RulesQuery<'_>, batch: &ZoneChangeBatch) -> bool {
    (records(query, AWAITED_SPELL_CHANGE).next().is_some() || query.pack.links_spell_triggers())
        && batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .any(|successor| matches!(successor.object.role, crate::state::ObjectRole::Spell(_)))
}

/// Binds every awaiting record that accepts the spell that became cast. A
/// copy is not cast, so it does not reach this function (rule 707.10). The
/// result names one triggered ability for each granted instance, of a record
/// or of a static rule, which the caller collects for this cast (rules
/// 702.40b and 702.85c).
pub(super) fn bind(
    query: RulesQuery<'_>,
    spell: &ObjectReference,
    caster: PlayerId,
    changes: &mut Vec<MagicEventKind>,
) -> Result<Vec<AbilityDefId>, EngineFault> {
    let ObjectReference::Live(object) = spell else {
        return Ok(Vec::new());
    };
    let mut granted = if query.pack.links_spell_triggers() {
        super::standing_spells::cast_triggers(query, caster, *object)?
    } else {
        Vec::new()
    };
    if records(query, AWAITED_SPELL_CHANGE).next().is_none() {
        return Ok(granted);
    }
    let characteristics = query
        .current_characteristics(*object)
        .map_err(|_| EngineFault::Characteristics)?;
    let announced =
        cost_spell_filter::announced(query, *object, None, &characteristics, &BTreeMap::new())
            .ok_or(EngineFault::Characteristics)?;
    let accepted = awaiting(query, caster, |next, words| {
        accepts(query, caster, (&announced, *object), next, words)
    })?;
    for (id, record, declared_changes) in accepted {
        // A rule about each spell stays for the next one. It gives this cast
        // the trigger that it links.
        if declared(query, record)
            .and_then(|declared| declared.next)
            .is_some_and(|next| next.standing.is_some())
        {
            if let [_, _, TypedValue::AbilityDefinition(ability)] = record.captured.as_slice() {
                granted.push(*ability);
            }
            continue;
        }
        // The offering ability identifies a cost only during announcement.
        // Once cast, the record binds as usual, including on a normal cast.
        let mut captured = record.captured.as_slice();
        if declared_changes == [SpellChange::OfferLifeByManaValue] {
            let [_, _, TypedValue::AbilityDefinition(_)] = captured else {
                return Err(EngineFault::InvalidResolutionEffect);
            };
            captured = &captured[..2];
        }
        match captured {
            [_, _, TypedValue::AbilityDefinition(ability)] => {
                changes.push(super::schedule::consume_next_spell_grant(
                    record,
                    spell.clone(),
                    *ability,
                ));
                granted.push(*ability);
            }
            [_, position] | [_, position, TypedValue::Integer(_)] => {
                let mut after = record.clone();
                after.duration = until_end_of_turn(query);
                after.kind = EffectKind::Query(RuleQueryEffect {
                    kind: RuleQueryKind::Permission,
                    query: BOUND_SPELL_CHANGE,
                    predicate: None,
                    priority: 0,
                });
                after.captured = vec![TypedValue::Object(spell.clone()), position.clone()];
                changes.push(MagicEventKind::EffectChanged {
                    effect: id,
                    before: Box::new(record.clone()),
                    after: Box::new(after),
                });
            }
            _ => return Err(EngineFault::InvalidResolutionEffect),
        }
    }
    Ok(granted)
}

/// The records that are bound to `spell`.
fn bound_to(query: RulesQuery<'_>, spell: ObjectId) -> impl Iterator<Item = &EffectState> {
    records(query, BOUND_SPELL_CHANGE)
        .map(|(_, record)| record)
        .filter(move |record| {
            matches!(
                record.captured.first(),
                Some(TypedValue::Object(ObjectReference::Live(bound))) if *bound == spell
            )
        })
}

/// The changes that bound records make to `spell`.
fn changes_to(query: RulesQuery<'_>, spell: ObjectId) -> Result<Vec<&SpellChange>, EngineFault> {
    let mut changes = Vec::new();
    for record in bound_to(query, spell) {
        changes.extend(
            declared(query, record)
                .ok_or(EngineFault::ProgramEvaluation)?
                .changes,
        );
    }
    Ok(changes)
}

/// The linked ability of a rebound that an effect gave to this spell after it
/// was cast. More instances are redundant (rule 702.88c).
pub(super) fn bound_rebound(
    query: RulesQuery<'_>,
    spell: ObjectId,
) -> Result<Option<AbilityDefId>, EngineFault> {
    let granted = SpellChange::GrantAbility(SpellAbility::Rebound);
    for (_, record) in records(query, BOUND_SPELL_CHANGE) {
        let [
            TypedValue::Object(reference),
            _,
            TypedValue::AbilityDefinition(ability),
        ] = record.captured.as_slice()
        else {
            continue;
        };
        // The record of a spell that has left the stack names it as it last
        // existed.
        let named = match reference {
            ObjectReference::Live(object) => *object == spell,
            ObjectReference::LastKnown(id) => query
                .last_known(*id)
                .is_some_and(|known| known.object.id == spell),
        };
        if !named {
            continue;
        }
        if declared(query, record)
            .ok_or(EngineFault::ProgramEvaluation)?
            .changes
            .contains(&granted)
        {
            return Ok(Some(*ability));
        }
    }
    Ok(None)
}

/// Where this spell goes as it resolves instead of its owner's graveyard, and
/// the source of the record that says so. One pass over the bound records.
pub(super) fn resolves_instead(
    query: RulesQuery<'_>,
    spell: ObjectId,
) -> Result<Option<(ResolveInstead, &RulesSource)>, EngineFault> {
    for (_, record) in records(query, BOUND_SPELL_CHANGE) {
        if !matches!(
            record.captured.first(),
            Some(TypedValue::Object(ObjectReference::Live(bound))) if *bound == spell
        ) {
            continue;
        }
        let found = declared(query, record)
            .ok_or(EngineFault::AbilityProgram)?
            .changes
            .iter()
            .find_map(|change| {
                if let SpellChange::ResolvesInstead(instead) = change {
                    Some(*instead)
                } else {
                    None
                }
            });
        if let Some(instead) = found {
            return Ok(Some((instead, &record.source)));
        }
    }
    Ok(None)
}

pub(super) fn cant_be_countered(
    query: RulesQuery<'_>,
    spell: ObjectId,
    countering_spell: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    Ok(
        changes_to(query, spell)?.contains(&&SpellChange::CantBeCountered)
            || ruled(query, spell, |change| {
                *change == SpellChange::CantBeCountered
            })?
            || timed_uncounterable(query, spell, countering_spell)?,
    )
}

/// Whether a rule that a resolution states for a time says that the spell
/// can't be countered. It binds each described spell of its players, also one
/// that was cast before the rule began (rule 611.2c). A copy that is not cast
/// is not a spell that its controller cast (rule 707.10).
fn timed_uncounterable(
    query: RulesQuery<'_>,
    spell: ObjectId,
    countering_spell: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    if records(query, AWAITED_SPELL_CHANGE).next().is_none() {
        return Ok(false);
    }
    let Some(value) = query.object(spell) else {
        return Ok(false);
    };
    let ObjectRole::Spell(state) = &value.role else {
        return Ok(false);
    };
    let copy = state.cast_from.region == query.location(ZoneKind::Stack, None).region;
    let caster = state.controller;
    let characteristics = query
        .current_characteristics(spell)
        .map_err(|_| EngineFault::Characteristics)?;
    let announced =
        cost_spell_filter::announced(query, spell, None, &characteristics, &BTreeMap::new())
            .ok_or(EngineFault::Characteristics)?;
    let active = awaiting(query, caster, |next, words| {
        next.standing
            .is_some_and(|standing| !copy || standing.frequency == SpellFrequency::EveryControlled)
            && accepts(query, caster, (&announced, spell), next, words)
    })?;
    let mut blocked = 0;
    for (_, _, changes) in active {
        if changes.contains(&SpellChange::CantBeCountered) {
            return Ok(true);
        }
        if let [SpellChange::CantBeCounteredBySpells { colors }] = changes {
            blocked |= *colors;
        }
    }
    // Read the colors of the spell attempting the counter now. Neither
    // the source of an ability nor the top object by itself is that spell.
    let Some(source) = countering_spell.filter(|_| blocked != 0) else {
        return Ok(false);
    };
    if query.stack_spell(source).is_none() {
        return Ok(false);
    }
    let actual = query
        .current_characteristics_shared(source)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(actual.colors.bits() & blocked != 0)
}

/// Whether an effect or a static rule makes `change` to the spell.
pub(in crate::game) fn spell_has_change(
    query: RulesQuery<'_>,
    spell: ObjectId,
    change: &SpellChange,
) -> Result<bool, EngineFault> {
    Ok(changes_to(query, spell)?.contains(&change)
        || ruled(query, spell, |candidate| candidate == change)?
        || awaited_at_cast(query, spell, change)?)
}

/// Whether a record that awaited `spell` makes `change` to it, while the
/// triggers of its cast are collected and `bind` has not committed yet.
fn awaited_at_cast(
    query: RulesQuery<'_>,
    spell: ObjectId,
    change: &SpellChange,
) -> Result<bool, EngineFault> {
    if query.cast_spell() != Some(spell) || records(query, AWAITED_SPELL_CHANGE).next().is_none() {
        return Ok(false);
    }
    let Some(ObjectRole::Spell(state)) = query.object(spell).map(|object| &object.role) else {
        return Ok(false);
    };
    let caster = state.controller;
    let characteristics = query
        .current_characteristics(spell)
        .map_err(|_| EngineFault::Characteristics)?;
    let announced =
        cost_spell_filter::announced(query, spell, None, &characteristics, &BTreeMap::new())
            .ok_or(EngineFault::Characteristics)?;
    Ok(awaiting(query, caster, |next, words| {
        accepts(query, caster, (&announced, spell), next, words)
    })?
    .iter()
    .any(|(_, _, changes)| changes.contains(change)))
}

/// Whether a static rule makes `change` to the spell. A copy that is not cast
/// is not a spell that its controller cast (rule 707.10).
pub(in crate::game) fn ruled(
    query: RulesQuery<'_>,
    spell: ObjectId,
    wanted: impl Fn(&SpellChange) -> bool + Copy,
) -> Result<bool, EngineFault> {
    let live_restrictions = query.live_static_restrictions()?;
    if live_restrictions.is_empty() {
        return Ok(false);
    }
    let Some(value) = query.object(spell) else {
        return Ok(false);
    };
    let ObjectRole::Spell(state) = &value.role else {
        return Ok(false);
    };
    if state.cast_from.region == query.location(ZoneKind::Stack, None).region {
        return Ok(false);
    }
    let caster = state.controller;
    let live = super::standing_spells::rules(query, &live_restrictions, caster, wanted);
    if live.is_empty() {
        return Ok(false);
    }
    let characteristics = query
        .current_characteristics(spell)
        .map_err(|_| EngineFault::Characteristics)?;
    let announced =
        cost_spell_filter::announced(query, spell, None, &characteristics, &BTreeMap::new())
            .ok_or(EngineFault::Characteristics)?;
    Ok(
        !super::standing_spells::changes_to(query, &live, caster, spell, &announced, wanted)
            .is_empty(),
    )
}

/// Whether the permanent which `spell` becomes enters tapped (rule 614.1d).
pub(super) fn enters_tapped(query: RulesQuery<'_>, spell: ObjectId) -> Result<bool, EngineFault> {
    Ok(changes_to(query, spell)?
        .into_iter()
        .any(|change| *change == SpellChange::EntersTapped))
}

/// The counters that the permanent which `spell` becomes enters with, in
/// addition to its others (rule 614.1c).
pub(super) fn add_entry_counters(
    query: RulesQuery<'_>,
    spell: ObjectId,
    counters: &mut BTreeMap<CounterKindId, GameInt>,
) -> Result<(), EngineFault> {
    for record in bound_to(query, spell) {
        let changes = declared(query, record)
            .ok_or(EngineFault::ProgramEvaluation)?
            .changes;
        for change in changes {
            let (kind, count) = if let SpellChange::EntersWithCounters { kind, count } = change {
                (kind, i64::from(*count))
            } else if let SpellChange::EntersWithCountersRead { kind } = change {
                let Some(TypedValue::Integer(amount)) = record.captured.get(2) else {
                    return Err(EngineFault::ProgramEvaluation);
                };
                (kind, amount.get())
            } else {
                continue;
            };
            // A counter bag holds no entry of zero counters.
            if count == 0 {
                continue;
            }
            let total = counters
                .entry(super::counter_kind::kind_id(*kind))
                .or_insert(GameInt::ZERO);
            *total = total
                .checked_add(GameInt::new(count))
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(())
}
