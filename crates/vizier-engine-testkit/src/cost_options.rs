//! Contract for repeated combinations, independent of a game or mana vocabulary.
use vizier_engine::cost_options::{CombinationRules, combine_repeated};
struct Rules;
impl CombinationRules for Rules {
    type Cost = Vec<u8>;
    type Choice = u8;
    type Error = &'static str;
    fn combine(&self, base: &Vec<u8>, choice: &u8) -> Result<Option<Vec<u8>>, Self::Error> {
        if *choice == 255 {
            return Err("invalid choice");
        }
        if *choice == 0 {
            return Ok(None);
        }
        let mut result = base.clone();
        result.push(*choice);
        Ok(Some(result))
    }
}
pub(crate) fn repeated_cost_options_preserve_each_election_and_zero_identity() {
    assert_eq!(
        combine_repeated(&Rules, vec![vec![9]], &[1, 2], 0),
        Ok(vec![vec![9]])
    );
    assert_eq!(
        combine_repeated(&Rules, vec![vec![9]], &[1, 2], 2),
        Ok(vec![
            vec![9, 1, 1],
            vec![9, 1, 2],
            vec![9, 2, 1],
            vec![9, 2, 2]
        ])
    );
    assert_eq!(
        combine_repeated(&Rules, vec![vec![]], &[0, 3], 3),
        Ok(vec![vec![3, 3, 3]])
    );
    assert_eq!(
        combine_repeated(&Rules, vec![vec![]], &[0], u32::MAX),
        Ok(vec![])
    );
    assert_eq!(
        combine_repeated(&Rules, vec![vec![]], &[1, 255], 2),
        Err("invalid choice")
    );
}
