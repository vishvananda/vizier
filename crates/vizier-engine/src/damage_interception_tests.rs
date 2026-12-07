use super::{Choice, Rules, advance, resume};
use std::collections::{BTreeSet, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    key: u8,
    recipient: u8,
    priority: u8,
    equivalence: u8,
    cancels: Option<u8>,
}

impl Candidate {
    fn new(key: u8, recipient: u8) -> Self {
        Self {
            key,
            recipient,
            priority: 0,
            equivalence: key,
            cancels: None,
        }
    }
}

struct Fixture {
    effects: Vec<Candidate>,
    consumed: BTreeSet<u8>,
    answers: VecDeque<u8>,
    applied: Vec<u8>,
    requests: Vec<u8>,
    fail: Option<u8>,
    reoffer: bool,
}

impl Fixture {
    fn new(effects: Vec<Candidate>) -> Self {
        Self {
            effects,
            consumed: BTreeSet::new(),
            answers: VecDeque::new(),
            applied: Vec::new(),
            requests: Vec::new(),
            fail: None,
            reoffer: false,
        }
    }
}

impl Rules for Fixture {
    type Candidate = Candidate;
    type Key = u8;
    type Affected = u8;
    type Priority = u8;
    type Player = u8;
    type Error = &'static str;

    fn candidates(&mut self) -> Result<Vec<Candidate>, Self::Error> {
        Ok(self
            .effects
            .iter()
            .filter(|c| self.reoffer || !self.consumed.contains(&c.key))
            .cloned()
            .collect())
    }
    fn key(candidate: &Candidate) -> u8 {
        candidate.key
    }
    fn affected(candidate: &Candidate) -> u8 {
        candidate.recipient
    }
    fn priority(candidate: &Candidate) -> u8 {
        candidate.priority
    }
    fn players(&self) -> Vec<u8> {
        vec![7, 2]
    }
    fn chooser(&self, affected: u8, _: &[&Candidate]) -> Option<u8> {
        Some(affected)
    }
    fn equivalent(&self, left: &Candidate, right: &Candidate) -> bool {
        left.equivalence == right.equivalence
    }
    fn consumed(&self) -> &BTreeSet<u8> {
        &self.consumed
    }
    fn consumed_mut(&mut self) -> &mut BTreeSet<u8> {
        &mut self.consumed
    }
    fn choose(&mut self, affected: u8, _: &[&Candidate]) -> Result<Option<u8>, Self::Error> {
        self.requests.push(affected);
        Ok(self.answers.pop_front())
    }
    fn apply(&mut self, candidate: &Candidate) -> Result<(), Self::Error> {
        if self.fail == Some(candidate.key) {
            return Err("application failed");
        }
        self.applied.push(candidate.key);
        if let Some(canceled) = candidate.cancels {
            self.effects.retain(|c| c.key != canceled);
        }
        Ok(())
    }
    fn invalid_choice(&self) -> Self::Error {
        "invalid choice"
    }
}

#[test]
fn suspends_in_player_order_and_preserves_candidate_order() {
    let mut fixture = Fixture::new(vec![
        Candidate::new(1, 2),
        Candidate::new(2, 2),
        Candidate::new(4, 7),
        Candidate::new(3, 7),
    ]);
    assert_eq!(
        advance(&mut fixture),
        Ok(Some(Choice {
            affected: 7,
            candidates: vec![Candidate::new(4, 7), Candidate::new(3, 7)]
        }))
    );
    assert!(fixture.applied.is_empty());
    fixture.answers.push_back(3);
    assert_eq!(advance(&mut fixture).unwrap().unwrap().affected, 2);
    assert_eq!(fixture.applied, [3]);
    fixture.answers.push_back(2);
    assert_eq!(advance(&mut fixture), Ok(None));
    assert_eq!(fixture.applied, [3, 2, 1, 4]);
    assert_eq!(fixture.consumed.len(), 4);
}

#[test]
fn equivalent_effects_use_priority_then_identity_without_requesting_choices() {
    let mut effects = vec![
        Candidate::new(3, 7),
        Candidate::new(1, 7),
        Candidate::new(2, 7),
    ];
    for effect in &mut effects {
        effect.equivalence = 0;
    }
    effects[0].priority = 1;
    let mut fixture = Fixture::new(effects);
    assert_eq!(advance(&mut fixture), Ok(None));
    assert_eq!(fixture.applied, [1, 2, 3]);
    assert!(fixture.requests.is_empty());
}

#[test]
fn rederivation_removes_effects_invalidated_by_previous_application() {
    let mut first = Candidate::new(1, 7);
    first.cancels = Some(2);
    let mut fixture = Fixture::new(vec![first, Candidate::new(2, 7)]);
    fixture.answers.push_back(1);
    assert_eq!(advance(&mut fixture), Ok(None));
    assert_eq!(fixture.applied, [1]);
    assert_eq!(fixture.consumed, BTreeSet::from([1]));
}

#[test]
fn answer_for_another_recipient_is_refused_before_application() {
    let mut fixture = Fixture::new(vec![
        Candidate::new(1, 7),
        Candidate::new(2, 7),
        Candidate::new(3, 2),
    ]);
    fixture.answers.push_back(3);
    assert_eq!(advance(&mut fixture), Err("invalid choice"));
    assert!(fixture.applied.is_empty());
    assert!(fixture.consumed.is_empty());
}

#[test]
fn failed_application_does_not_consume_identity_or_apply_later_effects() {
    let mut fixture = Fixture::new(vec![Candidate::new(1, 7), Candidate::new(2, 2)]);
    fixture.fail = Some(1);
    assert_eq!(advance(&mut fixture), Err("application failed"));
    assert!(fixture.applied.is_empty());
    assert!(fixture.consumed.is_empty());
}

#[test]
fn reoffering_consumed_effect_is_refused_instead_of_reapplying_it() {
    let mut fixture = Fixture::new(vec![Candidate::new(1, 7)]);
    fixture.reoffer = true;
    assert_eq!(advance(&mut fixture), Err("invalid choice"));
    assert_eq!(fixture.applied, [1]);
}

#[test]
fn retained_batch_resumes_after_its_applied_prefix_without_repeating_effects() {
    let mut fixture = Fixture::new(vec![
        Candidate::new(1, 7),
        Candidate::new(2, 7),
        Candidate::new(3, 7),
    ]);
    let mut applied = 0;
    let next = resume(&mut fixture, &[1], &mut applied).unwrap().unwrap();
    assert_eq!(
        next.candidates.iter().map(|c| c.key).collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(applied, 1);
    assert_eq!(fixture.applied, [1]);
    assert_eq!(resume(&mut fixture, &[1, 3], &mut applied), Ok(None));
    assert_eq!(applied, 2);
    assert_eq!(fixture.applied, [1, 3, 2]);
    assert!(
        fixture.requests.is_empty(),
        "retained answers bypass the external chooser"
    );
}

#[test]
fn retained_batch_refuses_unconsumed_prefixes_and_unused_trailing_answers() {
    for (answers, start) in [(vec![1], 1), (vec![], 1), (vec![1], 0)] {
        let mut fixture = Fixture::new(Vec::new());
        let mut applied = start;
        assert_eq!(
            resume(&mut fixture, &answers, &mut applied),
            Err("invalid choice")
        );
        assert_eq!(applied, start);
        assert!(fixture.applied.is_empty());
    }
}
