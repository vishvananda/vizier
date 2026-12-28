use vizier_content_magic::{AbilityDefId, AbilityKind};

use super::append_activated_abilities;

#[cfg_attr(test, test)]
pub(super) fn copies_each_activated_ability_instance() {
    let existing = AbilityDefId::from_index(4);
    let activated = AbilityDefId::from_index(3);
    let static_ability = AbilityDefId::from_index(2);
    let first_activated = AbilityDefId::from_index(1);
    let mut current = vizier_content_magic::TypeList::from([existing]);

    assert!(append_activated_abilities(
        &mut current,
        [
            (activated, AbilityKind::Activated),
            (static_ability, AbilityKind::Static),
            (activated, AbilityKind::Activated),
            (first_activated, AbilityKind::Activated),
        ],
    ));
    assert_eq!(current, [first_activated, activated, activated, existing]);
    assert!(append_activated_abilities(
        &mut current,
        [
            (activated, AbilityKind::Activated),
            (static_ability, AbilityKind::Static),
        ],
    ));
    assert_eq!(
        current,
        [first_activated, activated, activated, activated, existing]
    );
}
