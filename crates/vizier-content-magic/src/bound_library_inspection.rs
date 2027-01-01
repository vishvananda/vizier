//! Bind an observed top window as the candidate set for a resolving choice.

use vizier_rules::{
    ActionKind, LibrarySelectionPolicy, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, RegionKind,
    Register, SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType, choice_prefix::read_only,
};

use crate::{
    bound_inspection_filter::{self, InspectionFilter},
    bound_library_search::SelectionBinding,
};

/// The registers of a window size that the program computes when the
/// instruction is applied (rule 608.2h). The observation reads
/// `requested - excess` cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComputedWindow {
    pub requested: Register,
    pub excess: Register,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InspectedSelection {
    /// The number of inspected cards. For a computed window this is only the
    /// bound of each set.
    pub inspected_count: u16,
    pub computed: Option<ComputedWindow>,
    pub maximum: u16,
    pub require_count: bool,
    pub filter: InspectionFilter,
    pub battlefield_eligibility: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InspectionDomain {
    pub region: Register,
    pub objects: Register,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SelectionInputs {
    pub count: Option<Register>,
    pub hand_eligibility: bool,
}

impl InspectedSelection {
    /// Expose the observation registers to later instructions when needed.
    #[must_use]
    pub fn prefix(
        &self,
        viewer: Register,
        owner: Register,
        result: Register,
        first: u16,
        domain: Option<InspectionDomain>,
    ) -> Option<Vec<Operation>> {
        self.prefix_with_inputs(
            viewer,
            owner,
            result,
            first,
            domain,
            SelectionInputs::default(),
        )
    }

    /// Read the choice cap from a prior resolution expression when supplied.
    /// Its verified item bound remains the largest possible answer.
    #[must_use]
    pub fn prefix_with_inputs(
        &self,
        viewer: Register,
        owner: Register,
        result: Register,
        first: u16,
        domain: Option<InspectionDomain>,
        inputs: SelectionInputs,
    ) -> Option<Vec<Operation>> {
        if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&self.inspected_count)
            || !(1..=self.inspected_count).contains(&self.maximum)
            || (self.computed.is_some() && self.inspected_count != MAXIMUM_BOUNDED_ITEMS)
        {
            return None;
        }
        first.checked_add(5)?;
        let InspectionDomain {
            region,
            objects: observed,
        } = domain.unwrap_or_else(|| InspectionDomain {
            region: Register::new(first, ValueType::Region),
            objects: Register::new(first + 2, ValueType::ObjectSet),
        });
        let inspected = Register::new(first + 1, ValueType::Int);
        let count = inputs
            .count
            .unwrap_or(Register::new(first + 3, ValueType::Int));
        let mut operations = vec![
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Library,
                owner: Some(owner),
            },
            match self.computed {
                None => Operation::ConstInt {
                    out: inspected,
                    value: i64::from(self.inspected_count),
                },
                Some(window) => Operation::CheckedSubtract {
                    out: inspected,
                    left: window.requested,
                    right: window.excess,
                },
            },
            Operation::Select {
                out: observed,
                selector: SelectorKind::TopObjectsInRegion,
                inputs: vec![region, inspected],
                maximum: self.inspected_count,
            },
            Operation::ApplyAction {
                kind: ActionKind::InspectLibraryTop,
                inputs: vec![viewer, owner, observed],
                continuation_slot: None,
                item_bound: self.inspected_count,
            },
        ];
        if inputs.count.is_none() {
            operations.push(Operation::ConstInt {
                out: count,
                value: i64::from(self.maximum),
            });
        }
        let mut next = first + 4;
        let mut candidates =
            self.filter
                .emit(observed, self.inspected_count, &mut next, &mut operations)?;
        if self.battlefield_eligibility || inputs.hand_eligibility {
            if self.battlefield_eligibility && inputs.hand_eligibility {
                return None;
            }
            let (kind, region_owner) = if inputs.hand_eligibility {
                (RegionKind::Hand, Some(owner))
            } else {
                (RegionKind::Battlefield, None)
            };
            let destination = Register::new(next, ValueType::Region);
            let eligible = Register::new(next.checked_add(1)?, ValueType::ObjectSet);
            next = next.checked_add(2)?;
            operations.extend([
                Operation::ResolveRegion {
                    out: destination,
                    kind,
                    owner: region_owner,
                },
                Operation::Select {
                    out: eligible,
                    selector: SelectorKind::ObjectsInSetCanMoveToRegion,
                    inputs: vec![candidates, destination, viewer],
                    maximum: self.inspected_count,
                },
            ]);
            candidates = eligible;
        }
        SelectionBinding {
            chooser: viewer,
            owner,
            result,
            maximum: self.maximum,
            policy: LibrarySelectionPolicy {
                require_count: self.require_count,
                ordered: false,
            },
            slot: 0,
        }
        .emit(candidates, count, next, &mut operations)?;
        Some(operations)
    }
}

