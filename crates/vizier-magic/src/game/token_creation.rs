#[path = "token_copy_base_stats.rs"]
mod copy_base_stats;
#[path = "token_copy_characteristics.rs"]
pub(in crate::game) mod copy_characteristics;
#[path = "token_embalm.rs"]
mod embalm;
#[path = "token_creation_hooks.rs"]
mod hooks;

use vizier_content_magic::{FaceDefId, TokenDefId};
use vizier_core::{ObjectId, PlayerId};

use super::core_action_plan::{CoreActionSink, CoreActionSource};
use super::counted_replacement::{Batch, CountRules};
use super::evaluator::{ProgramEffect, TokenAttack};
use super::{EngineFault, MagicEngine};
use crate::state::{
    CardLikeRepresentation, CardSubstrate, CopiableValues, CopyState, CounterBag, FaceOrientation,
    FaceState, MagicEventKind, ObjectProvenance, ObjectReference, ObjectRole, ObjectState,
    RegionPlacement, Representation, TargetRef, ZoneKind,
};

#[derive(Clone)]
struct CopyEntry {
    copy: CopyState,
    counters: CounterBag,
    back_up: bool,
}

#[cfg(any(test, feature = "performance-harness"))]
pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_after(engine, source, controller, definition, count, &[])
}

/// Reserve identities already allocated by earlier effects in this transaction.
pub(super) fn plan_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_batch(
        engine,
        source,
        controller,
        definition,
        count,
        pending,
        (None, None, None),
    )
}

/// Tokens that enter with counters of the instruction that creates them
/// (rule 122.6a), as copies of `copied` when it is given. The work is linear
/// in the number of tokens.
pub(super) fn plan_with_entry_counters(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    (definition, controller, count): (TokenDefId, PlayerId, u16),
    copied: Option<&ObjectReference>,
    (counter, amount): (i64, i64),
) -> Result<(), EngineFault> {
    let kind = super::counter_kind_from_runtime_tag(counter)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    plan_with_counters(
        engine,
        source,
        sink,
        (definition, controller, count),
        copied,
        (kind, amount),
    )
}

pub(super) fn plan_with_counters(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    (definition, controller, count): (TokenDefId, PlayerId, u16),
    copied: Option<&ObjectReference>,
    (kind, amount): (crate::state::CounterKindId, i64),
) -> Result<(), EngineFault> {
    let added = (amount > 0).then(|| (kind, crate::state::GameInt::from(amount)));
    let mut events = match copied {
        Some(copied) => plan_copy_count_after(
            engine,
            &source.source,
            controller,
            definition,
            (copied, count, None),
            (sink.mutations, added),
        )?,
        None => plan_batch(
            engine,
            &source.source,
            controller,
            definition,
            count,
            sink.mutations,
            (None, added, None),
        )?,
    };
    sink.mutations.append(&mut events);
    Ok(())
}

/// Rule 607.2d binds the choice to this object. An ability without
/// the linked choice creates nothing. The activation's controller still
/// creates the tokens when the source leaves or changes control (113.7a).
pub(super) fn plan_chosen_subtype(
    engine: &MagicEngine,
    source: &CoreActionSource<'_>,
    sink: &mut CoreActionSink<'_>,
    object: &ObjectReference,
    (controller, count): (PlayerId, u16),
    (colors, size): (vizier_content_magic::ColorSet, Option<i64>),
) -> Result<(), EngineFault> {
    let Some(subtype) = super::entry_values::creature_type::recorded(engine.rules_query(), object)
    else {
        return Ok(());
    };
    let index = engine
        .pack
        .creature_types
        .iter()
        .position(|kind| *kind == subtype)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let definition = *source
        .token_definitions
        .get(index)
        .ok_or(EngineFault::AbilityDefinition)?;
    let size = size.map(|x| crate::state::CreationSize { x, toughness: None });
    let mut events = plan_batch(
        engine,
        &source.source,
        controller,
        definition,
        count,
        sink.mutations,
        (None, None, Some((Some(colors), size))),
    )?;
    sink.mutations.append(&mut events);
    Ok(())
}

