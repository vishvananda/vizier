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

#[derive(Default)]
pub(super) struct EntryExileResolution {
    pub(super) exiled: Vec<ObjectId>,
    pub(super) counters: BTreeMap<crate::state::CounterKindId, crate::state::GameInt>,
    pub(super) sacrificed: Vec<ZoneChangeRequest>,
    pub(super) revealed: Vec<ObjectId>,
}

#[derive(Default)]
struct PermanentEntryOptions {
    copy: Option<CopyState>,
    life_payment: Option<i64>,
    entry_exile: EntryExileResolution,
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
        designations: Vec<DesignationState>,
        options: PermanentEntryOptions,
    ) -> MagicOutcome {
        let PermanentEntryOptions {
            copy,
            life_payment,
            entry_exile,
        } = options;
        let preview = match super::resolution_evaluation::devour::sacrifices::preview(
            self,
            object,
            &entry_exile.sacrificed,
        ) {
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
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let Some(definition) = entry_view.card_definition(object) else {
            return faulted(EngineFault::SpellDefinition);
        };
        let sneak_entry = super::sneak::entry(entry_view, object);
        let sneak = entry_view.state.objects().get(object).is_some_and(|state| matches!(&state.role, ObjectRole::Spell(spell) if spell.choices.sneak.is_some()));
        let face_down = super::face_down_cast::is_face_down(entry_view, object);
        let abilities = copy.as_ref().map_or_else(
            || super::modal_dfc_entry::abilities_for_entry(entry_view, object, definition),
            |copy| copy.copiable.abilities.to_vec(),
        );
        let entry_effects = if face_down {
            Vec::new()
        } else {
            match super::permanent_entry_programs::evaluate(entry_view, &abilities, controller) {
                Ok(effects) => effects,
                Err(error) => return faulted(error),
            }
        };
        let mut counters = if face_down {
            std::collections::BTreeMap::new()
        } else {
            match super::permanent_entry_programs::counters(
                entry_view,
                object,
                &abilities,
                controller,
                &designations,
                copy.as_ref(),
            ) {
                Ok(counters) => counters,
                Err(error) => return faulted(error),
            }
        };
        for (&kind, &count) in &entry_exile.counters {
            if count == crate::state::GameInt::ZERO {
                continue;
            }
            if let Some(total) = counters.get_mut(&kind) {
                let Ok(next) = total.checked_add(count) else {
                    return faulted(EngineFault::ProgramEvaluation);
                };
                *total = next;
            } else {
                counters.insert(kind, count);
            }
        }
        let global_entry_tapped = if face_down {
            false
        } else {
            match entry_view.rules_query().permanent_types_enter_tapped(
                object,
                controller,
                copy.as_ref(),
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            }
        };

        let mut request = ZoneChangeRequest::move_to(
            object,
            entry_view.state.active_game_id(),
            entry_view.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            super::actions::permanent(
                controller,
                entry_view.state.next_timestamp,
                sneak
                    || (!face_down
                        && (entry_view.pack.abilities_enter_tapped(&abilities)
                            || global_entry_tapped)),
            ),
        )
        .with_counters(counters);
        if super::bestow::bestowed(&entry_view.state, object) {
            request =
                request.with_cast_method(attachment.as_ref().map(|_| super::bestow::BESTOW_CAST));
        }
        if let Some(copy) = copy {
            request = request.with_copy_state(copy);
        }
        let entry_abilities = if face_down { &[][..] } else { &abilities[..] };
        let riot_instances = match entry_view
            .rules_query()
            .riot_instances_for_entry_move(&request, entry_abilities)
        {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let mut designations = designations;
        if let crate::state::ZoneDestination::Move { counters, .. } = &mut request.destination
            && let Err(error) = entry_choices::apply(
                &entry_view.pack,
                entry_abilities,
                riot_instances,
                &mut designations,
                counters,
            )
        {
            return faulted(error);
        }
        request.entering_designations = designations;
        let mut requests = vec![request.clone()];
        requests.extend(entry_exile_moves(
            entry_view,
            entry_exile.exiled.iter().copied(),
        ));
        let Ok(mut batch) = entry_view.zone_batch(&requests) else {
            return faulted(EngineFault::ZoneChange);
        };
        let Some(transition) = batch.transitions.first_mut() else {
            return faulted(EngineFault::ZoneChange);
        };
        let self_last_known = transition.last_known.id;
        let Some(successor) = transition.successors.first_mut() else {
            return faulted(EngineFault::ZoneChange);
        };
        if let crate::state::Representation::CardLike(card) = &mut successor.object.representation
            && let Some(copy) = card.copy.as_mut()
            && copy.copied_from == ObjectReference::Live(object)
        {
            copy.copied_from = ObjectReference::LastKnown(self_last_known);
        }
        let successor_id = successor.object.id;
        let mut mutations = (!self.rules_query().is_resolving_object(object))
            .then(|| start_resolving(self, object))
            .into_iter()
            .collect::<Vec<_>>();
        mutations.push(MagicEventKind::ZoneChanged(batch));
        if let Some(target) = attachment {
            let event = match target {
                TargetRef::Object(object) => {
                    super::aura_resolution::attachment_event(entry_view, successor_id, object)
                }
                TargetRef::Player(player) => super::aura_resolution::player_attachment_event(
                    entry_view,
                    successor_id,
                    player,
                ),
                TargetRef::Team(_) => Err(EngineFault::ProgramEvaluation),
            };
            match event {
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
        if let Some(payment) = life_payment
            && let Err(error) = super::trigger_effect::push_life_change(
                entry_view.rules_query(),
                &mut mutations,
                controller,
                -payment,
            )
        {
            return faulted(error);
        }
        if face_down {
            match super::knowledge::moved_object_mutation(
                entry_view.rules_query(),
                &RulesSource::Rule(super::face_down_cast::FACE_DOWN_CAST_WITH_REVEAL_REPLACEMENTS),
                controller,
                &request,
                successor_id,
            ) {
                Ok(Some(event)) => mutations.push(event),
                Ok(None) => {}
                Err(error) => return faulted(error),
            }
        }
        mutations.push(stop_resolving(self, object));
        entry_exile.commit(self, meta, object, successor_id, mutations, sneak_entry)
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
        let exile = entry_exile_moves(self, exiled).collect::<Vec<_>>();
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

pub(super) fn entry_exile_moves(
    engine: &MagicEngine,
    objects: impl IntoIterator<Item = ObjectId>,
) -> impl Iterator<Item = ZoneChangeRequest> {
    let game = engine.state.active_game_id();
    let exile = engine.location(ZoneKind::Exile, None);
    objects.into_iter().map(move |object| {
        ZoneChangeRequest::move_to(
            object,
            game,
            exile,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    })
}
