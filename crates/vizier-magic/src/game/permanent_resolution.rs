#[path = "permanent_resolution_entry_choices.rs"]
mod entry_choices;
#[path = "permanent_resolution_object_selections.rs"]
mod object_selections;
use std::collections::BTreeMap;

use vizier_core::{ObjectId, PlayerId};

use super::command::{BoundaryPlan, faulted};
use super::resolve::{start_resolving, stop_resolving};
use super::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CopyState, DesignationState, MagicEventKind, ObjectReference, ObjectRole, RegionPlacement,
    RulesSource, TargetRef, ZoneChangeRequest, ZoneKind,
};

/// What a permanent enters the battlefield with.
struct EntryState<'a> {
    counters: BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
    designations: Vec<DesignationState>,
    copy: Option<CopyState>,
    /// The object or player that an Aura enters attached to.
    attachment: Option<&'a TargetRef>,
    tapped: bool,
}

#[derive(Default)]
pub(super) struct EntryExileResolution {
    pub(super) exiled: Vec<ObjectId>,
    pub(super) counters: BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
    pub(super) sacrificed: Vec<ZoneChangeRequest>,
    /// How many permanents the entrant devoured.
    pub(super) devoured: i64,
    /// The base power and toughness that the entry gives.
    pub(super) base: Option<(crate::state::GameInt, crate::state::GameInt)>,
    pub(super) revealed: Vec<ObjectId>,
}

#[derive(Default)]
struct PermanentEntryOptions {
    copy: Option<CopyState>,
    /// The chosen host of an Aura copy (CR 303.4f).
    host: Option<TargetRef>,
    life_payment: Option<i64>,
    entry_exile: EntryExileResolution,
}

/// The counters that an entry brings, by their kind.
type EntryCounters = BTreeMap<crate::state::CounterKindId, crate::state::GameInt>;

/// The +1/+1 counters that the entry counted, and those that its costs, the
/// changes of an entry copy, a mana rider and a spell change add.
fn add_granted_counters(
    entry_view: &MagicEngine,
    object: ObjectId,
    (counted, from_exile, applied): (
        crate::state::GameInt,
        &EntryCounters,
        Option<&EntryCounters>,
    ),
    counters: &mut EntryCounters,
) -> Result<(), EngineFault> {
    let counted = EntryCounters::from([(super::PLUS_ONE_PLUS_ONE_COUNTER, counted)]);
    add_entry_counters(counters, &counted)?;
    add_entry_counters(counters, from_exile)?;
    if let Some(applied) = applied {
        add_entry_counters(counters, applied)?;
    }
    add_mana_rider_counters(entry_view, object, counters)?;
    if !entry_view.state.effects().is_empty() {
        super::spell_change::add_entry_counters(entry_view.rules_query(), object, counters)?;
    }
    Ok(())
}