/// Counters that the instruction puts on each token as it enters.
type Added = Option<(crate::state::CounterKindId, crate::state::GameInt)>;

/// Signed copiable power and toughness supplied by a creation.
type CopySize = Option<(i64, i64)>;

/// The colors and the numbers that the instruction gives its tokens (rule
/// 111.3).
type Given = Option<(
    Option<vizier_content_magic::ColorSet>,
    Option<crate::state::CreationSize>,
)>;

/// A planned token takes the values of its instruction before a rule reads
/// it: without its size it has no characteristics yet.
fn give(event: &mut MagicEventKind, given: Given) {
    if let Some((given_colors, given_size)) = given
        && let MagicEventKind::ObjectCreated { object, .. } = event
        && let Representation::CardLike(card) = &mut object.representation
        && let CardSubstrate::Token {
            creation_colors,
            creation_x,
            ..
        } = &mut card.substrate
    {
        *creation_colors = given_colors;
        *creation_x = given_size.map(Box::new);
    }
}

fn add_counters(
    counters: &mut CounterBag,
    kind: crate::state::CounterKindId,
    amount: crate::state::GameInt,
) -> Result<(), EngineFault> {
    let before = counters.get(&kind).copied();
    let total = match before {
        Some(before) => before
            .checked_add(amount)
            .map_err(|_| EngineFault::InvalidResolutionEffect)?,
        None => amount,
    };
    counters.insert(kind, total);
    Ok(())
}

/// One creation of tokens, as the count rules replace it (rules 111.2 and
/// 614.1a). The rules are asked once for the creation, not once for a token.
fn plan_batch(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    pending: &[MagicEventKind],
    (entry, added, given): (Option<&CopyEntry>, Added, Given),
) -> Result<Vec<MagicEventKind>, EngineFault> {
    // No token is created under the control of a player who has left (rule
    // 800.4b): a creation of a waiting block can name one.
    if !engine.rules_query().player_is_playing(controller) {
        return Ok(Vec::new());
    }
    let asked = Batch {
        definition,
        count: i64::from(count),
        copy: entry.is_some(),
        host: None,
        asked: true,
    };
    let mut reserved = pending
        .iter()
        .filter(|event| matches!(event, MagicEventKind::ObjectCreated { .. }))
        .count();
    let mut planned = Vec::new();
    // The values of the instruction describe its own token only. Its counters
    // also go on a token that is created in place of that one, but on no
    // token that a replacement adds to the creation (rule 614.1a).
    let is_printed =
        |batch: &Batch| batch.definition == definition && batch.copy == entry.is_some();
    for batch in replaced_batches(engine, source, controller, asked, (entry, given), pending)? {
        let replacement = batch
            .host
            .map(|host| replacement_entry(engine, controller, host))
            .transpose()?;
        let copy = replacement.as_ref().or(entry.filter(|_| batch.copy));
        let events = create_batch(
            engine,
            source,
            controller,
            batch,
            (
                copy,
                added.filter(|_| batch.asked),
                given.filter(|_| batch.host.is_none() && is_printed(&batch)),
            ),
            reserved,
        )?;
        if let Some(entry) = copy
            && let Some(MagicEventKind::ObjectCreated { object, .. }) = events.first()
            && lacks_host(
                engine,
                &entry.copy.copiable,
                pending,
                events.first(),
                object.id,
            )?
        {
            continue;
        }
        reserved = reserved
            .checked_add(events.len())
            .ok_or(EngineFault::Arena)?;
        planned.extend(events);
    }
    Ok(planned)
}

