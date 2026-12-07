//! Filtered, mandatory hidden-region selection contracts.
use vizier_engine::search_selection::{SelectionRules, can_finish, candidates};
struct Rules;
impl SelectionRules<u32> for Rules {
    type Error = &'static str;
    fn eligible(&self, object: u32) -> Result<bool, Self::Error> {
        if object == 99 {
            Err("query failed")
        } else {
            Ok(object.is_multiple_of(2))
        }
    }
}
/// Check filtering, mandatory bounds, and refusal of invalid choices and queries.
/// # Panics
/// Panics if filtered selection admits a foreign or duplicate identity.
pub fn check_filtered_mandatory_selection() {
    let domain = candidates(&Rules, [4, 1, 2, 4, 3]).unwrap();
    assert_eq!(domain, [2, 4]);
    assert!(!can_finish(&domain, &[], 1, 1));
    assert!(can_finish(&domain, &[4], 1, 1));
    assert!(!can_finish(&domain, &[1], 1, 1));
    assert!(!can_finish(&domain, &[2, 2], 2, 2));
    assert!(!can_finish(&domain, &[2, 4], 1, 1));
    assert!(can_finish(&domain, &[2, 4], 3, 3));
    assert!(can_finish::<u32>(&[], &[], 1, 1));
    assert_eq!(candidates(&Rules, [2, 99]), Err("query failed"));
}
