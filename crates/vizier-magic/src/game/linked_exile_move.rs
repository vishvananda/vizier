//! Magic storage hooks for the shared source-bound relocation procedure.
use super::{
    Duration, EffectId, EffectKind, EffectKindId, EffectState, EngineFault, MagicEngine,
    MagicEventKind, ObjectReference, ObjectRole, RegionPlacement, RelationEndpoint, RelationKind,
    RuleTag, RulesSource, ScheduledEffect, StackAbilityState, TargetRef, TypedValue,
    ZoneChangeRequest, ZoneKind,
};

pub(super) fn begin_group(
    engine: &MagicEngine,
    effect_ids: &mut std::vec::IntoIter<EffectId>,
    ability: &StackAbilityState,
    target: &TargetRef,
    include_attached_auras: bool,
    marker: (RuleTag, EffectKindId, bool),
) -> Result<Vec<MagicEventKind>, EngineFault> {
    vizier_engine::temporary_move::plan(
        &mut LinkedMove {
            engine,
            effect_ids,
            ability,
            target,
            include_attached_auras,
            event_kind: marker.0,
            operation: marker.1,
        },
        marker.2,
    )
}

struct LinkedMove<'a> {
    engine: &'a MagicEngine,
    effect_ids: &'a mut std::vec::IntoIter<EffectId>,
    ability: &'a StackAbilityState,
    target: &'a TargetRef,
    include_attached_auras: bool,
    event_kind: RuleTag,
    operation: EffectKindId,
}

impl vizier_engine::temporary_move::TemporaryMoveHooks for LinkedMove<'_> {
    type Movement = crate::state::ZoneChangeBatch;
    type Event = MagicEventKind;
    type Error = EngineFault;

    fn retain_without_source(&self) -> bool {
        self.operation == super::delayed::OPERATION && self.event_kind == super::delayed::RULE
    }

    fn source_present(&self) -> bool {
        matches!(&self.ability.source, ObjectReference::Live(source)
            if matches!(self.engine.state.objects().get(*source).map(|object| &object.role),
                Some(ObjectRole::Permanent(_))))
    }

    fn relocate(&self) -> Result<Option<Self::Movement>, EngineFault> {
        let target = &crate::game::object_target(self.target)?;
        if !matches!(
            self.engine
                .state
                .objects()
                .get(*target)
                .map(|object| &object.role),
            Some(ObjectRole::Permanent(_))
        ) {
            return Ok(None);
        }
        let mut group = vec![*target];
        let mut auras = self
            .engine
            .state
            .relations()
            .iter()
            .filter_map(|(_, relation)| {
                let (RelationKind::Attachment, RelationEndpoint::Object(aura)) =
                    (relation.kind, relation.from)
                else {
                    return None;
                };
                if relation.to != RelationEndpoint::Object(*target) {
                    return None;
                }
                let definition = self.engine.card_definition(aura)?;
                self.engine.pack.is_aura(definition).then_some(aura)
            })
            .filter(|_| self.include_attached_auras)
            .collect::<Vec<_>>();
        auras.sort_unstable();
        group.extend(auras);

        let requests = group
            .iter()
            .map(|object| {
                ZoneChangeRequest::move_to(
                    *object,
                    self.engine.state.active_game_id(),
                    self.engine.location(ZoneKind::Exile, None),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
            })
            .collect::<Vec<_>>();
        let batch = self
            .engine
            .zone_batch(&requests)
            .map_err(|_| EngineFault::ZoneChange)?;
        Ok(Some(batch))
    }

    fn retain(&mut self, batch: &Self::Movement) -> Result<Vec<MagicEventKind>, EngineFault> {
        let Some(primary_lki) = batch.transitions.first().map(|value| value.last_known.id) else {
            return Err(EngineFault::ZoneChange);
        };
        let tracked = batch
            .transitions
            .iter()
            .map(|transition| {
                // A token cannot return after leaving the battlefield. Keep
                // its departed identity so a group still has the same primary
                // object, including after the token in exile ceases to exist.
                if transition.last_known.object.is_token() {
                    return Ok(ObjectReference::LastKnown(transition.last_known.id));
                }
                transition
                    .successors
                    .first()
                    .map(|successor| ObjectReference::Live(successor.object.id))
                    .ok_or(EngineFault::ZoneChange)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut after_exile = self.engine.state.clone();
        crate::state::apply_zone_change_batch_in_event(&mut after_exile, batch)
            .map_err(|_| EngineFault::ZoneChange)?;
        *self.effect_ids = after_exile
            .effects()
            .next_ids(self.effect_ids.len())
            .map_err(|_| EngineFault::EffectIdentity)?
            .into_iter();
        let mut mutations = Vec::new();
        let marker = self.effect_ids.next().ok_or(EngineFault::EffectIdentity)?;
        mutations.push(MagicEventKind::EffectCreated(EffectState {
            id: marker,
            game: self.engine.state.active_game_id(),
            flow: Some(self.engine.active_flow_id()),
            source: RulesSource::Object(self.ability.source.clone()),
            controller: Some(self.ability.controller),
            created_at: self.engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: self.ability.program,
            kind: EffectKind::Scheduled(ScheduledEffect {
                operation: self.operation,
                event_kind: self.event_kind,
                armed_at: self.engine.state.next_event,
                tracked,
            }),
            captured: vec![TypedValue::Object(ObjectReference::LastKnown(primary_lki))],
        }));
        Ok(mutations)
    }

    fn movement_event(&self, batch: Self::Movement) -> MagicEventKind {
        MagicEventKind::ZoneChanged(batch)
    }
}