fn replaced_batches(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    asked: Batch,
    (entry, given): (Option<&CopyEntry>, Given),
    pending: &[MagicEventKind],
) -> Result<Vec<Batch>, EngineFault> {
    if !engine.pack.has_count_rules() || asked.count == 0 {
        return Ok(vec![asked]);
    }
    let query = engine.rules_query();
    let mut rules = CountRules::gather(query)?;
    if rules.is_empty() {
        return Ok(vec![asked]);
    }
    let models = if engine.pack.runtime_index.has_first_token_rules() {
        rules.order_tokens(engine, controller, pending)?
    } else {
        Vec::new()
    };
    rules.tokens(query, controller, asked, &models, |batch, read| {
        let replacement = batch
            .host
            .map(|host| replacement_entry(engine, controller, host))
            .transpose()?;
        let first = engine
            .state
            .objects()
            .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
            .map_err(|_| EngineFault::Arena)?[0];
        let mut created = create_token(
            engine,
            first,
            source,
            controller,
            batch.definition,
            replacement.as_ref().or(entry.filter(|_| batch.copy)),
            &CounterBag::new(),
        );
        give(
            &mut created,
            given.filter(|_| batch.host.is_none() && batch.definition == asked.definition),
        );
        let MagicEventKind::ObjectCreated { object, .. } = created else {
            return Err(EngineFault::Arena);
        };
        query.with_prospective_created_permanent(&object, read)
    })
}

