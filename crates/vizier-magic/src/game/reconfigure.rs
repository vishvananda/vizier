//! Reconfigure hooks into the existing attachment relation and characteristic owners.
use super::{MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    MagicEventKind, ObjectReference, ObjectRole, RelationEndpoint, RelationKind, RelationState,
    RulesSource, ZoneChangeRequest,
};
use vizier_core::ObjectId;
use vizier_engine::attachment::{AttachmentAccess, detach_source};

struct Access<'a>(&'a MagicEngine);
impl AttachmentAccess for Access<'_> {
    type Source = ObjectReference;
    type Relation = RelationState;
    type Removal = MagicEventKind;
    fn source_is_live(&self, source: &ObjectReference) -> bool {
        match source {
            ObjectReference::Live(id) => self.0.state.objects().get(*id).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)),
            ObjectReference::LastKnown(_) => false,
        }
    }
    fn attachments_from(&self, source: &ObjectReference) -> Vec<RelationState> {
        let ObjectReference::Live(source) = source else {
            return vec![];
        };
        self.0
            .state
            .relations()
            .iter()
            .filter(|(_, relation)| {
                relation.kind == RelationKind::Attachment
                    && relation.from == RelationEndpoint::Object(*source)
            })
            .map(|(_, relation)| relation.clone())
            .collect()
    }
    fn removal(&self, relation: RelationState) -> MagicEventKind {
        MagicEventKind::RelationRemoved {
            relation: relation.id,
            before: relation,
        }
    }
}

pub(super) fn detach_events(engine: &MagicEngine, source: &ObjectReference) -> Vec<MagicEventKind> {
    detach_source(&Access(engine), source)
}

pub(super) fn resolve_detach(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    source: ObjectReference,
) -> MagicOutcome {
    let mut before = vec![super::resolve::start_resolving(engine, object)];
    before.extend(detach_events(engine, &source));
    engine.commit_with_state_based_plan(
        meta,
        RulesSource::Object(source),
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            before,
            zone_change_batches: vec![vec![ZoneChangeRequest::retire(object)]],
            after: vec![super::resolve::stop_resolving(engine, object)],
            ..super::command::BoundaryPlan::default()
        },
        engine.priority_starter(),
    )
}

#[cfg(test)]
#[path = "reconfigure_tests.rs"]
pub(in crate::game) mod tests;
