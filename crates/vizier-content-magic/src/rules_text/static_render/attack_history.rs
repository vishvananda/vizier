use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, UntapRestrictionSubject};

use super::super::fragments::{TokenBuilder, attached_subject, object_subject};
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    _ability: &AbilityDefinition,
    subject: UntapRestrictionSubject,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    let mut output = TokenBuilder::default();
    match subject {
        UntapRestrictionSubject::SourceIfAttackedDuringControllersLastTurn => {
            output.extend(object_subject(catalog, face, true));
            output.text(
                " doesn't untap during your untap step if it attacked during your last turn.",
            );
        }
        UntapRestrictionSubject::AttachedObjectIfAttackedDuringControllersLastTurn => {
            let attached = match attached_subject(catalog, face, true) {
                Ok(attached) => attached,
                Err(error) => return Some(Err(error)),
            };
            output.extend(attached);
            output.text(
                " doesn't untap during its controller's untap step if it attacked during its controller's last turn.",
            );
        }
        _ => return None,
    }
    Some(Ok(output.finish()))
}