fn create_batch(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    batch: Batch,
    (entry, added, given): (Option<&CopyEntry>, Added, Given),
    reserved: usize,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let definition = batch.definition;
    let count = u16::try_from(batch.count).map_err(|_| EngineFault::Arena)?;
    let token = engine
        .pack
        .catalog()
        .token(definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    // A token's own "enters with" abilities apply as it enters (rules
    // 122.6a and 614.12). A copy takes those of its copiable values.
    let mut own_counters = match entry {
        Some(_) => CounterBag::new(),
        None if token.abilities.is_empty() || count == 0 => CounterBag::new(),
        None => {
            let entering = engine
                .state
                .objects()
                .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
                .map_err(|_| EngineFault::Arena)?;
            engine.rules_query().entry_counters_for_abilities(
                &token.abilities,
                None,
                None,
                controller,
                entering.first().copied(),
            )?
        }
    };
    // A planeswalker enters with its starting loyalty (306.5b). A copy has
    // that of its copiable values.
    if entry.is_none()
        && let Some(loyalty) =
            super::planeswalker_loyalty::starting_loyalty(token.loyalty.as_ref())?
    {
        own_counters.insert(crate::state::LOYALTY_COUNTER, loyalty);
    }
    // The counters of the instruction join those of a copy.
    let mut counted = entry.cloned();
    if let Some((kind, amount)) = added {
        match &mut counted {
            Some(copy) => add_counters(&mut copy.counters, kind, amount)?,
            None => add_counters(&mut own_counters, kind, amount)?,
        }
    }
    let entry = counted.as_ref();
    let mut batch = vizier_engine::creation_batch::plan(
        &hooks::Hooks {
            engine,
            source,
            controller,
            definition,
            entry,
            own_counters: &own_counters,
        },
        reserved,
        usize::from(count),
    )?;
    for event in &mut batch {
        give(event, given);
    }
    engine.rules_query().add_gained_entry_counters(&mut batch)?;
    // Every token of one batch has the same values and controller, so the
    // first one answers for all (rule 614.12).
    if let Some(MagicEventKind::ObjectCreated { object, .. }) = batch.first()
        && token_enters_tapped(engine, object, &token.abilities)?
    {
        enter_tapped(&mut batch)?;
    }
    Ok(batch)
}

/// Whether a planned object is a token of this definition.
pub(super) fn of_definition(object: &ObjectState, definition: TokenDefId) -> bool {
    matches!(
        object.representation.card_like().map(|card| &card.substrate),
        Some(CardSubstrate::Token { definition: found, .. }) if *found == definition
    )
}

/// Whether a planned token enters tapped: by its own entry abilities or by a
/// rule that changes how permanents enter (rules 111.1 and 614.1d). A copy has
/// the abilities of its copiable values, not those of its definition.
fn token_enters_tapped(
    engine: &MagicEngine,
    object: &ObjectState,
    definition: &[vizier_content_magic::AbilityDefId],
) -> Result<bool, EngineFault> {
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let abilities = object
        .representation
        .card_like()
        .and_then(|card| card.copy.as_deref())
        .map_or(definition, |copy| &copy.copiable.abilities);
    let controller = permanent.base_controller;
    let query = engine.rules_query();
    Ok(query
        .entry_tap_by_rule(
            controller,
            super::entry_restriction::Entrant::Created(object),
        )?
        .apply(query.entry_abilities_enter_tapped(object.id, abilities, controller)?))
}

/// Plan each token effect against the allocations already proposed in this batch.
pub(super) fn plan_effect(
    engine: &MagicEngine,
    source: &ObjectReference,
    effect: &ProgramEffect,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    match effect {
        ProgramEffect::JobSelect {
            definition,
            controller,
        }
        | ProgramEffect::TokenCreationWithSourceAttachment {
            definition,
            controller,
        } => super::living_weapon::plan(engine, source, *controller, *definition, pending),
        ProgramEffect::TokenCreationAttached {
            definition,
            controller,
            target,
        } => super::token_creation_attachment::plan(
            engine,
            source,
            *definition,
            *controller,
            target,
            pending,
        ),

        ProgramEffect::CreateToken {
            definition,
            creation_colors,
            creation_x,
            creation_toughness,
            controller,
            count,
            tapped,
            attacking,
        } => {
            let size = creation_x.map(|x| crate::state::CreationSize {
                x,
                toughness: *creation_toughness,
            });
            let mut events = plan_batch(
                engine,
                source,
                *controller,
                *definition,
                *count,
                pending,
                (None, None, Some((*creation_colors, size))),
            )?;
            for event in &mut events {
                if *tapped
                    && let MagicEventKind::ObjectCreated { object, .. } = event
                    && let crate::state::ObjectRole::Permanent(permanent) = &object.role
                    && engine.rules_query().entry_tap_by_rule(
                        permanent.base_controller,
                        super::entry_restriction::Entrant::Created(object),
                    )? != super::entry_restriction::EntryTap::Untapped
                    && let crate::state::ObjectRole::Permanent(permanent) = &mut object.role
                {
                    permanent.set_tapped(true, engine.state.next_timestamp);
                }
            }
            match *attacking {
                TokenAttack::Not => {}
                TokenAttack::Chosen | TokenAttack::Stated(_) | TokenAttack::Side(_) => {
                    events.extend(super::token_attacking::plan(
                        engine,
                        *controller,
                        *attacking,
                        pending,
                        &events,
                    )?);
                }
                TokenAttack::Blocking(attacker) => {
                    events.extend(super::token_blocking::plan(
                        engine,
                        source,
                        (*controller, attacker),
                        pending,
                        &events,
                    )?);
                }
            }
            Ok(events)
        }
        ProgramEffect::Embalm {
            definition,
            controller,
            copied,
        } => embalm::plan(engine, source, *controller, *definition, copied, pending),
        ProgramEffect::CopyObjectTokens {
            size,
            definition,
            controller,
            copied,
            count,
            tapped,
            attacking,
        } => {
            let mut events = plan_copy_count_after(
                engine,
                source,
                *controller,
                *definition,
                (copied, *count, *size),
                (pending, None),
            )?;
            if *tapped && matches!(attacking, TokenAttack::Stated(_)) {
                // A replacement may add tokens with different entry rules.
                for event in &mut events {
                    if let MagicEventKind::ObjectCreated { object, .. } = event
                        && let ObjectRole::Permanent(permanent) = &object.role
                        && engine.rules_query().entry_tap_by_rule(
                            permanent.base_controller,
                            super::entry_restriction::Entrant::Created(object),
                        )? != super::entry_restriction::EntryTap::Untapped
                    {
                        enter_tapped(std::slice::from_mut(event))?;
                    }
                }
            } else if *tapped {
                let keep_untapped = if let Some(MagicEventKind::ObjectCreated { object, .. }) =
                    events.first()
                    && let ObjectRole::Permanent(permanent) = &object.role
                {
                    engine.rules_query().entry_tap_by_rule(
                        permanent.base_controller,
                        super::entry_restriction::Entrant::Created(object),
                    )? == super::entry_restriction::EntryTap::Untapped
                } else {
                    false
                };
                if !keep_untapped {
                    enter_tapped(&mut events)?;
                }
            }
            if *attacking != TokenAttack::Not {
                events.extend(super::token_attacking::plan_copy(
                    engine,
                    *controller,
                    *attacking,
                    pending,
                    &events,
                )?);
            }
            Ok(events)
        }
        ProgramEffect::CopyObjectWithBaseStats {
            token_characteristics,
            definition,
            controller,
            copied,
            power,
            toughness,
        } => copy_base_stats::plan(
            engine,
            source,
            *controller,
            *definition,
            (copied, (*power, *toughness)),
            *token_characteristics,
            pending,
        ),
        ProgramEffect::CreateCopyToken {
            definition,
            controller,
            target: TargetRef::Object(target),
        } => plan_copy_after(engine, source, *controller, *definition, *target, pending),
        _ => unreachable!("create-token effect dispatcher"),
    }
}

/// A single proposal can put copies against several players. Their creation
/// events must stay adjacent, followed by the one change from the original
/// combat to the record with all the new attackers (508.4, 608.2f).
pub(super) fn append_planned(
    pending: &mut Vec<MagicEventKind>,
    effect: &ProgramEffect,
    mut created: Vec<MagicEventKind>,
) {
    if matches!(
        effect,
        ProgramEffect::CopyObjectTokens {
            attacking: TokenAttack::Stated(_),
            ..
        }
    ) && let [
        ..,
        MagicEventKind::ObjectCreated { .. },
        MagicEventKind::CombatChanged {
            before: first,
            after: Some(after),
            ..
        },
    ] = pending.as_slice()
        && after
            .attackers
            .last()
            .is_some_and(|a| a.origin == crate::state::AttackOrigin::PutAttackingStated)
    {
        if let Some(MagicEventKind::CombatChanged { before, .. }) = created.last_mut() {
            if before.as_ref() == Some(after) {
                before.clone_from(first);
                pending.pop();
            }
        } else if let Some(combat) = pending.pop() {
            // Even a later noncreature copy enters with this same batch.
            created.push(combat);
        }
    }
    pending.append(&mut created);
}

/// Copy the rules' copiable values, reserving identities from preceding effects.
pub(super) fn plan_copy_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    target: ObjectId,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_copy_reference_after(
        engine,
        source,
        controller,
        definition,
        &ObjectReference::Live(target),
        pending,
    )
}

