use super::{characteristic_subtype_name, characteristic_subtype_tag};

pub(crate) fn assert_elemental_uses_the_next_characteristic_subtype_tag() {
    assert_eq!(characteristic_subtype_tag("Elemental"), Some(27));
    assert_eq!(characteristic_subtype_name(27), Some("Elemental"));
}
