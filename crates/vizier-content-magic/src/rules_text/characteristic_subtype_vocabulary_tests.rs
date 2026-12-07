use super::{characteristic_subtype_name, characteristic_subtype_tag};

pub(crate) fn newly_supported_characteristic_subtypes_roundtrip_without_moving_existing_tags() {
    for (name, tag) in [("Ooze", 30), ("Beast", 31), ("Flagbearer", 32), ("Elk", 34)] {
        assert_eq!(characteristic_subtype_tag(name), Some(tag));
        assert_eq!(characteristic_subtype_name(tag), Some(name));
    }

    for (name, tag) in [("Golem", 1), ("Giant", 19)] {
        assert_eq!(characteristic_subtype_tag(name), Some(tag));
        assert_eq!(characteristic_subtype_name(tag), Some(name));
    }
}
