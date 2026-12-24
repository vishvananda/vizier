use super::vocabulary::{characteristic_subtype_name, characteristic_subtype_tag};

pub(crate) fn spirit_characteristic_subtype_round_trips_with_new_stable_tag() {
    assert_eq!(characteristic_subtype_tag("Spirit"), Some(16));
    assert_eq!(characteristic_subtype_name(16), Some("Spirit"));
    assert_eq!(characteristic_subtype_name(15), Some("Detective"));
}

pub(crate) fn symbiote_characteristic_subtype_round_trips_with_new_stable_tag() {
    assert_eq!(characteristic_subtype_tag("Symbiote"), Some(33));
    assert_eq!(characteristic_subtype_name(33), Some("Symbiote"));
    assert_eq!(characteristic_subtype_name(30), Some("Ooze"));
    assert_eq!(characteristic_subtype_name(999_999), None);
}
