use crate::CharacteristicCount;

pub(crate) fn source_controller_hand_size_uses_a_new_round_trip_tag() {
    let count = CharacteristicCount::SourceControllerHandSize;
    assert_eq!(count.runtime_tag(), 55);
    assert_eq!(CharacteristicCount::from_runtime_tag(55), Some(count));
}
