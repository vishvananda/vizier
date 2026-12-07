//! Plan simultaneous movement and follow-ups for a selected object set.

use super::{CoreActionSink, CoreActionSource, EngineFault, RulesQuery};
use crate::game::draw::DrawInstruction;
use crate::game::evaluator::ObjectSetZoneChange;
use crate::state::{
    ArrivalControlLoss, ConditionalZoneMovePlan, ObjectReference, ObjectRole, RegionPlacement,
    TargetRef, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::AbilityDefId;

pub(super) fn plan(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    procedure: ObjectSetZoneChange,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    match procedure {
        ObjectSetZoneChange::Discard => {
            let mut requests = Vec::new();
            for object in objects {
                if let Some(request) = crate::game::discard_replacement::request(query, object)? {
                    requests.push(request);
                }
            }
            super::push_before(sink, requests)
        }
        ObjectSetZoneChange::ExileAndDraw => {
            exile_and_draw(query, objects, sink);
            Ok(())
        }
        ObjectSetZoneChange::BattlefieldArrivalsWithControlLoss { ability } => {
            move_to_battlefield_and_watch(query, source, objects, ability, sink)
        }
        // This operation needs a committed-arrival receipt and is admitted
        // only by the staged resolution owner, never this proposal-only path.
        ObjectSetZoneChange::ExileAndReturnAtNextEndStep { .. } => {
            Err(EngineFault::InvalidResolutionEffect)
        }
    }
}

fn exile_and_draw(
    query: RulesQuery<'_>,
    objects: &[ObjectReference],
    sink: &mut CoreActionSink<'_>,
) {
    let exile = query.location(ZoneKind::Exile, None);
    let mut requests = Vec::new();
    for reference in objects {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        let Some(controller) = query.controller(*object) else {
            continue;
        };
        if query.object(*object).is_none() {
            continue;
        }
        requests.push((
            ZoneChangeRequest::move_to(
                *object,
                query.address().game,
                exile,
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
            DrawInstruction {
                player: controller,
                count: 1,
                observation: None,
            },
        ));
    }
    if !requests.is_empty() {
        sink.conditional_zone_moves
            .push(ConditionalZoneMovePlan::BatchWithDraws { requests });
    }
}

fn move_to_battlefield_and_watch(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    objects: &[ObjectReference],
    ability: AbilityDefId,
    sink: &mut CoreActionSink<'_>,
) -> Result<(), EngineFault> {
    let destination = query.location(ZoneKind::Battlefield, None);
    let moves = objects
        .iter()
        .filter_map(|reference| match reference {
            ObjectReference::Live(object) => Some(crate::state::EvaluatedZoneMove::ordinary(
                TargetRef::Object(*object),
                destination,
                source.controller,
            )),
            ObjectReference::LastKnown(_) => None,
        })
        .collect();
    let requests = crate::game::zone_move::plan_batch(query, moves)?;
    if requests.is_empty() {
        return Ok(());
    }
    let catalog = query.pack.catalog();
    let linked = vizier_content_magic::damage_history_return::linked_sacrifice(catalog, ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    sink.conditional_zone_moves
        .push(ConditionalZoneMovePlan::BatchWithControlLoss {
            requests,
            watcher: ArrivalControlLoss {
                effect: sink.effect_ids.next().ok_or(EngineFault::EffectIdentity)?,
                source: source.source.clone(),
                controller: source.controller,
                program: source.program,
                ability: linked,
            },
        });
    Ok(())
}
