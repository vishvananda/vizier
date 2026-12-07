//! Per-ballot outcomes use all votes, never just the leaders of a tally.
use vizier_engine::voting::{Voting, VotingError};

pub(super) fn per_ballot_outcomes_preserve_minority_voter_order_and_multiplicity() {
    let mut ballots = Voting::new(vec![20, 20, 40, 30], vec!["alpha", "beta"]).unwrap();
    assert_eq!(ballots.voters_for(&"alpha"), Err(VotingError::Incomplete));
    for (voter, choice) in [(20, "beta"), (20, "beta"), (40, "alpha")] {
        ballots.cast(&voter, choice).unwrap();
    }
    assert_eq!(ballots.voters_for(&"beta"), Err(VotingError::Incomplete));
    let (voters, choices, answers) = ballots.into_parts();
    let mut restored = Voting::from_parts(voters, choices, answers).unwrap();
    restored.cast(&30, "beta").unwrap();
    assert_eq!(restored.tally().unwrap().strict_winner(), Some(&"beta"));
    assert_eq!(restored.voters_for(&"alpha").unwrap(), [&40]);
    assert_eq!(restored.voters_for(&"beta").unwrap(), [&20, &20, &30]);
    assert!(restored.voters_for(&"foreign").unwrap().is_empty());
}

pub(super) fn tied_and_unanimous_ballots_execute_only_the_cast_alternatives() {
    for (choices, alpha, beta) in [([1, 2], vec![&7], vec![&9]), ([1, 1], vec![&7, &9], vec![])] {
        let mut ballots = Voting::new(vec![7, 9], vec![1, 2, 3]).unwrap();
        ballots.cast(&7, choices[0]).unwrap();
        ballots.cast(&9, choices[1]).unwrap();
        assert_eq!(ballots.voters_for(&1).unwrap(), alpha);
        assert_eq!(ballots.voters_for(&2).unwrap(), beta);
        assert!(ballots.voters_for(&3).unwrap().is_empty());
    }
    let empty = Voting::<u8, u8>::new(vec![], vec![1, 2]).unwrap();
    assert!(empty.voters_for(&1).unwrap().is_empty());
}
