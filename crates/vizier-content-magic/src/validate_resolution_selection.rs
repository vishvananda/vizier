use crate::{
    AbilityDefinition, DefinitionCatalog, ResolutionObjectDefinition,
    ResolutionPermanentSelectionDefinition, TargetPredicate, TriggerPlayer,
};

pub(super) fn valid(
    ability: &AbilityDefinition,
    selection: &ResolutionPermanentSelectionDefinition,
    catalog: &DefinitionCatalog,
) -> bool {
    selection
        .card_types
        .iter()
        .all(|card_type| catalog.registries.card_types.get(*card_type).is_some())
        && selection
            .required_subtypes
            .iter()
            .all(|subtype| catalog.registries.subtypes.get(*subtype).is_some())
        && matches!(
            selection.controller,
            None | Some(TriggerPlayer::AbilityController | TriggerPlayer::ActivePlayer)
        )
        && selection.creator.is_none_or(|creator| match creator {
            ResolutionObjectDefinition::Source => true,
            ResolutionObjectDefinition::TargetGroup(group) => group
                .checked_sub(1)
                .and_then(|index| ability.targets.get(usize::from(index)))
                .is_some_and(|target| {
                    target.minimum == 1
                        && target.maximum == 1
                        && !matches!(
                            target.predicate,
                            TargetPredicate::Any
                                | TargetPredicate::Player
                                | TargetPredicate::OpponentPlayer
                        )
                }),
        })
}
