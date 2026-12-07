//! Translate a case's group answer without submitting a partial engine decision.
use super::super::Driver;
use crate::ComplianceError;
use vizier_magic::{MagicEngine, PendingTargetGroup, Target, TargetSelection};
use vizier_protocol::vizier::test::compliance::v1 as proto;

/// A flat list can answer one target per modal group in a single case action.
/// Lists within a single bounded group retain their ordinary multi-target meaning.
pub(super) fn selections(
    driver: &Driver,
    engine: &MagicEngine,
    groups: &[PendingTargetGroup],
    occurrence: usize,
    value: Option<&proto::Value>,
) -> Result<Option<Vec<TargetSelection>>, ComplianceError> {
    if occurrence == 0
        && groups.len() > 1
        && groups
            .iter()
            .all(|group| group.minimum == 1 && group.maximum == 1)
        && let Some(proto::value::Kind::List(list)) = value.and_then(|value| value.kind.as_ref())
        && list.values.len() == groups.len()
    {
        return groups
            .iter()
            .zip(&list.values)
            .map(|(group, value)| selection(driver, engine, group, Some(value)))
            .collect::<Result<Option<Vec<_>>, _>>();
    }
    selection(driver, engine, &groups[occurrence], value)
        .map(|selection| selection.map(|selection| vec![selection]))
}

pub(super) fn selection(
    driver: &Driver,
    engine: &MagicEngine,
    group: &PendingTargetGroup,
    value: Option<&proto::Value>,
) -> Result<Option<TargetSelection>, ComplianceError> {
    let mut targets = Vec::new();
    let mut divisions = Vec::new();
    match value.and_then(|value| value.kind.as_ref()) {
        Some(proto::value::Kind::Division(division)) => {
            for entry in &division.values {
                targets.push(target(driver, engine, entry.recipient.as_ref())?);
                divisions.push(entry.amount);
            }
        }
        Some(proto::value::Kind::List(list)) => {
            for value in &list.values {
                targets.push(target(driver, engine, Some(value))?);
            }
        }
        _ => targets.push(target(driver, engine, value)?),
    }
    let count =
        u32::try_from(targets.len()).map_err(|_| ComplianceError::invalid("too many targets"))?;
    if count < group.minimum
        || count > group.maximum
        || targets
            .iter()
            .any(|target| !group.legal_targets.contains(target))
    {
        return Ok(None);
    }
    Ok(Some(TargetSelection {
        group_id: group.id,
        targets,
        divisions,
    }))
}

fn target(
    driver: &Driver,
    engine: &MagicEngine,
    value: Option<&proto::Value>,
) -> Result<Target, ComplianceError> {
    match value.and_then(|value| value.kind.as_ref()) {
        Some(proto::value::Kind::Player(player)) => driver
            .players
            .get(player)
            .copied()
            .map(Target::Player)
            .ok_or_else(|| ComplianceError::invalid(format!("unknown player {player}"))),
        Some(proto::value::Kind::Object(alias)) => {
            Ok(Target::Object(driver.object(engine, alias)?))
        }
        _ => Err(ComplianceError::invalid(
            "target choice requires a player, object or list",
        )),
    }
}
