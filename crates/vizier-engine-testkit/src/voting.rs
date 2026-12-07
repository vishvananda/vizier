//! Ordered voting contracts using identities with no game vocabulary.

use vizier_engine::decision_batch::BatchError;
use vizier_engine::voting::{Voting, VotingError, starting_with};

pub(crate) fn ballots_start_with_the_designated_voter_and_retain_public_answers() {
    let voters = starting_with(&[30, 10, 50, 20], &50).unwrap();
    assert_eq!(voters, [50, 20, 30, 10]);
    let mut vote = Voting::new(voters, vec!["alpha", "beta", "gamma"]).unwrap();
    assert_eq!(vote.next_voter(), Some(&50));
    assert_eq!(vote.tally(), Err(VotingError::Incomplete));
    vote.cast(&50, "beta").unwrap();
    assert_eq!(
        vote.ballots().collect::<Vec<_>>(),
        vec![(&50, Some(&"beta")), (&20, None), (&30, None), (&10, None)]
    );
    assert_eq!(vote.next_voter(), Some(&20));
    let (voters, domain, answers) = vote.clone().into_parts();
    let mut restored = Voting::from_parts(voters, domain, answers).unwrap();
    assert_eq!(restored, vote);
    for (voter, answer) in [(20, "alpha"), (30, "beta"), (10, "gamma")] {
        vote.cast(&voter, answer).unwrap();
        restored.cast(&voter, answer).unwrap();
        assert_eq!(restored, vote);
    }
    assert!(vote.is_complete());
    assert_eq!(vote.next_voter(), None);
    assert_eq!(vote.tally().unwrap().strict_winner(), Some(&"beta"));
}

pub(crate) fn out_of_turn_invalid_and_repeated_votes_do_not_mutate_the_history() {
    let mut vote = Voting::new(vec![7, 3], vec![90, 80]).unwrap();
    let before = vote.clone();
    assert_eq!(vote.cast(&3, 90), Err(VotingError::WrongVoter));
    assert_eq!(vote, before);
    assert_eq!(
        vote.cast(&7, 99),
        Err(VotingError::Batch(BatchError::InvalidAnswer))
    );
    assert_eq!(vote, before);
    vote.cast(&7, 90).unwrap();
    let before = vote.clone();
    assert_eq!(vote.cast(&7, 80), Err(VotingError::WrongVoter));
    assert_eq!(vote, before);
    vote.cast(&3, 90).unwrap();
    let before = vote.clone();
    assert_eq!(
        vote.cast(&3, 80),
        Err(VotingError::Batch(BatchError::AlreadyAnswered))
    );
    assert_eq!(vote, before);
    assert_eq!(vote.tally().unwrap().counts(), [(&90, 2), (&80, 0)]);
}

pub(crate) fn all_and_only_positive_leaders_win_and_a_tie_has_no_strict_winner() {
    for (answers, expected, strict) in [
        (vec![1, 1, 1, 1], vec![1], Some(1)),
        (vec![1, 2, 1, 2], vec![1, 2], None),
        (vec![1, 2, 2, 3], vec![2], Some(2)),
        (vec![1, 2, 3, 3], vec![3], Some(3)),
        (vec![1, 2, 3], vec![1, 2, 3], None),
    ] {
        let voters = (0..answers.len()).collect::<Vec<_>>();
        let mut vote = Voting::new(voters.clone(), vec![0, 1, 2, 3, 4]).unwrap();
        for (voter, answer) in voters.iter().zip(answers) {
            vote.cast(voter, answer).unwrap();
        }
        let tally = vote.tally().unwrap();
        assert_eq!(tally.leaders().copied().collect::<Vec<_>>(), expected);
        assert_eq!(tally.strict_winner().copied(), strict);
    }
}

pub(crate) fn no_eligible_alternative_or_no_voters_never_invents_a_winner() {
    for (voters, alternatives) in [(vec![1, 2], vec![]), (vec![], vec![7, 8])] {
        let vote = Voting::new(voters, alternatives).unwrap();
        assert!(vote.is_complete());
        assert_eq!(vote.next_voter(), None);
        assert_eq!(vote.tally().unwrap().leaders().count(), 0);
        assert_eq!(vote.tally().unwrap().strict_winner(), None);
        let (voters, domain, answers) = vote.clone().into_parts();
        assert_eq!(Voting::from_parts(voters, domain, answers).unwrap(), vote);
    }
}

pub(crate) fn extra_ballot_slots_are_ordered_and_counted_individually() {
    let mut vote = Voting::new(vec![7, 7, 3, 9], vec![1, 2]).unwrap();
    vote.cast(&7, 1).unwrap();
    let prefix = vote.clone();
    assert_eq!(vote.cast(&3, 1), Err(VotingError::WrongVoter));
    assert_eq!(vote, prefix);
    vote.cast(&7, 2).unwrap();
    vote.cast(&3, 2).unwrap();
    vote.cast(&9, 1).unwrap();
    let tally = vote.tally().unwrap();
    assert_eq!(tally.counts(), [(&1, 2), (&2, 2)]);
    assert_eq!(tally.leaders().copied().collect::<Vec<_>>(), [1, 2]);
}

pub(crate) fn retained_votes_refuse_gaps_foreign_answers_and_malformed_domains() {
    for (voters, domain, answers, error) in [
        (
            vec![1, 2],
            vec![8],
            vec![None],
            VotingError::Batch(BatchError::Shape),
        ),
        (
            vec![1, 2],
            vec![8],
            vec![None, Some(8)],
            VotingError::Batch(BatchError::Order),
        ),
        (
            vec![1, 2],
            vec![8],
            vec![Some(9), None],
            VotingError::Batch(BatchError::InvalidAnswer),
        ),
        (
            vec![1],
            vec![8, 8],
            vec![None],
            VotingError::DuplicateAlternative,
        ),
        (
            vec![1],
            vec![],
            vec![None],
            VotingError::EmptyDomainWithBallots,
        ),
    ] {
        assert_eq!(Voting::from_parts(voters, domain, answers), Err(error));
    }
    assert_eq!(
        Voting::new(vec![1], vec![8, 8]),
        Err(VotingError::DuplicateAlternative)
    );
    assert_eq!(
        starting_with(&[1, 2], &3),
        Err(VotingError::MissingStartingVoter)
    );
    assert_eq!(
        starting_with(&[1, 2, 1], &1),
        Err(VotingError::DuplicateVoter)
    );
    assert_eq!(
        starting_with::<u8>(&[], &1),
        Err(VotingError::MissingStartingVoter)
    );
}
