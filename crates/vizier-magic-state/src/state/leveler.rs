//! Level-symbol abilities depend on level counters of the current incarnation.
use super::{CurrentCharacteristics, ObjectRole, ObjectState};
use vizier_content_magic::{AbilityTrait, DefinitionCatalog};

pub fn filter_abilities(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    let count = object
        .counters
        .get(&crate::counter_kind::kind_id(
            vizier_content_magic::CounterKind::Level,
        ))
        .map_or(0, |value| value.get());
    current.abilities.retain(|id| {
        catalog.ability(*id).is_some_and(|ability| {
            ability.traits.iter().all(|value| {
                if let AbilityTrait::LevelRange { minimum, maximum } = value {
                    matches!(object.role, ObjectRole::Permanent(_))
                        && contains(count, *minimum, *maximum)
                } else {
                    true
                }
            })
        })
    });
}
fn contains(count: i64, minimum: u32, maximum: Option<u32>) -> bool {
    count >= i64::from(minimum) && maximum.is_none_or(|maximum| count <= i64::from(maximum))
}
#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    pub fn level_bands_are_inclusive_and_unbounded() {
        for (count, expected) in [(0, false), (1, true), (3, true), (4, false)] {
            assert_eq!(super::contains(count, 1, Some(3)), expected);
        }
        assert!(!super::contains(3, 4, None));
        assert!(super::contains(4, 4, None));
        assert!(super::contains(i64::MAX, 4, None));
    }
}
