//! A private library search binds an object set without moving or revealing it.

pub use crate::card_name_filter::NameFilter;
use crate::{DefinitionCatalog, RegionCardType, Supertype};
use vizier_rules::{
    ActionKind, CaptureKind, LibrarySelectionPolicy, MAXIMUM_BOUNDED_ITEMS,
    MAXIMUM_SUBTYPE_ALTERNATIVES, Operation, Program, QueryKind, RegionKind, Register,
    SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

#[path = "bound_library_mana_value.rs"]
mod mana_value;
pub(crate) use mana_value::decode as decode_mana_value;
pub use mana_value::{ManaValueBound, ManaValueComparison, ManaValueFilter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtypeFilter {
    AnyOf(Vec<String>),
    BasicLandType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchFilter {
    pub card_types: u8,
    pub exclude_card_types: bool,
    pub supertype: Option<Supertype>,
    pub exclude_supertype: bool,
    pub maximum: u16,
    pub policy: LibrarySelectionPolicy,
    pub subtypes: Option<SubtypeFilter>,
    pub names: Option<NameFilter>,
    pub mana_value: Option<ManaValueFilter>,
}

impl SearchFilter {
    #[must_use]
    pub fn prefix(
        &self,
        chooser: Register,
        owner: Register,
        result: Register,
        first: u16,
        chosen_x: Option<Register>,
        computed_count: Option<Register>,
    ) -> Option<Vec<Operation>> {
        let subtype_operands = match &self.subtypes {
            Some(SubtypeFilter::AnyOf(names))
                if (1..=MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&names.len()) =>
            {
                names.len()
            }
            Some(SubtypeFilter::AnyOf(_)) => return None,
            Some(SubtypeFilter::BasicLandType) | None => 0,
        };
        let subtype_end = first.checked_add(6 + u16::try_from(subtype_operands).ok()?)?;
        let next = if self.subtypes.is_some() {
            subtype_end.checked_add(1)?
        } else {
            subtype_end
        };
        let region = Register::new(first, ValueType::Region);
        let mask = Register::new(first + 1, ValueType::Int);
        let candidates = Register::new(first + 2, ValueType::ObjectSet);
        let qualifier = Register::new(first + 3, ValueType::Int);
        let filtered = Register::new(first + 4, ValueType::ObjectSet);
        let mut operations = vec![Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Library,
            owner: Some(owner),
        }];
        let (selector, inputs) = if self.card_types == 0 {
            (SelectorKind::ObjectsInRegion, vec![region])
        } else {
            operations.push(Operation::ConstInt {
                out: mask,
                value: i64::from(self.card_types),
            });
            let selector = if self.exclude_card_types {
                SelectorKind::ObjectsInRegionWithoutCardType
            } else {
                SelectorKind::ObjectsInRegionByCardType
            };
            (selector, vec![region, mask])
        };
        operations.push(Operation::Select {
            out: candidates,
            selector,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        let candidates = if let Some(supertype) = self.supertype {
            operations.extend([
                Operation::ConstInt {
                    out: qualifier,
                    value: supertype.runtime_tag(),
                },
                Operation::Select {
                    out: filtered,
                    selector: if self.exclude_supertype {
                        SelectorKind::ObjectsInSetWithoutSupertype
                    } else {
                        SelectorKind::ObjectsInSetWithSupertype
                    },
                    inputs: vec![candidates, qualifier],
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                },
            ]);
            filtered
        } else {
            candidates
        };
        let candidates = self.select_subtypes(first + 6, candidates, &mut operations);
        let (candidates, next) = if let Some(mana_value) = &self.mana_value {
            let filtered = mana_value.select_bounded(
                next,
                candidates,
                chosen_x,
                MAXIMUM_BOUNDED_ITEMS,
                &mut operations,
            )?;
            (filtered, filtered.index.checked_add(1)?)
        } else {
            (candidates, next)
        };
        let (candidates, next) = if let Some(names) = &self.names {
            let filtered = names.select(next, candidates, &mut operations)?;
            (filtered, filtered.index.checked_add(1)?)
        } else {
            (candidates, next)
        };
        let count = computed_count.unwrap_or_else(|| {
            let out = Register::new(first + 5, ValueType::Int);
            operations.push(Operation::ConstInt {
                out,
                value: i64::from(self.maximum),
            });
            out
        });
        SelectionBinding {
            chooser,
            owner,
            result,
            maximum: self.maximum,
            policy: self.policy,
            slot: 0,
        }
        .emit(candidates, count, next, &mut operations)?;
        Some(operations)
    }

    fn select_subtypes(
        &self,
        first: u16,
        candidates: Register,
        operations: &mut Vec<Operation>,
    ) -> Register {
        let mut inputs = vec![candidates];
        let mut next = first;
        let selector = match &self.subtypes {
            None => return candidates,
            Some(SubtypeFilter::BasicLandType) => SelectorKind::ObjectsInSetWithBasicLandType,
            Some(SubtypeFilter::AnyOf(names)) => {
                for name in names {
                    let subtype = Register::new(next, ValueType::Subtype);
                    operations.push(Operation::ConstSubtype {
                        out: subtype,
                        value: name.clone(),
                    });
                    inputs.push(subtype);
                    next += 1;
                }
                if names.len() == 1 {
                    SelectorKind::ObjectsInSetWithSubtype
                } else {
                    SelectorKind::ObjectsInSetWithAnySubtype
                }
            }
        };
        let out = Register::new(next, ValueType::ObjectSet);
        operations.push(Operation::Select {
            out,
            selector,
            inputs,
            maximum: MAXIMUM_BOUNDED_ITEMS,
        });
        out
    }

    pub fn card_types(&self) -> impl Iterator<Item = RegionCardType> {
        RegionCardType::ALL
            .into_iter()
            .filter(move |kind| self.card_types & kind.runtime_bit() != 0)
    }
}

pub(crate) struct SelectionBinding {
    pub(crate) chooser: Register,
    pub(crate) owner: Register,
    pub(crate) result: Register,
    pub(crate) maximum: u16,
    pub(crate) policy: LibrarySelectionPolicy,
    pub(crate) slot: u16,
}

impl SelectionBinding {
    pub(crate) fn emit(
        self,
        candidates: Register,
        count: Register,
        next: u16,
        operations: &mut Vec<Operation>,
    ) -> Option<()> {
        let mut inputs = vec![self.chooser, candidates, count];
        if self.owner != self.chooser || self.policy.require_count || self.policy.ordered {
            let require_count = Register::new(next, ValueType::Bool);
            let ordered = Register::new(next.checked_add(1)?, ValueType::Bool);
            operations.extend([
                Operation::ConstBool {
                    out: require_count,
                    value: self.policy.require_count,
                },
                Operation::ConstBool {
                    out: ordered,
                    value: self.policy.ordered,
                },
            ]);
            inputs.extend([require_count, ordered, self.owner]);
        }
        operations.extend([
            Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                continuation_slot: Some(self.slot),
                item_bound: self.maximum,
            },
            Operation::LoadCapture {
                out: self.result,
                capture_tag: SELECTED_OBJECTS_CAPTURE,
            },
        ]);
        Some(())
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SearchPlayers {
    pub controller: Register,
    pub target: Option<Register>,
    pub chooser: Register,
    pub owner: Register,
}

pub(crate) enum SearchQuantity<'a> {
    Fixed,
    AnnouncedX,
    CountObjects(&'a [Operation]),
}

pub(crate) struct DecodedSearch<'a> {
    pub filter: SearchFilter,
    pub quantity: SearchQuantity<'a>,
    pub players: SearchPlayers,
    pub objects: Register,
    pub effects: &'a [Operation],
}

#[must_use]
pub(crate) fn decode<'a>(
    catalog: &DefinitionCatalog,
    program: &'a Program,
) -> Option<DecodedSearch<'a>> {
    let (target_parameter, controller, chosen_x) = match program.parameters.as_slice() {
        [controller] => (None, *controller, None),
        [controller, chosen_x] if chosen_x.value_type == ValueType::Int => {
            (None, *controller, Some(*chosen_x))
        }
        [target, controller] if target.value_type == ValueType::Target => {
            (Some(*target), *controller, None)
        }
        [target, controller, chosen_x]
            if target.value_type == ValueType::Target && chosen_x.value_type == ValueType::Int =>
        {
            (Some(*target), *controller, Some(*chosen_x))
        }
        _ => return None,
    };
    let operations = match program.operations.as_slice() {
        [Operation::Capture { value, capture_tag }, rest @ ..]
            if *value == controller
                && program.captures.iter().any(|capture| {
                    capture.tag == *capture_tag && capture.kind == CaptureKind::ControllerAtCreation
                }) =>
        {
            rest
        }
        operations => operations,
    };
    let (target, operations) = match (target_parameter, operations) {
        (
            Some(parameter),
            [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::Query {
                    out,
                    kind: QueryKind::TargetController,
                    inputs,
                },
                rest @ ..,
            ],
        ) if *target == parameter && inputs.as_slice() == [parameter] => (Some(*out), rest),
        (None, rest) => (None, rest),
        _ => return None,
    };
    let (count_operations, operations) = split_count_prefix(operations)?;
    let [
        Operation::ResolveRegion {
            out: region,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        rest @ ..,
    ] = operations
    else {
        return None;
    };
    let (mask, exclude_card_types, rest) = match rest {
        [
            Operation::ConstInt { value: mask, .. },
            Operation::Select {
                selector:
                    selector @ (SelectorKind::ObjectsInRegionByCardType
                    | SelectorKind::ObjectsInRegionWithoutCardType),
                ..
            },
            rest @ ..,
        ] => (
            u8::try_from(*mask).ok()?,
            *selector == SelectorKind::ObjectsInRegionWithoutCardType,
            rest,
        ),
        [
            Operation::Select {
                selector: SelectorKind::ObjectsInRegion,
                ..
            },
            rest @ ..,
        ] => (0, false, rest),
        _ => return None,
    };
    let (supertype, exclude_supertype, rest) = match rest {
        [
            Operation::ConstInt { value, .. },
            Operation::Select {
                selector:
                    selector @ (SelectorKind::ObjectsInSetWithSupertype
                    | SelectorKind::ObjectsInSetWithoutSupertype),
                ..
            },
            rest @ ..,
        ] => (
            Some(Supertype::from_runtime_tag(*value)?),
            *selector == SelectorKind::ObjectsInSetWithoutSupertype,
            rest,
        ),
        _ => (None, false, rest),
    };
    let (subtypes, rest) = decode_subtypes(rest)?;
    let (mana_value, rest) = mana_value::decode(rest, chosen_x)?;
    let (names, rest) = crate::card_name_filter::decode(catalog, rest)?;
    let names = names.map(|(filter, _, _)| filter);
    let (fixed, rest) = match rest {
        [Operation::ConstInt { value, .. }, rest @ ..] => (Some(*value), rest),
        rest => (None, rest),
    };
    let (inputs, maximum, require_count, ordered, rest) = match rest {
        [
            Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                item_bound,
                ..
            },
            rest @ ..,
        ] => (inputs, *item_bound, false, false, rest),
        [
            Operation::ConstBool {
                value: require_count,
                ..
            },
            Operation::ConstBool { value: ordered, .. },
            Operation::ApplyAction {
                kind: ActionKind::BindLibrarySelection,
                inputs,
                item_bound,
                ..
            },
            rest @ ..,
        ] => (inputs, *item_bound, *require_count, *ordered, rest),
        _ => return None,
    };
    let [
        Operation::LoadCapture { out: result, .. },
        effects @ ..,
        Operation::Return,
    ] = rest
    else {
        return None;
    };
    let [chooser, _, count, ..] = inputs.as_slice() else {
        return None;
    };
    let chooser = *chooser;
    let quantity = match (fixed, count_operations) {
        (Some(fixed), []) if fixed == i64::from(maximum) => SearchQuantity::Fixed,
        (None, []) if Some(*count) == chosen_x => SearchQuantity::AnnouncedX,
        (
            None,
            [
                ..,
                Operation::Query {
                    out,
                    kind: QueryKind::ObjectSetSize,
                    ..
                },
            ],
        ) if out == count => SearchQuantity::CountObjects(count_operations),
        _ => return None,
    };
    if fixed.is_none() && maximum != MAXIMUM_BOUNDED_ITEMS {
        return None;
    }
    let filter = SearchFilter {
        card_types: mask,
        exclude_card_types,
        supertype,
        exclude_supertype,
        maximum,
        policy: LibrarySelectionPolicy {
            require_count,
            ordered,
        },
        subtypes,
        names,
        mana_value,
    };
    let uses_chosen_x = matches!(quantity, SearchQuantity::AnnouncedX)
        || filter
            .mana_value
            .as_ref()
            .is_some_and(ManaValueFilter::uses_chosen_x);
    if uses_chosen_x != chosen_x.is_some()
        || !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&filter.maximum)
        || controller.value_type != ValueType::Player
        || ![Some(controller), target].contains(&Some(chooser))
        || ![Some(controller), target].contains(&Some(*owner))
        || result.value_type != ValueType::ObjectSet
    {
        return None;
    }
    let prefix = filter.prefix(
        chooser,
        *owner,
        *result,
        region.index,
        chosen_x,
        fixed.is_none().then_some(*count),
    )?;
    operations.starts_with(&prefix).then_some(DecodedSearch {
        filter,
        quantity,
        players: SearchPlayers {
            controller,
            target,
            chooser,
            owner: *owner,
        },
        objects: *result,
        effects,
    })
}

fn split_count_prefix(operations: &[Operation]) -> Option<(&[Operation], &[Operation])> {
    let library_start = operations.iter().position(|operation| {
        matches!(
            operation,
            Operation::ResolveRegion {
                kind: RegionKind::Library,
                ..
            }
        )
    })?;
    let (count, library) = operations.split_at(library_start);
    if count.is_empty() {
        return Some((count, library));
    }
    let [
        Operation::ResolveRegion {
            kind: RegionKind::Battlefield,
            owner: None,
            ..
        },
        filters @ ..,
        Operation::Query {
            kind: QueryKind::ObjectSetSize,
            ..
        },
    ] = count
    else {
        return None;
    };
    filters
        .iter()
        .all(|filter| {
            matches!(
                filter,
                Operation::ConstInt { .. }
                    | Operation::ConstSubtype { .. }
                    | Operation::Select { .. }
            )
        })
        .then_some((count, library))
}

fn decode_subtypes(mut operations: &[Operation]) -> Option<(Option<SubtypeFilter>, &[Operation])> {
    if let [
        Operation::Select {
            selector: SelectorKind::ObjectsInSetWithBasicLandType,
            ..
        },
        rest @ ..,
    ] = operations
    {
        return Some((Some(SubtypeFilter::BasicLandType), rest));
    }
    let mut names = Vec::new();
    while let [Operation::ConstSubtype { value, .. }, rest @ ..] = operations {
        if names.len() == MAXIMUM_SUBTYPE_ALTERNATIVES {
            return None;
        }
        names.push(value.clone());
        operations = rest;
    }
    if names.is_empty() {
        return Some((None, operations));
    }
    let [Operation::Select { .. }, rest @ ..] = operations else {
        return None;
    };
    Some((Some(SubtypeFilter::AnyOf(names)), rest))
}

/// The announced player searches their own library, so that player makes the
/// choices of the search (rule 701.23). An optional resolution of this shape
/// is that player's decision (rule 603.5).
#[must_use]
pub fn announced_player_searches(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    program: &Program,
) -> bool {
    ability.targets.len() == 1
        && decode(catalog, program).is_some_and(|search| {
            search.players.target == Some(search.players.chooser)
                && search.players.owner == search.players.chooser
        })
}

/// Recognize an optional source-entry search with an in-program private choice.
#[must_use]
pub fn supports_optional(
    catalog: &DefinitionCatalog,
    ability: &crate::AbilityDefinition,
    program: &Program,
) -> bool {
    ability.kind == crate::AbilityKind::Triggered
        && program.kind == vizier_rules::ProgramKind::TriggerResolution
        && ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
        && ability
            .trigger
            .as_deref()
            .is_some_and(crate::card_shape::is_conditional_source_entry_trigger)
        && if ability.targets.is_empty() {
            decode(catalog, program).is_some()
        } else {
            announced_player_searches(catalog, ability, program)
        }
}
