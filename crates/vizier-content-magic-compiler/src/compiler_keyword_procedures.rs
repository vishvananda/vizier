//! Register catalog captures for typed keyword procedures.

/// Register the typed captures of keyword procedures after their costs are interned.
pub(crate) fn register_capture(
    catalog: &mut vizier_content_magic::CatalogAssembler,
    spec: &crate::AbilitySpec,
    trigger: &mut Option<vizier_content_magic::TriggerDefinition>,
) -> Result<(), crate::CatalogError> {
    crate::compiler_conspire::register_capture(spec, trigger)?;
    crate::compiler_replicate::register_capture(catalog, spec, trigger)?;
    crate::compiler_squad::register_capture(catalog, spec, trigger)
}