/// The controller of a face-down entry keeps the knowledge of the card.
fn face_down_reveal(
    entry_view: &MagicEngine,
    controller: PlayerId,
    request: &ZoneChangeRequest,
    successor: ObjectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    super::knowledge::moved_object_mutation(
        entry_view.rules_query(),
        &RulesSource::Rule(super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
        controller,
        request,
        successor,
    )
}

/// Whether a continuous effect, a printed ability or the permission to cast
/// makes the entering permanent enter tapped.
fn enters_tapped_from_rules(
    entry_view: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    copy: Option<&CopyState>,
    abilities: &[vizier_content_magic::AbilityDefId],
) -> Result<bool, EngineFault> {
    // The preview shows a face-down spell as the 2/2 that enters (rules
    // 614.12 and 708.2a).
    let rule_entry_tap = entry_view
        .rules_query()
        .entry_tap_selected_face(object, controller, copy, None)?;

    // A face-down permanent has here only the abilities that it was given.
    let own_entry_tapped = entry_view
        .rules_query()
        .entry_abilities_enter_tapped(object, abilities, controller)?;

    let permitted_entry_tapped =
        super::spell_change::enters_tapped(entry_view.rules_query(), object)?;
    Ok(rule_entry_tap.apply(own_entry_tapped || permitted_entry_tapped))
}

/// The cards that the entry exiles go on the record of the permanent (rule
/// 607.2a). The batch names their new objects, so it is then made again.
fn record_entry_exiles(
    entry_view: &MagicEngine,
    object: ObjectId,
    request: &mut ZoneChangeRequest,
    requests: &mut [ZoneChangeRequest],
    mut batch: crate::state::ZoneChangeBatch,
) -> Result<crate::state::ZoneChangeBatch, crate::state::ZoneChangeError> {
    if super::exile_record::reading_card(&entry_view.state, entry_view.pack.catalog(), object)
        .is_some()
        && requests.len() > 1
    {
        let exiled = batch.transitions.iter().skip(1).flat_map(|transition| {
            transition
                .successors
                .iter()
                .map(|successor| successor.object.id)
        });
        request
            .entering_designations
            .extend(exiled.map(|card| super::exile_record::entry(&entry_view.state, card)));
        requests[0] = request.clone();
        batch = entry_view.zone_batch(requests)?;
    }
    Ok(batch)
}

impl MagicEngine {
    pub(super) fn finish_permanent_spell(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
    ) -> MagicOutcome {
        self.finish_permanent_spell_with_copy(meta, object, controller, designations, None)
    }

    pub(super) fn finish_permanent_spell_with_entry_life_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        payment: i64,
    ) -> MagicOutcome {
        self.commit_permanent_entry_with_life_payment(
            meta,
            object,
            controller,
            designations,
            None,
            Some(payment),
        )
    }

    pub(super) fn finish_permanent_spell_with_copy(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        copy: Option<CopyState>,
    ) -> MagicOutcome {
        let copy = copy.or_else(|| {
            self.state
                .objects()
                .get(object)
                .and_then(|object| object.representation.card_like())
                .and_then(|card| card.copy.as_deref())
                .cloned()
        });
        super::entry_values::start(
            self,
            meta,
            object,
            controller,
            copy,
            designations,
            Vec::new(),
        )
    }

    /// Commit a permanent spell that entered as a copy of an Aura.
    pub(super) fn commit_permanent_entry_hosted(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        copy: Option<CopyState>,
        host: TargetRef,
    ) -> MagicOutcome {
        self.commit_permanent_entry_with_options(
            meta,
            object,
            controller,
            designations,
            PermanentEntryOptions {
                copy,
                host: Some(host),
                life_payment: None,
                entry_exile: EntryExileResolution::default(),
            },
        )
    }

    pub(super) fn commit_permanent_entry(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        copy: Option<CopyState>,
    ) -> MagicOutcome {
        if !super::face_down_cast::is_face_down(self, object)
            && super::resolution_evaluation::devour::applicable(self, object, copy.as_ref())
        {
            return super::resolution_evaluation::devour::begin_spell(
                self,
                meta,
                object,
                controller,
                copy,
                designations,
            );
        }
        if !super::face_down_cast::is_face_down(self, object)
            && super::entry_exile::is_applicable(self, object, copy.as_ref())
        {
            return super::entry_exile::start(self, meta, object, controller, designations, copy);
        }
        self.commit_permanent_entry_with_life_payment(
            meta,
            object,
            controller,
            designations,
            copy,
            None,
        )
    }

    fn commit_permanent_entry_with_life_payment(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        copy: Option<CopyState>,
        life_payment: Option<i64>,
    ) -> MagicOutcome {
        self.commit_permanent_entry_with_options(
            meta,
            object,
            controller,
            designations,
            PermanentEntryOptions {
                copy,
                host: None,
                life_payment,
                entry_exile: EntryExileResolution::default(),
            },
        )
    }

    pub(super) fn commit_permanent_entry_with_exile(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        designations: Vec<DesignationState>,
        copy: Option<CopyState>,
        entry_exile: EntryExileResolution,
    ) -> MagicOutcome {
        self.commit_permanent_entry_with_options(
            meta,
            object,
            controller,
            designations,
            PermanentEntryOptions {
                copy,
                host: None,
                life_payment: None,
                entry_exile,
            },
        )
    }

    fn commit_permanent_entry_with_options(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        controller: PlayerId,
        mut designations: Vec<DesignationState>,
        options: PermanentEntryOptions,
    ) -> MagicOutcome {
        let PermanentEntryOptions {
            copy,
            host,
            life_payment,
            entry_exile,
        } = options;
        super::devour_count::record(self, entry_exile.devoured, &mut designations);
        let (changes, counted) = match super::entry_operations::before_spell_entry(
            self,
            object,
            controller,
            copy.as_ref(),
            &entry_exile.sacrificed,
        ) {
            Ok(before) => before,
            Err(error) => return faulted(error),
        };
        let preview =
            match super::resolution_evaluation::devour::sacrifices::preview(self, object, &changes)
            {
                Ok(view) => view,
                Err(error) => return faulted(error),
            };
        let entry_view = preview.as_ref().unwrap_or(self);
        match entry_view.rules_query().battlefield_entry_prohibited(
            object,
            controller,
            copy.as_ref(),
            None,
        ) {
            Ok(true) => return self.commit_entry_to_owner_graveyard(meta, object, Vec::new()),
            Ok(false) => {}
            Err(error) => return faulted(error),
        }
        let attachment = match super::aura_resolution::attachment_target(self, object) {
            Ok(value) => value.or(host),
            Err(error) => return faulted(error),
        };
        // An Aura copy that can enchant nothing does not enter (CR 303.4g).
        if attachment.is_none()
            && copy
                .as_ref()
                .is_some_and(|copy| super::copy_entry::is_aura(entry_view, copy))
        {
            return self.commit_entry_to_owner_graveyard(meta, object, Vec::new());
        }
        let applied = match copy.as_ref() {
            Some(copy) if copy.copied_from != ObjectReference::Live(object) => {
                let Some(original) = super::copy_entry::values(entry_view, object) else {
                    return faulted(EngineFault::Characteristics);
                };
                match super::copy_entry_changes::applied(
                    entry_view, object, controller, &original, copy,
                ) {
                    Ok(applied) => applied.map(|applied| (applied, copy.clone())),
                    Err(error) => return faulted(error),
                }
            }
            Some(_) | None => None,
        };
        let Some(definition) = entry_view.card_definition(object) else {
            return faulted(EngineFault::SpellDefinition);
        };
        let sneak_entry = super::sneak::entry(entry_view, object);
        let sneak = entry_view.state.objects().get(object).is_some_and(|state| matches!(&state.role, ObjectRole::Spell(spell) if spell.choices.sneak.is_some()));
        let face_down = super::face_down_cast::is_face_down(entry_view, object);
        let (abilities, entry_effects) = match super::permanent_entry_programs::of_spell(
            entry_view,
            object,
            definition,
            copy.as_ref(),
            controller,
        ) {
            Ok(entry) => entry,
            Err(error) => return faulted(error),
        };
        let counters = entry_view.printed_entry_counters(
            (object, controller),
            (&abilities, face_down),
            (&designations, copy.as_ref()),
        );
        let mut counters = match counters {
            Ok(counters) => counters,
            Err(error) => return faulted(error),
        };
        let mut designations = designations;
        add_mana_rider_haste(entry_view, object, &mut designations);
        if let Err(error) = entry_view.record_spell_facts(object, &mut designations) {
            return faulted(error);
        }
        let offers = match super::entry_payment::settle(
            entry_view,
            controller,
            object,
            &abilities,
            &mut designations,
            &std::collections::BTreeSet::new(),
        ) {
            Ok(offers) => offers,
            Err(error) => return faulted(error),
        };
        // A card whose entry asks for a payment that was not made goes to
        // its owner's graveyard (CR 614.1a).
        if offers.to_graveyard {
            return self.commit_entry_to_owner_graveyard(meta, object, Vec::new());
        }
        // The payment is over before the permanent moves.
        let paid = match super::entry_payment::pay(entry_view, controller, object, &offers) {
            Ok(paid) => paid,
            Err(error) => return faulted(error),
        };
        let mut copy = copy;
        if let Some(copy) = &mut copy {
            super::entry_payment::rebind_copy(copy, paid.events.iter());
        }
        let entry_view = paid.after.as_deref().unwrap_or(entry_view);
        let listed = match &applied {
            Some((applied, copy)) => match applied.counters(entry_view, object, controller, copy) {
                Ok(listed) => Some(listed),
                Err(error) => return faulted(error),
            },
            None => None,
        };
        if let Err(error) = add_granted_counters(
            entry_view,
            object,
            (counted, &entry_exile.counters, listed.as_ref()),
            &mut counters,
        ) {
            return faulted(error);
        }
        let tapped_by_rules = match enters_tapped_from_rules(
            entry_view,
            object,
            controller,
            copy.as_ref(),
            &abilities,
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };

        let tapped = sneak
            || tapped_by_rules
            || applied
                .as_ref()
                .is_some_and(|(applied, _)| applied.tapped());
        let copy = match entry_exile.base {
            Some(base) => match super::entry_base::copy(entry_view, object, copy, base) {
                Ok(copy) => Some(copy),
                Err(error) => return faulted(error),
            },
            None => copy,
        };
        let state = EntryState {
            counters,
            designations,
            copy,
            attachment: attachment.as_ref(),
            tapped,
        };
        let entry = (&offers, &abilities[..]);
        let mut request = match entry_view.entry_request((object, controller), entry, state) {
            Ok(request) => request,
            Err(error) => return faulted(error),
        };
        let Some((batch, successor_id)) =
            entry_batch(entry_view, object, &entry_exile, &mut request)
        else {
            return faulted(EngineFault::ZoneChange);
        };
        let mut mutations = (!self.rules_query().is_resolving_object(object))
            .then(|| start_resolving(self, object))
            .into_iter()
            .collect::<Vec<_>>();
        mutations.extend(paid.events);
        mutations.push(MagicEventKind::ZoneChanged(batch));
        if let Some(target) = attachment {
            match entry_attachment(entry_view, successor_id, &target) {
                Ok(event) => mutations.push(event),
                Err(error) => return faulted(error),
            }
        }
        if let Err(error) = super::permanent_entry_effects::append(
            entry_view,
            object,
            successor_id,
            &abilities,
            entry_effects,
            &mut mutations,
        ) {
            return faulted(error);
        }
        if let Some((applied, copy)) = &applied
            && let Err(error) = applied.append_effects(
                entry_view,
                &entry_view.state,
                successor_id,
                controller,
                copy,
                &mut mutations,
            )
        {
            return faulted(error);
        }
        if let Err(error) = super::entry_payment::append_player_changes(
            entry_view,
            controller,
            life_payment,
            &offers,
            &mut mutations,
        ) {
            return faulted(error);
        }
        if face_down {
            match face_down_reveal(entry_view, controller, &request, successor_id) {
                Ok(reveal) => mutations.extend(reveal),
                Err(error) => return faulted(error),
            }
        }
        mutations.push(stop_resolving(self, object));
        entry_exile.commit_ordered(
            self,
            meta,
            (object, successor_id),
            (changes, mutations),
            sneak_entry,
        )
    }

    /// The counters that the permanent's own text and its impending cost
    /// give it as it enters.
    fn printed_entry_counters(
        &self,
        (object, controller): (ObjectId, PlayerId),
        (abilities, face_down): (&[vizier_content_magic::AbilityDefId], bool),
        (designations, copy): (&[DesignationState], Option<&CopyState>),
    ) -> Result<BTreeMap<crate::state::CounterKindId, crate::state::GameInt>, EngineFault> {
        // A face-down permanent has no printed counters, loyalty or defense,
        // and `abilities` holds only what it was given.
        let mut counters = if face_down {
            self.rules_query().entry_counters_for_abilities(
                abilities,
                None,
                None,
                controller,
                Some(object),
            )?
        } else {
            super::permanent_entry_programs::counters(
                self,
                object,
                abilities,
                controller,
                designations,
                copy,
            )?
        };
        // Rule 702.176a: a spell cast for its impending cost.
        if let Some(count) = super::impending::entry_counters(self, object) {
            let total = counters
                .entry(super::TIME_COUNTER)
                .or_insert(crate::state::GameInt::ZERO);
            let sum = total.get().checked_add(count);
            *total = crate::state::GameInt::new(sum.ok_or(EngineFault::ProgramEvaluation)?);
        }
        Ok(counters)
    }

    /// The permanent keeps the record of the spell (rule 400.7d): the cards
    /// that the casting costs exiled, the kicks and the costs paid.
    fn record_spell_facts(
        &self,
        object: ObjectId,
        designations: &mut Vec<DesignationState>,
    ) -> Result<(), EngineFault> {
        let Some(spell) = self.state.objects().get(object) else {
            return Ok(());
        };
        designations.extend(super::exile_record::entries_of(spell).cloned());
        let created = self.state.next_timestamp;
        super::kicker_record::entry(spell, created, designations)?;
        super::cast_costs::entry(spell, created, designations)?;
        // A reveal replacement credits the player whose hand supplied the cast,
        // even if the resulting permanent has since changed hands.
        if self.pack.records_cast_origins()
            || (self.pack.tracks_player_acts()
                && matches!(
                    &spell.role,
                    ObjectRole::Spell(cast) if cast.cast_via == crate::state::CastMethod::Alternative(
                        super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS,
                    )
                ))
        {
            super::cast_record::entry(self.rules_query(), spell, created, designations)?;
        }
        Ok(())
    }

    /// The move of the permanent to the battlefield, with what it enters with.
    fn entry_request(
        &self,
        (object, controller): (ObjectId, PlayerId),
        (offers, entry_abilities): (
            &super::entry_payment::Settlement,
            &[vizier_content_magic::AbilityDefId],
        ),
        state: EntryState<'_>,
    ) -> Result<ZoneChangeRequest, EngineFault> {
        let EntryState {
            counters,
            mut designations,
            copy,
            attachment,
            tapped,
        } = state;
        let mut request = ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::actions::permanent(controller, self.state.next_timestamp, tapped),
        )
        .with_counters(counters);
        super::entry_payment::apply_to_request(self, offers, &mut request)?;
        if super::bestow::bestowed(&self.state, object) {
            request =
                request.with_cast_method(attachment.as_ref().map(|_| super::bestow::BESTOW_CAST));
        }
        if let Some(copy) = copy {
            request = request.with_copy_state(copy);
        }
        if let crate::state::ZoneDestination::Move { counters, .. } = &mut request.destination {
            entry_choices::apply(
                &self.pack,
                entry_abilities,
                self.pack.riot_instances(entry_abilities),
                &mut designations,
                counters,
                super::entry_stored_integer::escaped(self, object),
            )?;
        }
        request.entering_designations = designations;
        Ok(request)
    }

    pub(super) fn commit_entry_to_owner_graveyard(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        exiled: Vec<ObjectId>,
    ) -> MagicOutcome {
        let Some(owner) = self.owner(object) else {
            return faulted(EngineFault::SpellOwner);
        };
        let request = ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        let exile = entry_exile_moves(self, object, exiled).collect::<Vec<_>>();
        self.commit_with_state_based_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(object)),
            BoundaryPlan {
                before: super::resolve::resolving_mutations(self, object),
                zone_change_batches: (!exile.is_empty())
                    .then_some(exile)
                    .into_iter()
                    .chain(std::iter::once(vec![request]))
                    .collect(),
                after: vec![stop_resolving(self, object)],
                ..BoundaryPlan::default()
            },
            self.priority_starter(),
        )
    }
}

