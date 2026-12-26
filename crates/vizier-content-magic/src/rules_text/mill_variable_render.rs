//! Source-blind decoding of variable counted library moves.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("variable mill");
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if target.predicate != crate::TargetPredicate::Player || ability.activation.is_some() {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let twice = [false, true]
        .into_iter()
        .find(|twice| {
            let expected = vizier_content_text::top_region_move::program(
                vizier_content_text::IntegerOperand::Parameter,
                *twice,
                true,
                [
                    vizier_rules::RegionKind::Library,
                    vizier_rules::RegionKind::Graveyard,
                ],
                true,
            );
            expected == *program
        })
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text(if twice {
        "Target player mills twice X cards."
    } else {
        "Target player mills X cards."
    });
    Ok(output.finish())
}
