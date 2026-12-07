use std::collections::BTreeMap;

use vizier_magic::MagicEngine;
use vizier_magic::state::{ObjectLineageId, ObjectRole, ZoneKind};

use crate::ComplianceError;

pub(super) fn token_lineages(engine: &MagicEngine) -> Vec<ObjectLineageId> {
    engine
        .state()
        .objects()
        .iter()
        .filter_map(|(_, object)| object.is_token().then_some(object.provenance.lineage))
        .collect()
}

pub(super) fn register(
    lineages: &mut BTreeMap<String, ObjectLineageId>,
    engine: &MagicEngine,
    alias: &str,
    before: &[ObjectLineageId],
) -> Result<(), ComplianceError> {
    if lineages.contains_key(alias) {
        return Err(ComplianceError::invalid(format!(
            "created object alias {alias} is already in use"
        )));
    }
    let mut created = token_lineages(engine)
        .into_iter()
        .filter(|lineage| !before.contains(lineage));
    let lineage = created
        .next()
        .ok_or_else(|| ComplianceError::fault("activation did not create the aliased token"))?;
    if created.next().is_some() {
        return Err(ComplianceError::invalid(
            "creating aliases require an activation that creates exactly one token",
        ));
    }
    lineages.insert(alias.to_owned(), lineage);
    Ok(())
}

pub(super) fn register_stack_ability(
    lineages: &mut BTreeMap<String, ObjectLineageId>,
    engine: &MagicEngine,
    alias: &str,
    source: vizier_core::ObjectId,
) -> Result<(), ComplianceError> {
    if lineages.contains_key(alias) {
        return Err(ComplianceError::invalid(format!(
            "created object alias {alias} is already in use"
        )));
    }
    let lineage = engine
        .state()
        .objects()
        .iter()
        .filter_map(|(_, object)| {
            let ObjectRole::StackAbility(ability) = &object.role else {
                return None;
            };
            let region = engine
                .state()
                .root_instance()
                .regions
                .get(object.location.region)?;
            (region.kind == ZoneKind::Stack
                && engine.object_reference_incarnation(&ability.source) == Some(source))
            .then_some((object.created_at, object.provenance.lineage))
        })
        .max_by_key(|(created_at, _)| *created_at)
        .map(|(_, lineage)| lineage)
        .ok_or_else(|| {
            ComplianceError::fault("activation did not create the aliased stack ability")
        })?;
    lineages.insert(alias.to_owned(), lineage);
    Ok(())
}