/// The zone change of the entering permanent with the cards that its entry
/// exiles, and the object that it becomes. A copy of the permanent itself
/// reads the object that left.
fn entry_batch(
    view: &MagicEngine,
    object: ObjectId,
    entry: &EntryExileResolution,
    request: &mut ZoneChangeRequest,
) -> Option<(crate::state::ZoneChangeBatch, ObjectId)> {
    let mut requests = vec![request.clone()];
    requests.extend(entry_exile_moves(
        view,
        object,
        entry.exiled.iter().copied(),
    ));
    let batch = view.zone_batch(&requests).ok()?;
    let mut batch = record_entry_exiles(view, object, request, &mut requests, batch).ok()?;
    let transition = batch.transitions.first_mut()?;
    let self_last_known = transition.last_known.id;
    let successor = transition.successors.first_mut()?;
    if let crate::state::Representation::CardLike(card) = &mut successor.object.representation
        && let Some(copy) = card.copy.as_mut()
        && copy.copied_from == ObjectReference::Live(object)
    {
        copy.copied_from = ObjectReference::LastKnown(self_last_known);
    }
    let successor_id = successor.object.id;
    Some((batch, successor_id))
}

/// The exiles that the entry of `entering` instructs.
pub(super) fn entry_exile_moves(
    engine: &MagicEngine,
    entering: ObjectId,
    objects: impl IntoIterator<Item = ObjectId>,
) -> impl Iterator<Item = ZoneChangeRequest> {
    let game = engine.state.active_game_id();
    let exile = engine.location(ZoneKind::Exile, None);
    let record = super::exile_record::reading_card(&engine.state, engine.pack.catalog(), entering);
    objects.into_iter().map(move |object| {
        let mut request = ZoneChangeRequest::move_to(
            object,
            game,
            exile,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        );
        request.exiled_with = record;
        request
    })
}

