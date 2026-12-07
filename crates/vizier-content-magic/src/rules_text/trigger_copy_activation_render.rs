//! Render only the validated activated-ability-copy trigger contract.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerActivationKindFilter,
    TriggerCapture, TriggerEventKind,
};
use vizier_rules::{ActionKind, Operation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("nonmana activation copy");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::AbilityActivated
        || trigger.activation_kind_filter != TriggerActivationKindFilter::NonMana
        || trigger.captures != [TriggerCapture::ActivatedStackAbility]
        || !matches!(
            program.operations.as_slice(),
            [
                Operation::ConstInt { value: 1, .. },
                Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject,
                    ..
                },
                Operation::Return
            ]
        )
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Whenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy.".into())])
}