pub(super) fn plan_copy_reference_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    target: &ObjectReference,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    plan_copy_count_after(
        engine,
        source,
        controller,
        definition,
        (target, 1, None),
        (pending, None),
    )
}

fn plan_copy_count_after(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    copy: (&ObjectReference, u16, CopySize),
    (pending, added): (&[MagicEventKind], Added),
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (target, count, size) = copy;
    if count == 0 {
        return Ok(Vec::new());
    }
    // A legal target that an earlier part of the resolution moved is copied
    // as it last existed (rule 608.2h).
    let mut target = target.clone();
    engine
        .rules_query()
        .resume_information_reference(&mut target)
        .ok_or(EngineFault::Characteristics)?;
    let target = &target;
    let object = engine
        .rules_query()
        .reference_object(target)
        .ok_or(EngineFault::Characteristics)?;
    let mut values = CopiedValues::of(engine, object)?;
    let token = engine
        .pack
        .catalog()
        .token(definition)
        .ok_or(EngineFault::AbilityDefinition)?;
    values.change_each_face(|copiable| {
        copy_characteristics::apply_creation_changes(
            copiable,
            size,
            token,
            engine.pack.catalog(),
            &engine.characteristic_rules,
        )
    })?;
    plan_with_copiable_values(
        engine,
        source,
        controller,
        definition,
        count,
        (pending, added),
        (target, values, size),
    )
}

