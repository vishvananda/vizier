//! Static execution plans are prepared with the catalog and borrowed by queries.
use crate::{DefinitionCatalog, ProgramId, StaticOperation, StaticProgramError};

impl DefinitionCatalog {
    /// Returns the prepared operations by dense program ID. Unfinished authoring
    /// edits prepare their row on first use; neither path changes admission.
    /// # Errors
    /// Refuses an unknown program or a noncanonical static operation shape.
    pub fn static_operations(
        &self,
        id: ProgramId,
    ) -> Result<&[StaticOperation], StaticProgramError> {
        self.programs.static_operations(id)
    }

    pub(crate) fn prepare_static_operations(&self) {
        for ability in &self.abilities {
            for contribution in &ability.static_contributions {
                // Keep the decoder's refusal as well as successful plans. This
                // preparation does not replace the normal admission checks.
                let _ = self.static_operations(contribution.program);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_characteristic_definitions_match_single_program_decoder() {
        let catalog = crate::load_cardpack(include_bytes!(
            "../../../fixtures/cardpacks/supported-playtest.vzc"
        ))
        .unwrap()
        .catalog;
        let mut definitions = 0;
        let mut compound = 0;
        for (index, program) in catalog.programs.iter().enumerate() {
            let original = match crate::decode_static_operation(program) {
                Ok(operation @ StaticOperation::DefinePowerToughness { .. }) => Some(operation),
                _ => None,
            };
            let prepared =
                catalog.static_operations(ProgramId::from_index(u32::try_from(index).unwrap()));
            let actual = match prepared {
                Ok([operation @ StaticOperation::DefinePowerToughness { .. }]) => Some(operation),
                _ => None,
            };
            assert_eq!(actual, original.as_ref(), "program {index}");
            definitions += usize::from(actual.is_some());
            compound += usize::from(prepared.is_ok_and(|operations| operations.len() > 1));
        }
        assert!(definitions > 0, "exercise characteristic-defining programs");
        assert!(
            compound > 0,
            "compound plans must not become single definitions"
        );
    }

    #[test]
    fn decoded_static_plans_follow_shared_and_unique_table_edits() {
        let mut catalog = crate::load_cardpack(include_bytes!(
            "../../../fixtures/cardpacks/supported-playtest.vzc"
        ))
        .unwrap()
        .catalog;
        let program = catalog
            .programs
            .iter()
            .find(|program| crate::decode_static_operations(program).is_ok())
            .unwrap()
            .clone();
        catalog.programs = vec![program].into();
        let id = ProgramId::from_index(0);
        let expected = crate::decode_static_operations(&catalog.programs[0]);
        assert!(expected.is_ok());
        assert_eq!(
            catalog.static_operations(id),
            expected.as_deref().map_err(|error| *error)
        );
        assert_eq!(
            catalog.static_operations(id),
            expected.as_deref().map_err(|error| *error)
        );
        let mut edited = catalog.clone();
        assert_eq!(edited, catalog, "cache population is not content");
        assert_eq!(
            edited.static_operations(id),
            expected.as_deref().map_err(|error| *error)
        );
        assert!(std::ptr::eq(
            catalog.static_operations(id).unwrap(),
            edited.static_operations(id).unwrap(),
        ));
        edited.programs.append(&mut Vec::new());
        assert!(edited.programs.shares_storage(&catalog.programs));
        edited.programs.push(catalog.programs[0].clone());
        edited
            .programs
            .append(&mut vec![catalog.programs[0].clone()]);
        assert!(
            std::ptr::eq(
                catalog.static_operations(id).unwrap(),
                edited.static_operations(id).unwrap(),
            ),
            "appending preserves the decoded prefix without copying it"
        );
        assert!(edited.programs.extends(&catalog.programs));
        for index in [1, 2] {
            assert_eq!(
                edited.static_operations(ProgramId::from_index(index)),
                expected.as_deref().map_err(|error| *error)
            );
        }
        edited.programs[0].operations.clear();
        assert!(!edited.programs.extends(&catalog.programs));
        assert_eq!(
            edited.static_operations(id),
            crate::decode_static_operations(&edited.programs[0])
                .as_deref()
                .map_err(|error| *error)
        );
        assert!(edited.static_operations(id).is_err());
        assert_eq!(
            catalog.static_operations(id),
            expected.as_deref().map_err(|error| *error)
        );
        drop(catalog);
        edited.programs[0]
            .operations
            .push(vizier_rules::Operation::Return);
        assert_eq!(
            edited.static_operations(id),
            crate::decode_static_operations(&edited.programs[0])
                .as_deref()
                .map_err(|error| *error)
        );
        edited.programs.clear();
        assert!(edited.static_operations(id).is_err());
    }
}
