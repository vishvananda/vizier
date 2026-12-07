//! A neutral additional-cost contract: alternatives remain independent per payment.
#[cfg(test)]
pub(crate) mod tests {
    use vizier_engine::cost_options::CombinationRules;
    use vizier_engine::cost_options::combine_repeated;
    struct Costs;
    impl CombinationRules for Costs {
        type Cost = Vec<i8>;
        type Choice = i8;
        type Error = &'static str;
        fn combine(&self, base: &Vec<i8>, choice: &i8) -> Result<Option<Vec<i8>>, Self::Error> {
            match choice {
                -1 => Ok(None),
                -2 => Err("refused"),
                value => {
                    let mut cost = base.clone();
                    cost.push(*value);
                    Ok(Some(cost))
                }
            }
        }
    }
    pub(crate) fn repeated_options_preserve_independent_choices_and_zero_election() {
        assert_eq!(
            combine_repeated(&Costs, vec![vec![9]], &[1, 2], 0),
            Ok(vec![vec![9]])
        );
        assert_eq!(
            combine_repeated(&Costs, vec![vec![9]], &[1, 2], 2),
            Ok(vec![
                vec![9, 1, 1],
                vec![9, 1, 2],
                vec![9, 2, 1],
                vec![9, 2, 2]
            ])
        );
        assert_eq!(
            combine_repeated(&Costs, vec![vec![]], &[1, -1], 2),
            Ok(vec![vec![1, 1]])
        );
        assert_eq!(
            combine_repeated(&Costs, vec![vec![]], &[1, -2], 2),
            Err("refused")
        );
    }
}