/// Each mana with a counter rider adds its counters (CR 106.6a, 614.1c).
fn add_mana_rider_counters(
    engine: &MagicEngine,
    object: ObjectId,
    counters: &mut BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
) -> Result<(), EngineFault> {
    use crate::state::ManaRiderId;
    let Some(state) = engine.state.objects().get(object) else {
        return Ok(());
    };
    let ObjectRole::Spell(spell) = &state.role else {
        return Ok(());
    };
    // "Your commander" is a commander that its caster designated.
    let casts =
        if crate::state::commander::commanders(&engine.state, object).contains(&spell.controller) {
            let game = engine.state.active_instance();
            crate::state::commander::casts_of(&engine.state, game, state)
                .ok_or(EngineFault::ProgramEvaluation)?
        } else {
            0
        };
    for payment in &spell.payment.payments {
        for (rider, each) in [
            (ManaRiderId::PLUS_ONE_COUNTER, 1),
            (ManaRiderId::COUNTER_PER_COMMAND_CAST, casts),
        ] {
            if each == 0 || !payment.riders.contains(&rider) {
                continue;
            }
            let added = payment
                .amount
                .get()
                .checked_mul(each)
                .map(crate::state::GameInt::new)
                .ok_or(EngineFault::ProgramEvaluation)?;
            let total = counters
                .entry(super::PLUS_ONE_PLUS_ONE_COUNTER)
                .or_insert(crate::state::GameInt::ZERO);
            *total = total
                .checked_add(added)
                .map_err(|_| EngineFault::ProgramEvaluation)?;
        }
    }
    Ok(())
}

