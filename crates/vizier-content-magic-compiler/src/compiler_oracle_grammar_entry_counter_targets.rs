//! Exact permanent predicates for a source's mandatory entry counter target.

use oracle_ir_grammar::model::ir::{
    self, ObjectFilter as Filter, ObjectRef::Source, PlayerRef::AbilityController, PlayerSet,
};

use super::super::{target_domain, target_move::permanent_type_alternatives, tokens};
use crate::{TargetSpecControllerRelation as Controller, TargetSpecPredicate as Predicate};

pub(super) fn lower(target: &ir::TargetSpec) -> Option<Predicate> {
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let filters = match &target.filter {
        Filter::AllOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut controller = Controller::Any;
    let mut characteristics = Vec::new();
    for filter in filters {
        match filter {
            Filter::ControlledBy(players) if controller == Controller::Any => {
                controller = match players {
                    PlayerSet::One(AbilityController) => Controller::SourceController,
                    PlayerSet::OthersThan(AbilityController) => Controller::NotSourceController,
                    _ => return None,
                };
            }
            filter => characteristics.push(filter),
        }
    }
    if let [filter @ (Filter::CardType(_) | Filter::AnyOf(_))] = characteristics.as_slice() {
        let alternatives = permanent_type_alternatives(filter)?;
        match controller {
            Controller::Any => return Some(Predicate::PermanentTypes(alternatives)),
            Controller::SourceController => {
                return Some(Predicate::SourceControllerPermanentTypes(alternatives));
            }
            _ if alternatives.len() > 1 => return None,
            _ => {}
        }
    }

    let mut predicate =
        crate::compiler_clause_parts::creature_characteristics(Vec::new(), controller);
    let Predicate::PermanentCharacteristics {
        required_types,
        required_subtypes,
        excluded_subtypes,
        excluded_keywords,
        exclude_source,
        ..
    } = &mut predicate
    else {
        return None;
    };
    required_types.clear();
    for filter in characteristics {
        match filter {
            Filter::CardType(_) if required_types.is_empty() => {
                *required_types = permanent_type_alternatives(filter)?;
            }
            Filter::Subtype(subtype) => {
                required_subtypes.push(tokens::creature_subtype(subtype)?.into());
            }
            Filter::Not(excluded) => match excluded.as_ref() {
                Filter::SameObject(Source) => *exclude_source = true,
                Filter::Subtype(subtype) => {
                    excluded_subtypes.push(tokens::creature_subtype(subtype)?.into());
                }
                Filter::HasKeyword(keyword) => {
                    excluded_keywords.push(super::super::super::keywords::granted_flag(keyword)?);
                }
                _ => return None,
            },
            _ => return None,
        }
    }
    if required_types.is_empty() && required_subtypes.is_empty() {
        return None;
    }
    Some(predicate)
}
