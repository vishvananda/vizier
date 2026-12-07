use super::vocabulary::{characteristic_subtype_name, characteristic_subtype_tag};

pub(crate) fn angel_characteristic_subtype_has_a_stable_round_trip_tag() {
    let tag = characteristic_subtype_tag("Angel").expect("Angel is a supported subtype");
    assert_eq!(tag, 29);
    assert_eq!(characteristic_subtype_name(tag), Some("Angel"));
}
