use crate::{DefinitionCatalog, StaticObjectRelation, StaticOperation, StaticSelectorDefinition};

use super::super::fragments::TokenBuilder;
use super::super::static_render::static_subject;
use super::super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
    operations: &[StaticOperation],
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    if selector.object_relation != StaticObjectRelation::AttachedToSource {
        return Ok(None);
    }
    let (operations, ignore) = match operations.split_last() {
        Some((StaticOperation::AllowControllerIgnoreAttachedRestrictions { sacrifice }, lock)) => {
            (lock, Some(*sacrifice))
        }
        _ => (operations, None),
    };
    let suffix = if operations == [StaticOperation::CantAttack] {
        " can't attack."
    } else if operations == [StaticOperation::CantActivateAbilities] {
        "'s activated abilities can't be activated."
    } else if operations == [StaticOperation::CantAttack, StaticOperation::CantBlock] {
        " can't attack or block."
    } else if operations
        == [
            StaticOperation::CantAttack,
            StaticOperation::CantBlock,
            StaticOperation::CantActivateAbilities,
        ]
    {
        " can't attack or block, and its activated abilities can't be activated."
    } else {
        return Ok(None);
    };
    let (subject, _) = static_subject(catalog, Some(selector), true)?;
    let mut output = TokenBuilder::default();
    output.extend(subject);
    output.text(suffix);
    if let Some(sacrifice) = ignore {
        output.text(if sacrifice {
            " That creature's controller may sacrifice a permanent of their choice for that player to ignore this effect until end of turn."
        } else {
            " Its controller may exile three cards from their graveyard for that player to ignore this effect until end of turn."
        });
    }
    Ok(Some(output.finish()))
}
