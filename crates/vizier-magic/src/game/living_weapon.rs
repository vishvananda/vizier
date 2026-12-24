//! Magic's hook for creating a creature and attaching the resolving source.
use super::{EngineFault, MagicEngine};
use crate::state::{MagicEventKind, ObjectReference, RulesSource};
use vizier_content_magic::TokenDefId;
use vizier_core::PlayerId;
use vizier_engine::creation_attachment::CreationAttachmentHooks;

struct Hooks<'a> {
    engine: &'a MagicEngine,
    source: &'a ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    pending: &'a [MagicEventKind],
}

impl CreationAttachmentHooks for Hooks<'_> {
    type Event = MagicEventKind;
    type Error = EngineFault;

    fn create(&self) -> Result<Vec<Self::Event>, Self::Error> {
        super::token_creation::plan_after(
            self.engine,
            self.source,
            self.controller,
            self.definition,
            1,
            self.pending,
        )
    }

    fn attach(&self, created: &[Self::Event]) -> Result<Vec<Self::Event>, Self::Error> {
        let ObjectReference::Live(source) = self.source else {
            return Ok(Vec::new());
        };
        // With several tokens the Equipment goes to one of them (rule 702.92).
        let Some(MagicEventKind::ObjectCreated { object, .. }) = created.first() else {
            return Err(EngineFault::Arena);
        };
        let (state, _) = self.engine.preview_initial_mutations(
            &self.engine.state,
            RulesSource::Object(self.source.clone()),
            crate::state::CauseRef::Rule(crate::state::RuleTag(7292)),
            vec![super::command::InitialMutation::Events(
                self.pending.iter().chain(created).cloned().collect(),
            )],
        )?;
        let mut preview = self.engine.clone();
        preview.state = state;
        if !super::attach_object::legal_equipment_attachment(&preview, *source, object.id) {
            return Ok(Vec::new());
        }
        let mut events = Vec::new();
        let relation = if let Some(old) = super::attached_object_move::attachment(&preview, *source)
        {
            let relation =
                super::attached_object_move::rehome_attachment(&preview, &old, *source, object.id)?;
            events.push(MagicEventKind::RelationRemoved {
                relation: old.id,
                before: old,
            });
            MagicEventKind::RelationCreated(relation)
        } else {
            super::aura_resolution::attachment_event(&preview, *source, object.id)?
        };
        events.push(relation);
        Ok(events)
    }
}

pub(super) fn plan(
    engine: &MagicEngine,
    source: &ObjectReference,
    controller: PlayerId,
    definition: TokenDefId,
    pending: &[MagicEventKind],
) -> Result<Vec<MagicEventKind>, EngineFault> {
    vizier_engine::creation_attachment::plan(&Hooks {
        engine,
        source,
        controller,
        definition,
        pending,
    })
}

#[cfg(test)]
#[path = "living_weapon_tests.rs"]
pub(in crate::game) mod tests;
