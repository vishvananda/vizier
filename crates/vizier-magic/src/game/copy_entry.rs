use vizier_content_magic::{AbilityDefId, EntryCopyChanges, EntryCopyZone, EntryInput};
use vizier_core::{ObjectId, PlayerId};

use super::command::faulted;
use super::condition_program::holds_for_entry;
use super::evaluator::{PredicateInput, predicate_holds};
use super::in_flight::InFlightAction;
use super::token_creation::copy_characteristics;
use super::{
    EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome, PendingObjectChoiceDecision, Target,
};
use crate::cardpack::CopyEntryRule;
use crate::state::{
    CopiableValues, CopyState, ObjectReference, ObjectRole, RegionPlacement, ZoneChangeRequest,
    ZoneKind, derive_copiable_values,
};

struct CopyProgress {
    controller: PlayerId,
    copy: Option<CopyState>,
    next: Option<Vec<ObjectId>>,
    /// The next choice is the host of an Aura copy, which cannot be declined.
    host_pending: bool,
    /// The chosen host of an Aura copy.
    host: Option<ObjectId>,
}

fn abilities(
    engine: &MagicEngine,
    object: ObjectId,
) -> Option<std::borrow::Cow<'_, [AbilityDefId]>> {
    crate::state::characteristics::copiable_ability_ids(
        engine.state.objects().get(object)?,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .ok()
}

pub(super) fn applies(engine: &MagicEngine, stack_object: ObjectId) -> bool {
    let Some(printed) = abilities(engine, stack_object) else {
        return false;
    };
    let copies = |ids: &[AbilityDefId]| {
        ids.iter()
            .any(|&ability| engine.pack.copy_entry(ability).is_some())
    };
    if !copies(&printed) {
        return false;
    }
    let Some(ObjectRole::Spell(spell)) = engine
        .state
        .objects()
        .get(stack_object)
        .map(|object| &object.role)
    else {
        return true;
    };
    // A permanent that would have no ability does not copy (rule 614.12). A
    // failed preview leaves the question to the entry, which reports it.
    engine
        .rules_query()
        .entering_abilities(stack_object, spell.controller, None, None, printed)
        .map_or(true, |kept| copies(&kept))
}

/// The next copy effect that `entrant` can apply, with its pool.
fn options(
    engine: &MagicEngine,
    controller: PlayerId,
    entrant: ObjectId,
    ids: &[AbilityDefId],
    used: &[AbilityDefId],
) -> Result<Option<(AbilityDefId, CopyEntryRule, Vec<ObjectId>)>, EngineFault> {
    for &ability in ids.iter().filter(|ability| !used.contains(ability)) {
        let Some(rule) = engine.pack.copy_entry(ability) else {
            continue;
        };
        // The condition is asked before the permanent enters (rule 614.12).
        if let Some(program) = rule.condition
            && !holds_for_entry(engine.rules_query(), program, entrant, controller)?
        {
            continue;
        }
        if let Some(candidates) = candidates(engine, controller, &rule)
            && !candidates.is_empty()
        {
            return Ok(Some((ability, rule, candidates)));
        }
    }
    Ok(None)
}

/// The objects of the pool that match its predicate. One visit of each
/// object in the pool's zone.
fn candidates(
    engine: &MagicEngine,
    controller: PlayerId,
    rule: &CopyEntryRule,
) -> Option<Vec<ObjectId>> {
    let query = engine.rules_query();
    let inputs = rule
        .pool
        .inputs
        .iter()
        .map(|input| match input {
            EntryInput::Controller => PredicateInput::Player(controller),
            EntryInput::Subtype(name) => PredicateInput::SubtypeName(name),
        })
        .collect::<Vec<_>>();
    let zones = match rule.pool.zone {
        EntryCopyZone::Battlefield => vec![engine.location(ZoneKind::Battlefield, None)],
        EntryCopyZone::Graveyards => query
            .participating_players_iter()
            .map(|player| engine.location(ZoneKind::Graveyard, Some(player)))
            .collect(),
        EntryCopyZone::ControllerGraveyard => {
            vec![engine.location(ZoneKind::Graveyard, Some(controller))]
        }
    };
    let battlefield = rule.pool.zone == EntryCopyZone::Battlefield;
    let mut result = Vec::new();
    for zone in zones {
        for &object in engine.objects_in(zone) {
            if battlefield
                && !engine.state.objects().get(object).is_some_and(|state| {
                    matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                })
            {
                continue;
            }
            if let Some(predicate) = &rule.pool.predicate
                && !predicate_holds(
                    &query,
                    &ObjectReference::Live(object),
                    predicate,
                    &inputs,
                    &[],
                )
                .ok()?
            {
                continue;
            }
            result.push(object);
        }
    }
    result.sort_unstable();
    Some(result)
}

