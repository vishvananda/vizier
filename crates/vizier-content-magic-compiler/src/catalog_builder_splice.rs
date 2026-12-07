use super::{CatalogAssembler, CatalogError, costs, registry_id};
use crate::compiler_splice::{SpliceQualificationSpec, SpliceSpec};
use vizier_content_magic::{SpliceDefinition, SpliceQualification};

pub(super) fn add(
    catalog: &mut CatalogAssembler,
    specs: &[SpliceSpec],
) -> Result<Vec<SpliceDefinition>, CatalogError> {
    specs
        .iter()
        .map(|spec| {
            let qualification = match &spec.qualification {
                SpliceQualificationSpec::CardTypes(types) => SpliceQualification::CardTypes(
                    types
                        .iter()
                        .map(|kind| registry_id(&catalog.registries().card_types, kind))
                        .collect::<Result<_, _>>()?,
                ),
                SpliceQualificationSpec::Subtype(subtype) => SpliceQualification::Subtype(
                    registry_id(&catalog.registries().subtypes, subtype)?,
                ),
            };
            let cost = costs::add_typed_mana_cost(catalog, Some(&spec.mana_cost))?
                .ok_or(CatalogError::InvalidReference)?;
            Ok(SpliceDefinition {
                qualification,
                cost,
                additional_costs: super::additional_cost::lower_costs(
                    &spec.additional_costs,
                    catalog.registries(),
                )?,
            })
        })
        .collect()
}