pub(crate) struct DecodedInspection<'a> {
    pub(crate) selection: InspectedSelection,
    pub(crate) domain: InspectionDomain,
    pub(crate) selected: Register,
    pub(crate) effects: &'a [Operation],
}

pub(crate) fn decode_prefix(
    operations: &[Operation],
    viewer: Register,
    owner: Register,
) -> Option<DecodedInspection<'_>> {
    // A computed window follows the reads that give its size.
    let start = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::InspectLibraryTop,
                    ..
                }
            )
        })?
        .checked_sub(3)?;
    let (leading, operations) = operations.split_at(start);
    let [
        Operation::ResolveRegion { out: region, .. },
        size,
        Operation::Select { out: observed, .. },
        Operation::ApplyAction { .. },
        Operation::ConstInt { value: count, .. },
        body @ ..,
    ] = operations
    else {
        return None;
    };
    let (look, inspected, computed) = match size {
        Operation::ConstInt { out, value } if leading.is_empty() => {
            (*out, u16::try_from(*value).ok()?, None)
        }
        Operation::CheckedSubtract { out, left, right } if leading.iter().all(read_only) => (
            *out,
            MAXIMUM_BOUNDED_ITEMS,
            Some(ComputedWindow {
                requested: *left,
                excess: *right,
            }),
        ),
        _ => return None,
    };
    let (filter, rest) = bound_inspection_filter::decode(body, *observed)?;
    let (battlefield_eligibility, rest) = match rest {
        [
            Operation::ResolveRegion {
                kind: RegionKind::Battlefield,
                ..
            },
            Operation::Select {
                selector: SelectorKind::ObjectsInSetCanMoveToRegion,
                ..
            },
            rest @ ..,
        ] => (true, rest),
        rest => (false, rest),
    };
    let (require_count, rest) = match rest {
        [
            Operation::ConstBool {
                value: require_count,
                ..
            },
            Operation::ConstBool { value: false, .. },
            rest @ ..,
        ] => (*require_count, rest),
        rest => (false, rest),
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::BindLibrarySelection,
            ..
        },
        Operation::LoadCapture {
            out: selected,
            capture_tag: SELECTED_OBJECTS_CAPTURE,
        },
        effects @ ..,
    ] = rest
    else {
        return None;
    };
    let selection = InspectedSelection {
        inspected_count: inspected,
        computed,
        maximum: u16::try_from(*count).ok()?,
        require_count,
        filter,
        battlefield_eligibility,
    };
    let domain = InspectionDomain {
        region: *region,
        objects: *observed,
    };
    let prefix = selection.prefix(
        viewer,
        owner,
        *selected,
        look.index.checked_sub(1)?,
        Some(domain),
    )?;
    (operations.get(..operations.len() - effects.len())? == prefix).then_some(DecodedInspection {
        selection,
        domain,
        selected: *selected,
        effects,
    })
}

/// Inspect an optional public reveal of the exact chosen set.
pub(crate) fn reveal(effects: &[Operation], selected: Register) -> (bool, &[Operation]) {
    match effects {
        [
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: revealed,
            },
            rest @ ..,
        ] if inputs.is_empty() && revealed.as_slice() == [selected, *viewers] => (true, rest),
        rest => (false, rest),
    }
}