pub(super) fn values(engine: &MagicEngine, object: ObjectId) -> Option<CopiableValues> {
    derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        object,
    )
    .ok()
}

fn replacement_values(
    engine: &MagicEngine,
    rule: &CopyEntryRule,
    prospective: &CopiableValues,
    source: ObjectId,
) -> Option<CopiableValues> {
    let mut copied = crate::state::values_to_copy(
        engine.state.objects().get(source)?,
        engine.pack.catalog(),
        &engine.characteristic_rules,
    )
    .ok()?;
    if !rule.copy_colors {
        copied.colors = prospective.colors;
    }
    if let Some(definition) = rule.exceptions {
        let catalog = engine.pack.catalog();
        copy_characteristics::apply_changes(
            &mut copied,
            catalog.token(definition)?,
            catalog,
            &engine.characteristic_rules,
        )
        .ok()?;
    }
    if let Some(retained_ability) = rule.retained_ability {
        // The added ability may already be present as a separate occurrence.
        copied.abilities.push(retained_ability);
        copied.abilities.sort_by_key(|ability| ability.index());
    }
    Some(copied)
}

#[expect(
    clippy::large_enum_variant,
    reason = "one short-lived value for each entrant"
)]
pub(super) enum EntrantCopy {
    Pending(Vec<ObjectId>),
    /// `answered` counts the leading answers that belong to this entrant.
    Ready {
        copy: Option<CopyState>,
        answered: usize,
    },
}

/// The first copy effect of `entrant`, if it made `copy` from `source`, with
/// the program of its replacement. A chain of copy effects has no changes:
/// `changes_a_chain` refuses one.
pub(super) fn applied_rule(
    engine: &MagicEngine,
    entrant: ObjectId,
    controller: PlayerId,
    original: &CopiableValues,
    source: ObjectId,
    copy: &CopyState,
) -> Result<Option<(CopyEntryRule, vizier_content_magic::ProgramId)>, EngineFault> {
    for &ability in &original.abilities {
        let Some(rule) = engine.pack.copy_entry(ability) else {
            continue;
        };
        if !replacement_values(engine, &rule, original, source).is_some_and(|values| {
            super::entry_characteristics::holds_values(engine, &values, &copy.copiable)
        }) {
            continue;
        }
        if let Some(program) = rule.condition
            && !holds_for_entry(engine.rules_query(), program, entrant, controller)?
        {
            continue;
        }
        let program = engine
            .pack
            .catalog()
            .ability(ability)
            .and_then(|ability| ability.programs.replacement)
            .ok_or(EngineFault::AbilityDefinition)?;
        return Ok(Some((rule, program)));
    }
    Ok(None)
}

/// The changes of an entry copy are read from the first copy effect alone, so
/// a second effect beside one with changes has no admitted result.
fn changes_a_chain(engine: &MagicEngine, used: &[AbilityDefId], next: &CopyEntryRule) -> bool {
    let changes = |rule: &CopyEntryRule| rule.changes != EntryCopyChanges::default();
    !used.is_empty()
        && (changes(next)
            || used
                .iter()
                .filter_map(|&ability| engine.pack.copy_entry(ability))
                .any(|rule| changes(&rule)))
}

/// The players and permanents that an Aura copy can be attached to as its
/// spell resolves (CR 303.4f), or `None` when the arrival needs no host.
fn aura_hosts(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    copy: &CopyState,
) -> Result<Option<Vec<Target>>, EngineFault> {
    if !is_aura(engine, copy)
        || super::aura_resolution::attachment_target(engine, stack_object)?.is_some()
    {
        return Ok(None);
    }
    let request = ZoneChangeRequest::move_to(
        stack_object,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        super::actions::permanent(controller, engine.state.next_timestamp, false),
    )
    .with_copy_state(copy.clone());
    super::aura_entry::hosts(engine, &request)
}

/// The hosts of an Aura copy that can enchant a player. The entry asks for
/// one of these; an object choice asks for the host of another Aura copy.
pub(super) fn player_hosts(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    copy: &CopyState,
) -> Result<Option<Vec<Target>>, EngineFault> {
    Ok(
        aura_hosts(engine, stack_object, controller, copy)?
            .filter(|hosts| objects(hosts).is_none()),
    )
}

