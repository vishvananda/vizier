//! Amplify allocates a new choice tag without aliasing miracle's existing tag.
use super::{decode_object_group_choice_kind, encode_object_group_choice_kind};
use vizier_magic::ObjectGroupChoiceKind;

pub(crate) fn amplify_choice_tag_is_distinct_and_unknown_tags_are_refused() {
    for (kind, tag) in [
        (ObjectGroupChoiceKind::MiracleReveal, 9),
        (ObjectGroupChoiceKind::RevealHandCards, 10),
        (ObjectGroupChoiceKind::CommanderReturn, 11),
        (ObjectGroupChoiceKind::FaceUpHost, 12),
        (ObjectGroupChoiceKind::PlayerOrPlaneswalker, 13),
    ] {
        assert_eq!(encode_object_group_choice_kind(kind), tag);
        assert_eq!(
            decode_object_group_choice_kind(tag, "amplify.choice").unwrap(),
            kind
        );
    }
    for tag in [-1, 0, 14, i32::MAX] {
        assert!(decode_object_group_choice_kind(tag, "amplify.choice").is_err());
    }
}
