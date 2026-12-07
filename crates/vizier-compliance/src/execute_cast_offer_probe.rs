use super::player_view::{Boundary, ExecutionPath};
use super::{BuiltFixture, ComplianceError, Driver, proto};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_magic::MagicEngine;

const TAG: &str = "boundary:cast-offer-absence";

pub(super) fn action_index(
    input: &proto::ComplianceInput,
) -> Result<Option<usize>, ComplianceError> {
    let requested = input
        .header
        .as_ref()
        .is_some_and(|header| header.tags.iter().any(|tag| tag == TAG));
    if !requested {
        return Ok(None);
    }
    let casts = input
        .actions
        .iter()
        .enumerate()
        .filter_map(|(index, action)| {
            matches!(action.kind.as_ref(), Some(proto::action::Kind::Cast(_))).then_some(index)
        })
        .collect::<Vec<_>>();
    match casts.as_slice() {
        [index]
            if input.actions[*index + 1..].iter().all(|action| {
                matches!(action.kind.as_ref(), Some(proto::action::Kind::Runner(_)))
            }) =>
        {
            Ok(Some(*index))
        }
        _ => Err(ComplianceError::invalid(
            "cast-offer-absence probe requires exactly one cast action, as the final game action",
        )),
    }
}

pub(super) fn execution_path(
    input: &proto::ComplianceInput,
    root_order_audit: bool,
    path: ExecutionPath,
) -> Result<(ExecutionPath, Option<usize>), ComplianceError> {
    let index = action_index(input)?;
    let path = if root_order_audit || index.is_some() {
        ExecutionPath::PlayerView
    } else {
        path
    };
    Ok((path, index))
}

pub(super) fn at_boundary(
    index: usize,
    probe_index: Option<usize>,
    action: &proto::Action,
    fixture: &mut BuiltFixture,
    driver: &mut Driver,
) -> Result<bool, ComplianceError> {
    if probe_index != Some(index) {
        return Ok(false);
    }
    assert_unavailable(
        action,
        &fixture.engine,
        &driver.players,
        &fixture.objects,
        &mut driver.player_views,
    )?;
    Ok(true)
}

pub(super) fn assert_unavailable(
    action: &proto::Action,
    engine: &MagicEngine,
    players: &BTreeMap<String, PlayerId>,
    objects: &BTreeMap<String, ObjectId>,
    boundary: &mut Boundary,
) -> Result<(), ComplianceError> {
    let actor = action
        .actor
        .as_deref()
        .and_then(|name| players.get(name))
        .copied()
        .ok_or_else(|| ComplianceError::invalid("cast-offer-absence probe has no actor"))?;
    let Some(proto::action::Kind::Cast(cast)) = action.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "cast-offer-absence probe requires a cast action",
        ));
    };
    let alias = cast
        .source
        .as_ref()
        .and_then(|source| source.kind.as_ref())
        .and_then(|kind| match kind {
            proto::object_source_ref::Kind::Object(alias) => Some(alias),
            proto::object_source_ref::Kind::Definition(_) => None,
        })
        .ok_or_else(|| {
            ComplianceError::invalid("cast-offer-absence probe requires an object source")
        })?;
    let object = objects
        .get(alias)
        .copied()
        .ok_or_else(|| ComplianceError::invalid("cast-offer-absence probe object is unknown"))?;
    if boundary.cast_is_offered(engine, actor, object)? {
        return Err(ComplianceError::recipient_rejected(
            "PlayerView offered a cast with an impossible additional cost",
        ));
    }
    Ok(())
}