/// The hosts as permanents, or `None` when one of them is a player.
fn objects(hosts: &[Target]) -> Option<Vec<ObjectId>> {
    hosts
        .iter()
        .map(|host| match host {
            Target::Object(object) => Some(*object),
            Target::Player(_) => None,
        })
        .collect()
}

pub(super) fn is_aura(engine: &MagicEngine, copy: &CopyState) -> bool {
    engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Aura")
        .is_some_and(|aura| copy.copiable.type_line.subtypes.contains(&aura))
}

/// The objects that a land of these abilities can be played as a copy of.
pub(super) fn land_candidates(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    abilities: &[AbilityDefId],
) -> Result<Option<Vec<ObjectId>>, EngineFault> {
    Ok(options(engine, player, object, abilities, &[])?.map(|(_, _, candidates)| candidates))
}

/// The copy state of a land that is played as a copy of `source`. A copied
/// land with a copy effect of its own is refused: the play asks once.
pub(super) fn land_copy(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
    abilities: &[AbilityDefId],
    source: ObjectId,
) -> Result<CopyState, EngineFault> {
    let Some((ability, rule, candidates)) = options(engine, player, object, abilities, &[])? else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if candidates.binary_search(&source).is_err() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let original = values(engine, object).ok_or(EngineFault::Characteristics)?;
    let copiable =
        replacement_values(engine, &rule, &original, source).ok_or(EngineFault::Characteristics)?;
    if options(engine, player, object, &copiable.abilities, &[ability])?.is_some() {
        return Err(EngineFault::UnsupportedSpellProgram);
    }
    Ok(CopyState {
        established_at: engine.state.next_timestamp,
        copiable,
        copied_from: ObjectReference::Live(source),
        creator: super::object_provenance::creator_of_copy(engine, &ObjectReference::Live(source)),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    })
}

/// The host that these answers chose for an Aura copy.
pub(super) fn chosen_host(
    engine: &MagicEngine,
    stack_object: ObjectId,
    history: &[ObjectId],
) -> Option<ObjectId> {
    prepare(engine, stack_object, history)?.host
}

/// Read one entrant's answers before it enters. Each accepted or declined
/// effect is used once, including effects acquired from a chosen copy. The
/// answers that follow belong to the next entrant.
pub(super) fn prepare_entrant(
    engine: &MagicEngine,
    controller: PlayerId,
    entrant: ObjectId,
    original: &CopyState,
    answers: &[Option<ObjectId>],
) -> Result<EntrantCopy, EngineFault> {
    let invalid = EngineFault::InvalidInFlightChoices;
    if answers.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(invalid);
    }
    let mut used = Vec::new();
    let mut replacement = None::<CopyState>;
    loop {
        let prospective = replacement.as_ref().unwrap_or(original);
        let Some((ability, rule, candidates)) = options(
            engine,
            controller,
            entrant,
            &prospective.copiable.abilities,
            &used,
        )?
        else {
            return Ok(EntrantCopy::Ready {
                copy: replacement,
                answered: used.len(),
            });
        };
        if changes_a_chain(engine, &used, &rule) {
            return Err(EngineFault::UnsupportedSpellProgram);
        }
        let Some(&answer) = answers.get(used.len()) else {
            return Ok(EntrantCopy::Pending(candidates));
        };
        if let Some(source) = answer {
            if candidates.binary_search(&source).is_err() {
                return Err(invalid);
            }
            let copiable = replacement_values(engine, &rule, &prospective.copiable, source)
                .ok_or(EngineFault::Characteristics)?;
            replacement = Some(CopyState {
                established_at: original.established_at,
                copiable,
                copied_from: ObjectReference::Live(source),
                creator: super::object_provenance::creator_of_copy(
                    engine,
                    &ObjectReference::Live(source),
                ),
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            });
        }
        used.push(ability);
    }
}

