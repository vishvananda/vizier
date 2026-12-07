//! Fixed battlefield target filters for movement to an owner's hand.

use oracle_ir_grammar::model::{
    ir::{self, ObjectFilter as Filter, PlayerRef, PlayerSet},
    mtg_types::{CardType, SuperType},
};

use crate::{
    ManaColor, PermanentType, TargetSpecControllerRelation as Controller,
    TargetSpecOwnerRelation as Owner, TargetSpecPredicate as Predicate,
};

use super::super::{color, fixed_target_exile};
use super::{permanent_subtype, permanent_type, permanent_type_alternatives};

pub(super) fn battlefield_target(filter: &Filter) -> Option<Predicate> {
    match filter {
        Filter::Subtype(subtype) => Some(Predicate::PermanentSubtypes(vec![permanent_subtype(
            subtype,
        )?])),
        Filter::AnyOf(terms) => fixed_target_exile::types_and_subtypes(terms),
        Filter::AllOf(terms) => {
            if let [
                types,
                Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
            ]
            | [
                Filter::ControlledBy(PlayerSet::OpponentsOf(PlayerRef::AbilityController)),
                types,
            ] = terms.as_slice()
                && let Some(types) = permanent_type_alternatives(types)
            {
                return Some(Predicate::OpponentPermanentTypes(types));
            }
            conjunction(terms)
        }
        Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)) => {
            conjunction(std::slice::from_ref(filter))
        }
        _ => None,
    }
}

pub(super) fn conjunction(terms: &[Filter]) -> Option<Predicate> {
    let mut predicate =
        crate::compiler_clause_parts::creature_characteristics(Vec::new(), Controller::Any);
    let Predicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_colors,
        excluded_types,
        controller,
        owner,
        exclude_source,
        ..
    } = &mut predicate
    else {
        unreachable!("constructed a permanent characteristics predicate");
    };

    required_types.clear();
    for term in terms {
        match term {
            Filter::CardType(kind) if required_types.is_empty() => {
                required_types.push(permanent_type(kind)?);
            }
            Filter::Supertype(SuperType::Legendary) if required_supertypes.is_empty() => {
                required_supertypes.push("Legendary".to_owned());
            }
            Filter::Subtype(subtype) if required_subtypes.is_empty() => {
                required_subtypes.push(permanent_subtype(subtype)?);
            }
            Filter::AnyOf(qualities) if required_colors.is_empty() && qualities.len() >= 2 => {
                *required_colors = qualities
                    .iter()
                    .map(|quality| match quality {
                        Filter::Color(value) => {
                            color(value).filter(|color| *color != ManaColor::Colorless)
                        }
                        _ => None,
                    })
                    .collect::<Option<_>>()?;
            }
            Filter::Not(excluded)
                if excluded_types.is_empty()
                    && matches!(excluded.as_ref(), Filter::CardType(CardType::Land)) =>
            {
                excluded_types.push(PermanentType::Land);
            }
            Filter::Not(excluded)
                if !*exclude_source
                    && matches!(excluded.as_ref(), Filter::SameObject(ir::ObjectRef::Source)) =>
            {
                *exclude_source = true;
            }
            Filter::ControlledBy(players) if *controller == Controller::Any => {
                *controller = match players {
                    PlayerSet::One(PlayerRef::AbilityController) => Controller::SourceController,
                    PlayerSet::OthersThan(PlayerRef::AbilityController) => {
                        Controller::NotSourceController
                    }
                    _ => return None,
                };
            }
            Filter::OwnedBy(PlayerSet::One(PlayerRef::AbilityController))
                if *owner == Owner::Any =>
            {
                *owner = Owner::SourceController;
            }
            _ => return None,
        }
    }
    (!terms.is_empty()).then_some(predicate)
}
