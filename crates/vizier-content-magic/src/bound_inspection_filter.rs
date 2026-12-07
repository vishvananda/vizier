//! Compose bounded predicates over an already bound observation.

use vizier_rules::{
    CardProperty, IntegerComparison, MAXIMUM_OBJECT_SUBSETS, Operation, Register, SelectorKind,
    ValueType,
};

use crate::bound_library_search::{ManaValueBound, ManaValueComparison, ManaValueFilter};
use crate::{ManaColor, RegionCardType, Supertype};

#[path = "bound_inspection_filter_decode.rs"]
mod decode;
pub(super) use decode::decode;

const MAXIMUM_FILTER_NESTING: usize = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InspectionFilter(pub Vec<InspectionPredicate>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InspectionPredicate {
    CardTypes { mask: u8, exclude: bool },
    MaximumManaValue(i64),
    Power(IntegerComparison, i64),
    Subtype(String),
    Supertype(Supertype),
    Color(ManaColor),
    CardProperty(CardProperty),
    Any(Vec<InspectionFilter>),
}

#[derive(Clone, Copy, Default)]
pub struct SimpleInspectionFilter {
    pub types: u8,
    pub excluded_types: u8,
    pub maximum_mana_value: Option<i64>,
    pub power: Option<(IntegerComparison, i64)>,
}

impl InspectionFilter {
    /// The compact forms used by the existing render and semantic identity.
    #[must_use]
    pub fn simple(&self) -> Option<SimpleInspectionFilter> {
        let mut filter = SimpleInspectionFilter::default();
        for predicate in &self.0 {
            match *predicate {
                InspectionPredicate::CardTypes {
                    mask,
                    exclude: false,
                } if filter.types == 0 => {
                    filter.types = mask;
                }
                InspectionPredicate::CardTypes {
                    mask,
                    exclude: true,
                } if filter.excluded_types == 0 => {
                    filter.excluded_types = mask;
                }
                InspectionPredicate::MaximumManaValue(value)
                    if filter.maximum_mana_value.is_none() =>
                {
                    filter.maximum_mana_value = Some(value);
                }
                InspectionPredicate::Power(comparison, bound) if filter.power.is_none() => {
                    filter.power = Some((comparison, bound));
                }
                _ => return None,
            }
        }
        Some(filter)
    }

    /// Does this predicate prove every eligible object has a permanent type?
    #[must_use]
    pub fn requires_permanent_type(&self) -> bool {
        let nonpermanent =
            RegionCardType::Instant.runtime_bit() | RegionCardType::Sorcery.runtime_bit();
        self.0.iter().any(|predicate| match predicate {
            InspectionPredicate::CardTypes {
                mask,
                exclude: false,
            } => *mask != 0 && *mask & nonpermanent == 0,
            InspectionPredicate::Any(arms) => arms.iter().all(Self::requires_permanent_type),
            _ => false,
        })
    }

    pub(super) fn emit(
        &self,
        candidates: Register,
        maximum: u16,
        next: &mut u16,
        operations: &mut Vec<Operation>,
    ) -> Option<Register> {
        self.emit_at(candidates, maximum, next, operations, 0)
    }

    fn emit_at(
        &self,
        mut candidates: Register,
        maximum: u16,
        next: &mut u16,
        operations: &mut Vec<Operation>,
        depth: usize,
    ) -> Option<Register> {
        if depth > MAXIMUM_FILTER_NESTING {
            return None;
        }
        for predicate in &self.0 {
            let mut inputs = vec![candidates];
            let selector = match predicate {
                InspectionPredicate::CardTypes { mask, exclude } => {
                    if *mask == 0 {
                        return None;
                    }
                    inputs.push(integer(i64::from(*mask), next, operations)?);
                    if *exclude {
                        SelectorKind::ObjectsInSetWithoutCardType
                    } else {
                        SelectorKind::ObjectsInSetByCardType
                    }
                }
                InspectionPredicate::MaximumManaValue(value) => {
                    candidates = ManaValueFilter {
                        any: false,
                        comparisons: vec![ManaValueComparison {
                            comparison: IntegerComparison::LessThanOrEqual,
                            bound: ManaValueBound::Constant(*value),
                        }],
                    }
                    .select_bounded(*next, candidates, None, maximum, operations)?;
                    *next = candidates.index.checked_add(1)?;
                    continue;
                }
                InspectionPredicate::Power(comparison, bound) => {
                    inputs.push(integer(i64::from(comparison.tag()), next, operations)?);
                    inputs.push(integer(*bound, next, operations)?);
                    SelectorKind::ObjectsInSetByPower
                }
                InspectionPredicate::Subtype(subtype) => {
                    let out = allocate(next, ValueType::Subtype)?;
                    operations.push(Operation::ConstSubtype {
                        out,
                        value: subtype.clone(),
                    });
                    inputs.push(out);
                    SelectorKind::ObjectsInSetWithSubtype
                }
                InspectionPredicate::Supertype(supertype) => {
                    inputs.push(integer(supertype.runtime_tag(), next, operations)?);
                    SelectorKind::ObjectsInSetWithSupertype
                }
                InspectionPredicate::Color(color) => {
                    inputs.push(integer(i64::from(color.runtime_bit()), next, operations)?);
                    SelectorKind::ObjectsInSetWithColor
                }
                InspectionPredicate::CardProperty(property) => {
                    inputs.push(integer(property.runtime_tag(), next, operations)?);
                    SelectorKind::ObjectsInSetWithCardProperty
                }
                InspectionPredicate::Any(arms) => {
                    if !(2..=MAXIMUM_OBJECT_SUBSETS).contains(&arms.len()) {
                        return None;
                    }
                    for arm in arms {
                        if arm.0.is_empty() {
                            return None;
                        }
                        inputs.push(arm.emit_at(
                            candidates,
                            maximum,
                            next,
                            operations,
                            depth + 1,
                        )?);
                    }
                    SelectorKind::UnionOfOrderedObjectSubsets
                }
            };
            candidates = allocate(next, ValueType::ObjectSet)?;
            operations.push(Operation::Select {
                out: candidates,
                selector,
                inputs,
                maximum,
            });
        }
        Some(candidates)
    }
}

fn allocate(next: &mut u16, kind: ValueType) -> Option<Register> {
    let register = Register::new(*next, kind);
    *next = next.checked_add(1)?;
    Some(register)
}

fn integer(value: i64, next: &mut u16, operations: &mut Vec<Operation>) -> Option<Register> {
    let out = allocate(next, ValueType::Int)?;
    operations.push(Operation::ConstInt { out, value });
    Some(out)
}
