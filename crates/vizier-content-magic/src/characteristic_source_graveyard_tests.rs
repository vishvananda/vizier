use crate::CharacteristicCount;

pub(crate) fn source_controller_graveyard_cards_have_a_stable_runtime_tag() {
    let count = CharacteristicCount::SourceControllerGraveyardCards;
    assert_eq!(count.runtime_tag(), 56);
    assert_eq!(CharacteristicCount::from_runtime_tag(56), Some(count));
    assert_eq!(CharacteristicCount::from_runtime_tag(58), None);
    assert_eq!(
        CharacteristicCount::from_runtime_tag(53),
        Some(CharacteristicCount::AllGraveyardCardTypes)
    );
}
