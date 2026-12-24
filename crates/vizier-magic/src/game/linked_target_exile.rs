//! Magic's exact-ability link marker on the kernel relocation procedure.
use super::{EngineFault, MagicEngine};
use crate::state::{
    Duration, EffectId, EffectKind, EffectState, MagicEventKind, ObjectReference, ObjectRole,
    RegionPlacement, RulesSource, ScheduledEffect, StackAbilityState, TypedValue, ZoneChangeBatch,
    ZoneChangeRequest, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) fn begin(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    chosen: ObjectId,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    vizier_engine::temporary_move::plan(
        &mut LinkedTarget {
            engine,
            effect_ids,
            ability,
            chosen,
        },
        false,
    )
}

struct LinkedTarget<'a> {
    engine: &'a MagicEngine,
    effect_ids: &'a mut std::vec::IntoIter<EffectId>,
    ability: &'a StackAbilityState,
    chosen: ObjectId,
}

impl vizier_engine::temporary_move::TemporaryMoveHooks for LinkedTarget<'_> {
    type Movement = ZoneChangeBatch;
    type Event = MagicEventKind;
    type Error = EngineFault;

    fn source_present(&self) -> bool {
        matches!(&self.ability.source, ObjectReference::Live(object)
            if self.engine.state.active_object(*object).is_some_and(|object| matches!(object.role, ObjectRole::Permanent(_))))
    }

    fn relocate(&self) -> Result<Option<ZoneChangeBatch>, EngineFault> {
        self.engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                self.chosen,
                self.engine.state.active_game_id(),
                self.engine.location(ZoneKind::Exile, None),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .map(Some)
            .map_err(|_| EngineFault::ZoneChange)
    }

    fn retain(&mut self, batch: &ZoneChangeBatch) -> Result<Vec<MagicEventKind>, EngineFault> {
        let Some(exiled) = batch
            .transitions
            .first()
            .and_then(|transition| transition.successors.first())
            .filter(|successor| {
                successor.object.location == self.engine.location(ZoneKind::Exile, None)
            })
            .map(|successor| successor.object.id)
        else {
            return Ok(vec![]);
        };
        let mut after = self.engine.state.clone();
        crate::state::apply_zone_change_batch_in_event(&mut after, batch)
            .map_err(|_| EngineFault::ZoneChange)?;
        *self.effect_ids = after
            .effects()
            .next_ids(self.effect_ids.len())
            .map_err(|_| EngineFault::EffectIdentity)?
            .into_iter();
        let id = self.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        let record = super::exile_record::source_holder(
            &self.engine.pack,
            self.ability.definition,
            &self.ability.source,
        )
        .and_then(|holder| super::exile_record::entries(&self.engine.state, holder, &[exiled]));
        let mut mutations = vec![MagicEventKind::EffectCreated(Box::new(EffectState {
            id,
            game: self.engine.state.active_game_id(),
            flow: Some(self.engine.active_flow_id()),
            source: RulesSource::Object(self.ability.source.clone()),
            controller: Some(self.ability.controller),
            created_at: self.engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: self.ability.program,
            kind: EffectKind::Scheduled(ScheduledEffect {
                operation: super::champion::OPERATION,
                event_kind: super::champion::RULE,
                armed_at: self.engine.state.next_event,
                tracked: vec![ObjectReference::Live(exiled)],
            }),
            captured: vec![TypedValue::AbilityDefinition(self.ability.definition)],
        }))];
        mutations.extend(record);
        Ok(mutations)
    }

    fn movement_event(&self, movement: ZoneChangeBatch) -> MagicEventKind {
        MagicEventKind::ZoneChanged(movement)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) fn assert_support() {
    tests::targeted_link_returns_only_after_the_leave_trigger_and_replays();
}
