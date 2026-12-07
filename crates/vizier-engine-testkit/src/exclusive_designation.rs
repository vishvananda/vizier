//! Neutral unique-designation contract, including failed and repeated grants.
use std::convert::Infallible;
use vizier_engine::exclusive_designation::{ExclusiveDesignation, transfer};

struct Board {
    records: [Vec<u8>; 3],
    eligible: [bool; 3],
}

impl ExclusiveDesignation for Board {
    type Recipient = usize;
    type Record = u8;
    type Error = Infallible;
    fn recipients(&self) -> Vec<usize> {
        vec![0, 1, 2]
    }
    fn eligible(&self, player: usize) -> bool {
        self.eligible[player]
    }
    fn records(&self, player: usize) -> Vec<u8> {
        self.records[player].clone()
    }
    fn is_designation(&self, value: &u8) -> bool {
        *value == 1
    }
    fn new_record(&self, _: usize) -> Result<u8, Infallible> {
        Ok(1)
    }
}

pub(crate) fn transfer_preserves_other_records_and_is_unique_idempotent_and_eligible() {
    let mut board = Board {
        records: [vec![9, 1], vec![7], vec![]],
        eligible: [true, true, false],
    };
    let changes = transfer(&board, 1).unwrap();
    assert_eq!(changes.len(), 2);
    for change in changes {
        board.records[change.recipient] = change.after;
    }
    assert_eq!(board.records, [vec![9], vec![7, 1], vec![]]);
    assert!(transfer(&board, 1).unwrap().is_empty());
    assert!(transfer(&board, 2).unwrap().is_empty());
    assert!(transfer(&board, 3).unwrap().is_empty());
}

mod acquisition {
    //! Unique-holder procedure contracts without any game's designation vocabulary.
    use vizier_engine::exclusive_designation::{ExclusiveDesignationHooks, take};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Proposal {
        Holder(Option<u8>, u8),
        Taken(u8),
    }

    #[derive(Default)]
    struct Hooks {
        holder: Option<u8>,
        invalid_storage: bool,
        fail_holder: bool,
        fail_taken: bool,
        proposals: Vec<Proposal>,
    }

    impl ExclusiveDesignationHooks for Hooks {
        type Participant = u8;
        type Error = ();

        fn validate_recipient(&self, recipient: u8) -> Result<(), ()> {
            if recipient < 2 { Ok(()) } else { Err(()) }
        }

        fn holder(&self) -> Result<Option<u8>, ()> {
            if self.invalid_storage {
                Err(())
            } else {
                Ok(self.holder)
            }
        }

        fn propose_holder(&mut self, before: Option<u8>, after: u8) -> Result<(), ()> {
            if self.fail_holder {
                return Err(());
            }
            assert_eq!(self.holder, before);
            self.proposals.push(Proposal::Holder(before, after));
            self.holder = Some(after);
            Ok(())
        }

        fn propose_taken(&mut self, recipient: u8) -> Result<(), ()> {
            if self.fail_taken {
                return Err(());
            }
            assert_eq!(self.holder, Some(recipient));
            self.proposals.push(Proposal::Taken(recipient));
            Ok(())
        }
    }

    pub(crate) fn acquiring_transferring_and_retaking_keep_one_holder_and_repeat_consequences() {
        let mut hooks = Hooks::default();
        assert_eq!(take(&mut hooks, 0), Ok(true));
        assert_eq!(take(&mut hooks, 1), Ok(true));
        assert_eq!(take(&mut hooks, 1), Ok(false));
        assert_eq!(hooks.holder, Some(1));
        assert_eq!(
            hooks.proposals,
            [
                Proposal::Holder(None, 0),
                Proposal::Taken(0),
                Proposal::Holder(Some(0), 1),
                Proposal::Taken(1),
                Proposal::Taken(1),
            ]
        );
    }

    pub(crate) fn invalid_recipients_and_storage_are_rejected_before_any_proposals() {
        let mut hooks = Hooks::default();
        assert_eq!(take(&mut hooks, 2), Err(()));
        assert!(hooks.proposals.is_empty());
        hooks.invalid_storage = true;
        assert_eq!(take(&mut hooks, 0), Err(()));
        assert!(hooks.proposals.is_empty());
    }

    pub(crate) fn a_failed_holder_change_cannot_propose_acquisition_consequences() {
        let mut hooks = Hooks {
            holder: Some(0),
            fail_holder: true,
            ..Hooks::default()
        };
        assert_eq!(take(&mut hooks, 1), Err(()));
        assert_eq!(hooks.holder, Some(0));
        assert!(hooks.proposals.is_empty());
    }

    pub(crate) fn a_failed_consequence_is_returned_for_transaction_rollback() {
        let mut hooks = Hooks {
            fail_taken: true,
            ..Hooks::default()
        };
        assert_eq!(take(&mut hooks, 1), Err(()));
        assert_eq!(hooks.proposals, [Proposal::Holder(None, 1)]);
        // The caller discards this staged holder proposal with the failed plan.
    }
}
pub(crate) use acquisition::*;