/// The values that a token copy takes: those of the face that is up, and for a
/// double-faced object those of its other face too (rule 707.8a).
struct CopiedValues {
    up: CopiableValues,
    other: Option<crate::state::OtherFace>,
}

impl CopiedValues {
    fn of(engine: &MagicEngine, object: &ObjectState) -> Result<Self, EngineFault> {
        let (catalog, rules) = (engine.pack.catalog(), &engine.characteristic_rules);
        let up = crate::state::values_to_copy(object, catalog, rules)
            .map_err(|_| EngineFault::Characteristics)?;
        let other = crate::state::other_face_to_copy(object, catalog, rules)
            .map_err(|_| EngineFault::Characteristics)?;
        Ok(Self { up, other })
    }

    /// A change of the copy effect applies to both faces.
    fn change_each_face(
        &mut self,
        mut change: impl FnMut(&mut CopiableValues) -> Result<(), EngineFault>,
    ) -> Result<(), EngineFault> {
        change(&mut self.up)?;
        self.other
            .iter_mut()
            .try_for_each(|other| change(&mut other.values))
    }
}

fn plan_with_copiable_values(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    count: u16,
    (pending, added): (&[MagicEventKind], Added),
    values: (&ObjectReference, CopiedValues, CopySize),
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let (target, values, size) = values;
    let entry = copy_entry(engine, controller, (target, values))?;
    let given = size.map(|(x, toughness)| {
        (
            None,
            Some(crate::state::CreationSize {
                x,
                toughness: Some(toughness),
            }),
        )
    });
    plan_batch(
        engine,
        source,
        controller,
        definition,
        count,
        pending,
        (Some(&entry), added, given),
    )
}

/// Prepare both faces, entry counters and provenance once for a copy.
fn copy_entry(
    engine: &MagicEngine,
    controller: PlayerId,
    values: (&ObjectReference, CopiedValues),
) -> Result<CopyEntry, EngineFault> {
    let (
        target,
        CopiedValues {
            up: copiable,
            other,
        },
    ) = values;
    // A token has no object until it enters, so a condition program is given
    // the identity that the first token will take (rule 614.12).
    let entering = engine
        .state
        .objects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| EngineFault::Arena)?;
    let mut counters = engine.rules_query().entry_counters_for_abilities(
        &copiable.abilities,
        None,
        None,
        controller,
        entering.first().copied(),
    )?;
    // A planeswalker enters with its copiable loyalty (306.5b).
    if let Some(loyalty) = copiable.loyalty
        && loyalty > crate::state::GameInt::ZERO
    {
        counters.insert(crate::state::LOYALTY_COUNTER, loyalty);
    }
    super::battle::add_entry_counters(&mut counters, copiable.defense);
    // A copy of a double-faced object with its back face up enters so.
    let back_up = other.as_ref().is_some_and(|other| other.back_up);
    let nonmodal = other.as_ref().is_some_and(|other| other.nonmodal);
    let other_face = other.map(|other| Box::new(other.values));
    Ok(CopyEntry {
        copy: CopyState {
            copiable,
            copied_from: target.clone(),
            creator: super::object_provenance::creator_of_copy(engine, target),
            established_at: engine.state.next_timestamp,
            beneath: Vec::new(),
            other_face,
            other_face_nonmodal: nonmodal,
        },
        counters,
        back_up,
    })
}

fn replacement_entry(
    engine: &MagicEngine,
    controller: PlayerId,
    host: ObjectId,
) -> Result<CopyEntry, EngineFault> {
    let object = engine
        .rules_query()
        .object(host)
        .ok_or(EngineFault::Characteristics)?;
    let values = CopiedValues::of(engine, object)?;
    copy_entry(engine, controller, (&ObjectReference::Live(host), values))
}