/// Replay each announced copy using the characteristics the permanent would
/// have at that point. A newly acquired replacement can apply at the same
/// entry event, but an effect that already applied cannot repeat (CR 614.5).
fn prepare(
    engine: &MagicEngine,
    stack_object: ObjectId,
    history: &[ObjectId],
) -> Option<CopyProgress> {
    let ObjectRole::Spell(spell) = &engine.state.objects().get(stack_object)?.role else {
        return None;
    };
    if !applies(engine, stack_object)
        || history.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return None;
    }
    let mut prospective = values(engine, stack_object)?;
    let mut used = Vec::with_capacity(history.len());
    let mut copied_from = None;
    let mut host = None;
    for (index, &source) in history.iter().enumerate() {
        let Some((ability, rule, candidates)) = options(
            engine,
            spell.controller,
            stack_object,
            &prospective.abilities,
            &used,
        )
        .ok()?
        else {
            // Only the host of an Aura copy follows the last copy.
            if index + 1 != history.len() {
                return None;
            }
            host = Some(source);
            break;
        };
        if !candidates.contains(&source) || changes_a_chain(engine, &used, &rule) {
            return None;
        }
        let copied = replacement_values(engine, &rule, &prospective, source)?;
        used.push(ability);
        prospective = copied;
        copied_from = Some(source);
    }
    let mut next = options(
        engine,
        spell.controller,
        stack_object,
        &prospective.abilities,
        &used,
    )
    .ok()?
    .map(|(_, _, candidates)| candidates);
    let copy = copied_from.map(|source| CopyState {
        established_at: engine.state.next_timestamp,
        copiable: prospective,
        copied_from: ObjectReference::Live(source),
        creator: super::object_provenance::creator_of_copy(engine, &ObjectReference::Live(source)),
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    });
    let mut host_pending = false;
    if next.is_none()
        && let Some(copy) = &copy
        && let Some(hosts) = aura_hosts(engine, stack_object, spell.controller, copy).ok()?
        && let Some(hosts) = objects(&hosts)
    {
        match host {
            Some(host) if hosts.contains(&host) => {}
            Some(_) => return None,
            // With no legal host the card does not enter (CR 303.4g).
            None if hosts.is_empty() => {}
            None => {
                host_pending = true;
                next = Some(hosts);
            }
        }
    } else if host.is_some() {
        return None;
    }
    Some(CopyProgress {
        controller: spell.controller,
        copy,
        next,
        host_pending,
        host,
    })
}

pub(super) fn current_candidates(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> Option<Vec<ObjectId>> {
    prepare(engine, stack_object, chosen)?.next
}

pub(super) fn resolve_spell(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    controller: PlayerId,
) -> MagicOutcome {
    let Some(progress) = prepare(engine, stack_object, &[]) else {
        return faulted(EngineFault::ProgramEvaluation);
    };
    if controller != progress.controller {
        return faulted(EngineFault::ProgramEvaluation);
    }
    if let Some(candidates) = progress.next {
        engine.suspend_spell_resolution_for_object_choice(
            meta,
            stack_object,
            controller,
            candidates,
        )
    } else {
        finish(engine, meta, stack_object, progress, Vec::new())
    }
}

pub(super) fn finish_suspended(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    selected: Option<ObjectId>,
    history: &[ObjectId],
    continued: &mut InFlightAction,
) -> MagicOutcome {
    if selected.is_none()
        && prepare(engine, stack_object, history).is_some_and(|progress| progress.host_pending)
    {
        return super::command::rejected(super::CommandRejection::IllegalObjectDecision);
    }
    let mut history = history.to_vec();
    history.extend(selected);
    let Some(progress) = prepare(engine, stack_object, &history) else {
        return faulted(EngineFault::InvalidInFlightChoices);
    };
    let controller = progress.controller;
    if selected.is_some()
        && let Some(candidates) = progress.next
    {
        if let Err(error) = continued.continue_spell_resolution_object_choice(
            stack_object,
            controller,
            candidates.clone(),
            history,
        ) {
            return faulted(error);
        }
        return MagicOutcome::SuspendedObjectChoice(PendingObjectChoiceDecision {
            id: continued.decision,
            player: controller,
            authority: engine
                .decision_authority(controller)
                .expect("validated controller"),
            source: stack_object,
            expected_revision: continued.decision_revision,
            candidates,
        });
    }
    finish(engine, meta, stack_object, progress, history)
}

fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: ObjectId,
    progress: CopyProgress,
    mut history: Vec<ObjectId>,
) -> MagicOutcome {
    if history.is_empty() {
        return engine.finish_permanent_spell(meta, stack_object, progress.controller, Vec::new());
    }
    if history.len() == 1 {
        history.clear();
    }
    super::entry_values::start(
        engine,
        meta,
        stack_object,
        progress.controller,
        progress.copy,
        Vec::new(),
        history,
    )
}

pub(super) fn prepared_copy(
    engine: &MagicEngine,
    stack_object: ObjectId,
    controller: PlayerId,
    history: &[ObjectId],
) -> Option<CopyState> {
    let progress = prepare(engine, stack_object, history)?;
    progress.copy.filter(|_| progress.controller == controller)
}
