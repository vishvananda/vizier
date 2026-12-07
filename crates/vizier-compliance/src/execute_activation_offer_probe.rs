use super::player_view::ExecutionPath;
use super::{BuiltFixture, ComplianceError, Driver, proto};
use vizier_magic::MagicEngine;

const TAG: &str = "boundary:activation-offer-absence";

pub(super) fn action_index(
    input: &proto::ComplianceInput,
) -> Result<Option<usize>, ComplianceError> {
    if !input
        .header
        .as_ref()
        .is_some_and(|header| header.tags.iter().any(|tag| tag == TAG))
    {
        return Ok(None);
    }
    let activations = input
        .actions
        .iter()
        .enumerate()
        .filter_map(|(index, action)| {
            matches!(action.kind.as_ref(), Some(proto::action::Kind::Activate(_))).then_some(index)
        })
        .collect::<Vec<_>>();
    match activations.as_slice() {
        [index]
            if input.actions[*index + 1..].iter().all(|action| {
                matches!(action.kind.as_ref(), Some(proto::action::Kind::Runner(_)))
            }) =>
        {
            Ok(Some(*index))
        }
        _ => Err(ComplianceError::invalid(
            "activation-offer-absence probe requires exactly one activation as the final game action",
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
    assert_unavailable(action, &fixture.engine, driver)?;
    Ok(true)
}

fn assert_unavailable(
    action: &proto::Action,
    engine: &MagicEngine,
    driver: &mut Driver,
) -> Result<(), ComplianceError> {
    let actor = action
        .actor
        .as_deref()
        .and_then(|name| driver.players.get(name))
        .copied()
        .ok_or_else(|| ComplianceError::invalid("activation-offer-absence probe has no actor"))?;
    let Some(proto::action::Kind::Activate(activation)) = action.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "activation-offer-absence probe requires an activation",
        ));
    };
    let object = driver.object(engine, &activation.source)?;
    let Some(proto::ability_reference::Kind::Printed(printed)) = activation
        .ability
        .as_ref()
        .and_then(|ability| ability.kind.as_ref())
    else {
        return Err(ComplianceError::invalid(
            "activation-offer-absence probe requires a printed ability",
        ));
    };
    if printed.face.is_some() || printed.ordinal == 0 {
        return Err(ComplianceError::invalid(
            "activation-offer-absence probe requires a positive default-face ordinal",
        ));
    }
    let ordinal = printed.ordinal - 1;
    if driver
        .player_views
        .activated_ability_is_offered(engine, actor, object, ordinal)?
    {
        return Err(ComplianceError::recipient_rejected(
            "PlayerView offered an activation outside its executable payment route",
        ));
    }
    Ok(())
}