/// Mana with a haste rider gives the permanent haste, for good or until the
/// turn ends (CR 106.6a, 400.7a). The longer haste is kept.
fn add_mana_rider_haste(
    engine: &MagicEngine,
    object: ObjectId,
    designations: &mut Vec<crate::state::DesignationState>,
) {
    use crate::state::{Duration, ManaRiderId};
    let Some(ObjectRole::Spell(spell)) =
        engine.state.objects().get(object).map(|state| &state.role)
    else {
        return;
    };
    let paid = |rider| {
        spell
            .payment
            .payments
            .iter()
            .any(|payment| payment.riders.contains(&rider))
    };
    let query = engine.rules_query();
    let duration = if paid(ManaRiderId::HASTE) {
        Duration::Permanent
    } else if paid(ManaRiderId::HASTE_UNTIL_END_OF_TURN) {
        Duration::UntilEndOfTurn(crate::state::TurnIdRef {
            game: query.address().game,
            flow: query.active_flow_id(),
            turn: query.active_flow().turn.turn,
        })
    } else {
        return;
    };
    let mut id = crate::state::DesignationOccurrenceId(query.next_transaction().0);
    while designations.iter().any(|record| record.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    designations.push(crate::state::DesignationState {
        id,
        kind: crate::state::MANA_HASTE_DESIGNATION,
        slot: 0,
        value: crate::state::TypedValue::Bool(true),
        source: crate::state::RulesSource::Rule(super::mana::MANA_HASTE_RULE),
        created_at: query.next_timestamp(),
        duration,
    });
}

/// Counters that the entry cost gives add to the counters of the permanent.
fn add_entry_counters(
    counters: &mut BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
    added: &BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
) -> Result<(), EngineFault> {
    for (&kind, &count) in added {
        if count == crate::state::GameInt::ZERO {
            continue;
        }
        let total = counters.entry(kind).or_insert(crate::state::GameInt::ZERO);
        *total = total
            .checked_add(count)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
    }
    Ok(())
}

fn entry_attachment(
    engine: &MagicEngine,
    entered: ObjectId,
    host: &TargetRef,
) -> Result<MagicEventKind, EngineFault> {
    match host {
        &TargetRef::Object(host) => super::aura_resolution::attachment_event(engine, entered, host),
        &TargetRef::Player(host) => {
            super::aura_resolution::player_attachment_event(engine, entered, host)
        }
        TargetRef::Team(_) => Err(EngineFault::ProgramEvaluation),
    }
}
