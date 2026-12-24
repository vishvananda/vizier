use crate::{
    AbilityDefinition, AbilityZone, DefinitionCatalog, ResolutionObjectDefinition,
    ResolutionPermanentSelectionDefinition, SelectionPredicateDefinition, TargetOwnerRelation,
    TargetPredicate, TriggerPlayer,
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
        && selection.object.as_ref().is_none_or(|object| {
            crate::artifact::validate_matching_predicate(
                &object.predicate,
                &object.inputs,
                catalog.registries.subtypes.entries().len(),
            )
            .is_ok()
        })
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

/// The moves a card payment can make, and a predicate the engine can
/// evaluate for each card. The payer's own cards go to exile. An
/// opponent's exiled cards go to their owner's graveyard.
pub(super) fn valid_cards(
    zone: AbilityZone,
    owner: TargetOwnerRelation,
    destination: AbilityZone,
    object: Option<&SelectionPredicateDefinition>,
    catalog: &DefinitionCatalog,
) -> bool {
    matches!(
        (zone, owner, destination),
        (
            AbilityZone::Graveyard | AbilityZone::Hand,
            TargetOwnerRelation::SourceController,
            AbilityZone::Exile
        ) | (
            AbilityZone::Graveyard,
            TargetOwnerRelation::SourceController,
            AbilityZone::Hand | AbilityZone::Library
        ) | (
            AbilityZone::Exile,
            TargetOwnerRelation::OpponentOfSourceController,
            AbilityZone::Graveyard
        )
    ) && object.is_none_or(|object| {
        crate::artifact::validate_matching_predicate(
            &object.predicate,
            &object.inputs,
            catalog.registries.subtypes.entries().len(),
        )
        .is_ok()
    })
}
