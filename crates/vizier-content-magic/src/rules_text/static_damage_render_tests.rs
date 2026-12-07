use super::super::super::token::RulesTextToken;
use super::{
    render_unrestricted_attached_object_and_source_prevention,
    render_unrestricted_damage_by_attached_object,
};

pub(super) fn assert_unrestricted_attached_object_prevention_renders_both_damage_directions() {
    assert_eq!(
        render_unrestricted_damage_by_attached_object(vec![RulesTextToken::Text(
            "enchanted creature".to_owned(),
        )]),
        vec![RulesTextToken::Text(
            "Prevent all damage that would be dealt by enchanted creature.".to_owned(),
        )]
    );
    assert_eq!(
        render_unrestricted_attached_object_and_source_prevention(vec![RulesTextToken::Text(
            "enchanted creature".to_owned(),
        )]),
        vec![RulesTextToken::Text(
            "Prevent all damage that would be dealt to and dealt by enchanted creature.".to_owned(),
        )]
    );
}