/// Whether the copy is an Aura with nothing to enchant, so no token is created
/// (CR 303.4g). Every copy of one batch has the same hosts.
fn lacks_host(
    engine: &MagicEngine,
    copiable: &CopiableValues,
    pending: &[MagicEventKind],
    first: Option<&MagicEventKind>,
    token: vizier_core::ObjectId,
) -> Result<bool, EngineFault> {
    let enchants = copiable.abilities.iter().any(|id| {
        engine.pack.catalog().ability(*id).is_some_and(|ability| {
            ability
                .traits
                .contains(&vizier_content_magic::AbilityTrait::AuraSpell)
        })
    });
    let Some(first) = first.filter(|_| enchants) else {
        return Ok(false);
    };
    let mut events = pending.to_vec();
    events.push(first.clone());
    Ok(super::aura_entry::created_hosts(engine, events, token)?
        .is_some_and(|hosts| hosts.is_empty()))
}

/// Each token of a new batch enters tapped.
fn enter_tapped(batch: &mut [MagicEventKind]) -> Result<(), EngineFault> {
    for event in batch {
        let MagicEventKind::ObjectCreated { object, .. } = event else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        let ObjectRole::Permanent(permanent) = &mut object.role else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        permanent.set_tapped(true, object.entered_location_at);
    }
    Ok(())
}

pub(super) fn apply_entry_copy(
    engine: &MagicEngine,
    object: &mut ObjectState,
    copy: CopyState,
) -> Result<(), EngineFault> {
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let Representation::CardLike(card) = &mut object.representation else {
        return Err(EngineFault::Characteristics);
    };
    let own = copy.copiable.abilities.to_vec();
    card.copy = Some(Box::new(copy));
    let controller = permanent.base_controller;
    let query = engine.rules_query();
    let abilities = query.entering_abilities_of_creation(object, own)?;
    object.counters =
        query.entry_counters_for_abilities(&abilities, None, None, controller, Some(object.id))?;
    object.keyword_counter_stamps =
        crate::state::keyword_counter_stamps::initial(&object.counters, object.entered_location_at);
    let tapped = token_enters_tapped(engine, object, &[])?;
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    permanent.set_tapped(tapped, object.entered_location_at);
    Ok(())
}

fn create_token(
    engine: &MagicEngine,
    id: ObjectId,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    entry: Option<&CopyEntry>,
    own_counters: &CounterBag,
) -> MagicEventKind {
    let timestamp = engine.state.next_timestamp;
    let back_up = entry.is_some_and(|entry| entry.back_up);
    MagicEventKind::ObjectCreated {
        object: Box::new(ObjectState {
            id,
            game: engine.state.active_game_id(),
            location: engine.location(ZoneKind::Battlefield, None),
            representation: Representation::CardLike(CardLikeRepresentation {
                substrate: CardSubstrate::Token {
                    definition,
                    owner: controller,
                    created_by: source.clone(),
                    creation_colors: None,
                    creation_x: None,
                },
                face: FaceState {
                    face: FaceDefId::from_index(u32::from(back_up)),
                    face_down: None,
                    orientation: if back_up {
                        FaceOrientation::Transformed
                    } else {
                        FaceOrientation::Normal
                    },
                    cast_method: None,
                    mask_payment: None,
                },
                copy: entry.map(|entry| Box::new(entry.copy.clone())),
            }),
            role: super::actions::permanent(controller, timestamp, false),
            keyword_counter_stamps: crate::state::keyword_counter_stamps::initial(
                entry.map_or(own_counters, |entry| &entry.counters),
                timestamp,
            ),
            counters: entry.map_or(own_counters, |entry| &entry.counters).clone(),
            designations: crate::state::SharedDesignationSet::new(),
            provenance: ObjectProvenance::created(id, engine.state.next_event),
            created_at: timestamp,
            entered_location_at: timestamp,
        }),
        placement: RegionPlacement::Top,
    }
}
