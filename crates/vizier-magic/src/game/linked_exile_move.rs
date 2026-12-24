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
            targets: Targets::One(target),
            include_attached_auras,
            event_kind: marker.0,
            operation: marker.1,
        },
        marker.2,
    )
}

/// What one procedure exiles.
pub(super) enum Targets<'a> {
    /// One permanent, with its attached Auras when the procedure asks.
    One(&'a TargetRef),
    /// Every permanent of a set, together.
    Set(&'a [ObjectReference]),
}

pub(super) struct LinkedMove<'a> {
    pub(super) engine: &'a MagicEngine,
    pub(super) effect_ids: &'a mut std::vec::IntoIter<EffectId>,
    pub(super) ability: &'a StackAbilityState,
    pub(super) targets: Targets<'a>,
    pub(super) include_attached_auras: bool,
    pub(super) event_kind: RuleTag,
    pub(super) operation: EffectKindId,
}

/// The zone that a member of a set leaves, and so returns to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Battlefield,
    Hand,
    Graveyard,
}

impl LinkedMove<'_> {
    /// A permanent that is not phased out, or a card of a hand or of a
    /// graveyard. No other object can be exiled by a set.
    fn origin(&self, object: vizier_core::ObjectId) -> Option<Origin> {
        let state = &self.engine.state;
        let object = state.objects().get(object)?;
        if let ObjectRole::Permanent(permanent) = &object.role {
            return (!permanent.phased_out).then_some(Origin::Battlefield);
        }
        if !matches!(object.role, ObjectRole::ZoneCard) {
            return None;
        }
        let kind = state
            .instances
            .get(object.game)?
            .regions
            .get(object.location.region)?
            .kind;
        if kind == ZoneKind::Hand {
            Some(Origin::Hand)
        } else if kind == ZoneKind::Graveyard {
            Some(Origin::Graveyard)
        } else {
            None
        }
    }

    /// The permanents that move, the announced one first. One visit of each
    /// member of a set and of each relation.
    fn group(&self) -> Result<Vec<vizier_core::ObjectId>, EngineFault> {
        let target = match self.targets {
            Targets::One(target) => crate::game::object_target(target)?,
            Targets::Set(members) => {
                let mut group = members
                    .iter()
                    .filter_map(|member| match member {
                        ObjectReference::Live(object) => Some(*object),
                        ObjectReference::LastKnown(_) => None,
                    })
                    .filter(|object| self.origin(*object).is_some())
                    .collect::<Vec<_>>();
                group.sort_unstable();
                group.dedup();
                // One marker returns its cards to one zone.
                if group
                    .windows(2)
                    .any(|pair| self.origin(pair[0]) != self.origin(pair[1]))
                {
                    return Err(EngineFault::InvalidResolutionEffect);
                }
                return Ok(group);
            }
        };
        if !matches!(
            self.engine
                .state
                .objects()
                .get(target)
                .map(|object| &object.role),
            Some(ObjectRole::Permanent(_))
        ) {
            return Ok(Vec::new());
        }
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
                if relation.to != RelationEndpoint::Object(target) {
                    return None;
                }
                let definition = self.engine.card_definition(aura)?;
                self.engine.pack.is_aura(definition).then_some(aura)
            })
            .filter(|_| self.include_attached_auras)
            .collect::<Vec<_>>();
        auras.sort_unstable();
        let mut group = vec![target];
        group.extend(auras);
        Ok(group)
    }
}

impl vizier_engine::temporary_move::TemporaryMoveHooks for LinkedMove<'_> {
    type Movement = crate::state::ZoneChangeBatch;
    type Event = MagicEventKind;
    type Error = EngineFault;

    fn retain_without_source(&self) -> bool {
        (self.operation == super::delayed::OPERATION && self.event_kind == super::delayed::RULE)
            || self.operation == super::MONARCH_EXILE_RETURN_OPERATION
    }

    fn source_present(&self) -> bool {
        matches!(&self.ability.source, ObjectReference::Live(source)
            if matches!(self.engine.state.objects().get(*source).map(|object| &object.role),
                Some(ObjectRole::Permanent(_))))
    }

    fn relocate(&self) -> Result<Option<Self::Movement>, EngineFault> {
        let group = self.group()?;
        if group.is_empty() {
            return Ok(None);
        }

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
        let exiled = tracked
            .iter()
            .zip(&batch.transitions)
            .filter(|(_, transition)| !transition.last_known.object.is_token())
            .filter_map(|(reference, _)| match reference {
                ObjectReference::Live(card) => Some(*card),
                ObjectReference::LastKnown(_) => None,
            })
            .collect::<Vec<_>>();
        let origin = batch
            .transitions
            .first()
            .and_then(|transition| self.origin(transition.old_object));
        let operation = if matches!(self.targets, Targets::Set(_)) {
            match origin {
                Some(Origin::Hand) => super::HAND_EXILE_RETURN_OPERATION,
                Some(Origin::Graveyard) => super::GRAVEYARD_EXILE_RETURN_OPERATION,
                Some(Origin::Battlefield) | None => self.operation,
            }
        } else {
            self.operation
        };
        let record = super::super::exile_record::source_holder(
            &self.engine.pack,
            self.ability.definition,
            &self.ability.source,
        )
        .and_then(|holder| {
            super::super::exile_record::entries(&self.engine.state, holder, &exiled)
        });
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
        mutations.push(MagicEventKind::EffectCreated(Box::new(EffectState {
            id: marker,
            game: self.engine.state.active_game_id(),
            flow: Some(self.engine.active_flow_id()),
            source: RulesSource::Object(self.ability.source.clone()),
            controller: Some(self.ability.controller),
            created_at: self.engine.state.next_timestamp,
            duration: Duration::Permanent,
            program: self.ability.program,
            kind: EffectKind::Scheduled(ScheduledEffect {
                operation,
                event_kind: self.event_kind,
                armed_at: self.engine.state.next_event,
                tracked,
            }),
            captured: vec![TypedValue::Object(ObjectReference::LastKnown(primary_lki))],
        })));
        mutations.extend(record);
        Ok(mutations)
    }

    fn movement_event(&self, batch: Self::Movement) -> MagicEventKind {
        MagicEventKind::ZoneChanged(batch)
    }
}
