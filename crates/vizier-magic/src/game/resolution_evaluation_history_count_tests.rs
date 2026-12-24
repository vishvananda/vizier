//! Which earlier instructions make a count of the turn's moves wait for their
//! commit (rules 608.2c and 608.2i).
use super::can_record;
use vizier_rules::{
    ActionKind, HistoryEvent, HistoryZone, Operation, ProposalKind, Register, ValueType,
};

fn proposal(kind: ProposalKind) -> Operation {
    Operation::ProposeEvent {
        kind,
        inputs: Vec::new(),
    }
}

fn action(kind: ActionKind) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs: Vec::new(),
        continuation_slot: None,
        item_bound: 1,
    }
}

fn moved(from: Option<HistoryZone>, to: Option<HistoryZone>) -> HistoryEvent {
    HistoryEvent::Move {
        from,
        to,
        except: None,
    }
}

#[test]
fn an_instruction_that_can_make_the_counted_event_is_staged() {
    let died = moved(Some(HistoryZone::Battlefield), Some(HistoryZone::Graveyard));
    let to_graveyard = moved(None, Some(HistoryZone::Graveyard));
    for (operation, counted) in [
        (action(ActionKind::SacrificeObject), died),
        (action(ActionKind::SacrificeObject), HistoryEvent::Sacrifice),
        (action(ActionKind::DestroyObjects), died),
        (action(ActionKind::SearchRegion), to_graveyard),
        (proposal(ProposalKind::ZoneMove), to_graveyard),
        (proposal(ProposalKind::Discard), to_graveyard),
        (
            proposal(ProposalKind::Draw),
            moved(Some(HistoryZone::Library), None),
        ),
        (proposal(ProposalKind::CreateToken), HistoryEvent::Creation),
        (proposal(ProposalKind::Damage), HistoryEvent::DamageTaken),
    ] {
        assert!(can_record(&operation, counted), "{operation:?} {counted:?}");
    }
}

/// The near misses keep the path that they had.
#[test]
fn an_instruction_that_cannot_make_the_counted_event_is_not_staged() {
    let cast = moved(None, Some(HistoryZone::Stack));
    let constant = Operation::ConstInt {
        out: Register {
            index: 0,
            value_type: ValueType::Int,
        },
        value: 1,
    };
    for (operation, counted) in [
        (proposal(ProposalKind::Draw), cast),
        (proposal(ProposalKind::Discard), cast),
        (action(ActionKind::DestroyObjects), cast),
        (proposal(ProposalKind::Draw), HistoryEvent::Creation),
        (proposal(ProposalKind::LifeChange), moved(None, None)),
        (
            action(ActionKind::CreateContinuousEffect),
            moved(None, None),
        ),
        (action(ActionKind::SacrificeObject), HistoryEvent::Attack),
        (constant, moved(None, None)),
    ] {
        assert!(
            !can_record(&operation, counted),
            "{operation:?} {counted:?}"
        );
    }
}
