//! Private codec for a finite object-selection request.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    WireError, decode_object_id, decode_player, encode_object_id, encode_player, required,
};
use crate::state::{EvaluationRequest, ObjectSelectionInstruction, SelectionTest};
use vizier_protocol::vizier::mtg::private::v2 as private;
use vizier_rules::SelectionSetTest;

pub(super) fn encode(request: &ObjectSelectionInstruction) -> private::evaluation_request::Kind {
    private::evaluation_request::Kind::ObjectSelection(private::EvaluationObjectSelection {
        player: Some(encode_player(request.player)),
        candidates: request
            .candidates
            .iter()
            .copied()
            .map(encode_object_id)
            .collect(),
        count: u32::from(request.count),
        library_search: request.library_owner.is_some(),
        require_count: request.policy.require_count,
        ordered: request.policy.ordered,
        library_owner: request
            .library_owner
            .filter(|owner| *owner != request.player)
            .map(encode_player),
        by_chance: request.by_chance,
        search: request.search,
        set_test: request.test.as_ref().map_or(0, |test| {
            u32::try_from(code(test).code().unsigned_abs()).unwrap_or(u32::MAX)
        }),
        set_bound: request.test.as_ref().map_or(0, |test| match test {
            SelectionTest::TotalAtMost { bound, .. } | SelectionTest::AtLeast(bound) => *bound,
            SelectionTest::DifferentNames
            | SelectionTest::DifferentControllers
            | SelectionTest::DifferentOwners
            | SelectionTest::DifferentNumber(_)
            | SelectionTest::OneForEach(_) => 0,
        }),
        set_groups: request
            .test
            .as_ref()
            .map_or_else(Vec::new, |test| match test {
                SelectionTest::OneForEach(groups) => groups
                    .iter()
                    .map(|group| private::EvaluationObjectGroup {
                        objects: group.iter().copied().map(encode_object_id).collect(),
                    })
                    .collect(),
                SelectionTest::DifferentNames
                | SelectionTest::DifferentControllers
                | SelectionTest::DifferentOwners
                | SelectionTest::AtLeast(_)
                | SelectionTest::DifferentNumber(_)
                | SelectionTest::TotalAtMost { .. } => Vec::new(),
            }),
    })
}

fn code(test: &SelectionTest) -> SelectionSetTest {
    match test {
        SelectionTest::DifferentNames => SelectionSetTest::DifferentNames,
        SelectionTest::DifferentControllers => SelectionSetTest::DifferentControllers,
        SelectionTest::DifferentOwners => SelectionSetTest::DifferentOwners,
        SelectionTest::AtLeast(_) => SelectionSetTest::AtLeast,
        SelectionTest::DifferentNumber(number) => SelectionSetTest::DifferentNumber(*number),
        SelectionTest::TotalAtMost { number, .. } => SelectionSetTest::TotalAtMost(*number),
        SelectionTest::OneForEach(_) => SelectionSetTest::OneForEach,
    }
}

/// The test of the stored fields. An unknown code and a field that its test
/// does not read are refused.
fn decode_test(
    code: u32,
    bound: i64,
    groups: Vec<private::EvaluationObjectGroup>,
) -> Result<Option<SelectionTest>, WireError> {
    let test = match code {
        0 => None,
        code => {
            Some(SelectionSetTest::from_code(i64::from(code)).ok_or_else(super::super::invalid)?)
        }
    };
    if (bound != 0 && !matches!(test, Some(SelectionSetTest::TotalAtMost(_))))
        || (test == Some(SelectionSetTest::OneForEach)) == groups.is_empty()
    {
        return Err(super::super::invalid());
    }
    let Some(test) = test else {
        return Ok(None);
    };
    Ok(Some(match test {
        SelectionSetTest::DifferentNames => SelectionTest::DifferentNames,
        SelectionSetTest::DifferentControllers => SelectionTest::DifferentControllers,
        SelectionSetTest::DifferentOwners => SelectionTest::DifferentOwners,
        SelectionSetTest::AtLeast => SelectionTest::AtLeast(bound),
        SelectionSetTest::DifferentNumber(number) => SelectionTest::DifferentNumber(number),
        SelectionSetTest::TotalAtMost(number) => SelectionTest::TotalAtMost { number, bound },
        SelectionSetTest::OneForEach => SelectionTest::OneForEach(
            groups
                .into_iter()
                .map(|group| {
                    group
                        .objects
                        .into_iter()
                        .map(decode_object_id)
                        .collect::<Result<_, _>>()
                })
                .collect::<Result<_, _>>()?,
        ),
    }))
}

pub(super) fn decode(
    request: private::EvaluationObjectSelection,
) -> Result<EvaluationRequest, WireError> {
    let player = decode_player(required(request.player, "object_selection.player")?);
    let library_owner = match (request.library_search, request.library_owner) {
        (true, Some(owner)) => Some(decode_player(owner)),
        (true, None) => Some(player),
        (false, None) => None,
        (false, Some(_)) => return Err(super::super::invalid()),
    };
    // A random draw takes its full count and has no order or search.
    if request.by_chance && (library_owner.is_some() || !request.require_count || request.ordered) {
        return Err(super::super::invalid());
    }
    if request.search && library_owner.is_none() {
        return Err(super::super::invalid());
    }
    Ok(EvaluationRequest::ObjectSelection(
        ObjectSelectionInstruction {
            player,
            candidates: request
                .candidates
                .into_iter()
                .map(decode_object_id)
                .collect::<Result<_, _>>()?,
            count: u16::try_from(request.count).map_err(|_| super::super::invalid())?,
            library_owner,
            policy: vizier_rules::LibrarySelectionPolicy {
                require_count: request.require_count,
                ordered: request.ordered,
            },
            by_chance: request.by_chance,
            search: request.search,
            test: decode_test(request.set_test, request.set_bound, request.set_groups)?,
        },
    ))
}
