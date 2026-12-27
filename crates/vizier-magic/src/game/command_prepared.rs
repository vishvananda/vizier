//! Establish entry designations before entry triggers observe the new state.
use super::{BoundaryContext, CommittedEvent, EngineFault, EventTransaction};
use crate::state::{CauseRef, MagicEventKind, ObjectRole, TargetRef};
use vizier_core::EventSeq;

pub(super) fn stage_entries(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    mut parent: EventSeq,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let objects = match &event.kind {
        MagicEventKind::ZoneChanged(batch) => batch
            .transitions
            .iter()
            .flat_map(|transition| &transition.successors)
            .filter(|successor| matches!(successor.object.role, ObjectRole::Permanent(_)))
            .map(|successor| (successor.object.id, false))
            .collect::<Vec<_>>(),
        // A token copy has the ability too (rules 707.5 and 722.3a).
        MagicEventKind::ObjectCreated { object, .. }
            if matches!(object.role, ObjectRole::Permanent(_)) =>
        {
            vec![(object.id, false)]
        }
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            ..
        } if before.phased_out && !after.phased_out => vec![(*object, true)],
        _ => return Ok(Vec::new()),
    };
    let mut result = Vec::new();
    for (object, phase_in) in objects {
        let query =
            crate::game::query::RulesQuery::new(transaction.state(), context.pack, context.rules);
        let enters_prepared = phase_in
            && query.object(object).is_some_and(|object| {
                object
                    .designations
                    .iter()
                    .any(|d| d.kind == crate::state::PREPARED_DESIGNATION)
            })
            || !phase_in
                && query.current_characteristics(object).is_ok_and(|face| {
                    face.abilities.iter().any(|id| {
                        context
                            .pack
                            .catalog()
                            .ability(*id)
                            .and_then(|ability| ability.programs.replacement)
                            .and_then(|id| context.pack.catalog().program(id))
                            .is_some_and(|program| {
                                vizier_content_magic::decode_static_operation(program)
                                    == Ok(vizier_content_magic::StaticOperation::EntersPrepared)
                            })
                    })
                });
        if !enters_prepared {
            continue;
        }
        let mut mutations = Vec::new();
        let plan = if phase_in {
            crate::game::prepared::restore_copy
        } else {
            crate::game::prepared::plan
        };
        plan(
            transaction.state(),
            context.pack,
            context.rules,
            &TargetRef::Object(object),
            &mut mutations,
        )?;
        for kind in mutations {
            let prepared = super::boundary_event(
                transaction.state(),
                context.source.clone(),
                CauseRef::Event(parent),
                Some(parent),
                kind,
            );
            let (receipts, observed) = crate::game::control_continuity::acquisition::stage(
                transaction,
                context,
                &prepared,
            )?;
            context.observed_triggers.extend(observed);
            parent = receipts.last().unwrap_or(&prepared).sequence;
            result.push(prepared);
            result.extend(receipts);
        }
    }
    Ok(result)
}
