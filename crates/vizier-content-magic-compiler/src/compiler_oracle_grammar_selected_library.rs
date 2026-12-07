//! Resolve the search result ID once and lower its consumers independently.
use super::ir;
use crate::ability_spec::{
    LibrarySearchCount, LibrarySelection, ObjectCount, SelectedLibraryEffect,
};
use crate::{AbilityZone, EffectPlayer, EffectRecipient, EffectSpec, TargetSpecPredicate};
use ir::{Count, Expr, Instruction, ObjectFilter, ObjectSet, Operation, PlayerRef, PlayerSet};
use oracle_ir_grammar::model::mtg_types::SuperType;
use vizier_content_magic::bound_library_move::Destination;
use vizier_content_magic::bound_library_search::{
    ManaValueBound, ManaValueComparison, ManaValueFilter, SearchFilter, SubtypeFilter,
};

pub(super) fn effect(instructions: &[Instruction], optional: bool) -> Option<EffectSpec> {
    let (search, instructions) = instructions.split_first()?;
    let (result, chooser, owner, search) = super::search_selection(search)?;
    let chooser = player(chooser)?;
    let library_owner = player(owner)?;
    let (amount, require_count) = match &search.count {
        Count::UpTo(amount) => (Some(amount), false),
        Count::AnyNumber => (None, false),
        Count::Exactly(amount) | Count::AsManyAsCan(amount)
            if matches!(search.filter, ObjectFilter::Any) =>
        {
            (Some(amount), true)
        }
        _ => return None,
    };
    let (maximum, count) = match amount {
        None => (vizier_rules::MAXIMUM_BOUNDED_ITEMS, None),
        Some(Expr::Constant(value)) => (u16::try_from(*value).ok()?, None),
        Some(Expr::AnnouncedX) => (
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            Some(LibrarySearchCount::AnnouncedX),
        ),
        Some(amount @ Expr::CountObjects(_)) => {
            let ObjectCount::Battlefield {
                selection,
                comparison: None,
                names: None,
            } = super::super::object_count::count(amount)?
            else {
                return None;
            };
            if selection.color.is_some()
                || selection.exclude_source
                || selection.nontoken
                || selection.controller == Some(EffectRecipient::OpponentsOfAbilityController)
            {
                return None;
            }
            (
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                Some(LibrarySearchCount::Objects(Box::new(selection))),
            )
        }
        _ => return None,
    };
    if maximum == 0
        || maximum > vizier_rules::MAXIMUM_BOUNDED_ITEMS
        || !search.constraints.is_empty()
    {
        return None;
    }
    let steps = instructions
        .iter()
        .map(|step| lower(step, result))
        .collect::<Option<Vec<_>>>()?;
    let moves_to = |zone| {
        steps.iter().any(|step| {
        matches!(step, SelectedLibraryEffect::Move { destination, .. } if *destination == zone)
    })
    };
    let ordered = maximum > 1 && moves_to(Destination::OwnersGraveyard);
    if ordered && chooser != library_owner {
        return None;
    }
    let requires_instruction = count.is_some()
        || require_count
        || moves_to(Destination::OwnersGraveyard)
        || moves_to(Destination::Exile)
        || chooser != EffectPlayer::AbilityController
        || library_owner != EffectPlayer::AbilityController
        || steps.iter().any(|step| {
            matches!(
                step,
                SelectedLibraryEffect::Move {
                    controller: EffectPlayer::Target,
                    ..
                } | SelectedLibraryEffect::Shuffle {
                    player: EffectPlayer::Target,
                    ..
                }
            )
        });
    let selection = if let Some(mut filter) =
        instruction_filter(&search.filter, maximum, requires_instruction)
    {
        filter.policy.require_count = require_count;
        filter.policy.ordered = ordered;
        LibrarySelection::Instruction { filter, count }
    } else {
        if requires_instruction || (optional && maximum > 1) {
            return None;
        }
        let mut choice = resolution_choice(&search.filter)?;
        choice.maximum = maximum;
        choice.reveal = false;
        LibrarySelection::ResolutionChoice(Box::new(choice))
    };
    if optional && selection.uses_chosen_x() {
        return None;
    }
    crate::compiler_selected_library::valid_steps(&steps, maximum).then_some(
        EffectSpec::SelectedLibraryEffects {
            selection,
            chooser,
            library_owner,
            optional,
            steps,
        },
    )
}

fn resolution_choice(filter: &ObjectFilter) -> Option<crate::ResolutionObjectChoiceSpec> {
    Some(match filter {
        ObjectFilter::CardType(kind)
            if let Some(kind) = super::super::target_move::permanent_type(kind) =>
        {
            crate::compiler_library_search::library_choice(vec![kind], Vec::new(), Vec::new())
        }
        ObjectFilter::Subtype(subtype) => crate::compiler_library_search::library_choice(
            Vec::new(),
            Vec::new(),
            vec![super::super::target_move::permanent_subtype(subtype)?],
        ),
        ObjectFilter::AllOf(filters) => qualified_kind(filters)?,
        ObjectFilter::AnyOf(filters)
            if filters.len() > 1
                && filters
                    .iter()
                    .all(|filter| matches!(filter, ObjectFilter::Subtype(_))) =>
        {
            let subtypes = filters
                .iter()
                .map(|filter| {
                    let ObjectFilter::Subtype(subtype) = filter else {
                        return None;
                    };
                    super::super::target_move::permanent_subtype(subtype)
                })
                .collect::<Option<Vec<_>>>()?;
            let mut choice =
                crate::compiler_library_search::library_choice(Vec::new(), Vec::new(), Vec::new());
            choice.predicate = TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: AbilityZone::Library,
                subtypes,
            };
            choice
        }
        filter => {
            let mut choice =
                crate::compiler_library_search::library_choice(Vec::new(), Vec::new(), Vec::new());
            choice.predicate = TargetSpecPredicate::SourceControllerZoneCardTypes {
                zone: AbilityZone::Library,
                card_types: card_types(filter)?,
            };
            choice
        }
    })
}

fn instruction_filter(
    filter: &ObjectFilter,
    maximum: u16,
    requires_instruction: bool,
) -> Option<SearchFilter> {
    let filters = match filter {
        ObjectFilter::AllOf(filters) => filters.as_slice(),
        _ => std::slice::from_ref(filter),
    };
    let mut supertype = None;
    let mut card_types = 0;
    let mut exclude_card_types = false;
    let mut exclude_supertype = false;
    let mut subtypes = None;
    let mut basic_land_type = false;
    let mut names = None;
    let mut mana_value = None;
    let mut subtype_disjunction = false;
    for filter in filters {
        if card_types == 0
            && let ObjectFilter::AnyOf(alternatives) = filter
            && let Some(mask) = card_type_alternatives(alternatives)
        {
            card_types = mask;
            continue;
        }
        if names.is_none()
            && let Some(name_filter) = super::super::object_name_filter(filter)
        {
            names = Some(name_filter);
            continue;
        }
        match filter {
            ObjectFilter::Any => {}
            ObjectFilter::Supertype(kind) if supertype.is_none() => {
                supertype = Some(runtime_supertype(kind));
            }
            ObjectFilter::CardType(kind) if card_types == 0 => {
                card_types = region_card_type(kind)?.runtime_bit();
            }
            ObjectFilter::Not(inner) => match inner.as_ref() {
                ObjectFilter::CardType(kind) if card_types == 0 => {
                    card_types = region_card_type(kind)?.runtime_bit();
                    exclude_card_types = true;
                }
                ObjectFilter::Supertype(kind) if supertype.is_none() => {
                    supertype = Some(runtime_supertype(kind));
                    exclude_supertype = true;
                }
                _ => return None,
            },
            ObjectFilter::HasBasicLandType if subtypes.is_none() && !basic_land_type => {
                basic_land_type = true;
            }
            ObjectFilter::Subtype(subtype) if subtypes.is_none() && !basic_land_type => {
                subtypes = Some(vec![super::super::target_move::permanent_subtype(subtype)?]);
            }
            ObjectFilter::AnyOf(alternatives) if subtypes.is_none() && !basic_land_type => {
                subtypes = Some(subtype_alternatives(alternatives)?);
                subtype_disjunction = true;
            }
            ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test,
            } if mana_value.is_none() => {
                mana_value = Some(mana_value_filter(test)?);
            }
            _ => return None,
        }
    }
    // An unbounded subtype-qualified permanent search still needs both the
    // card type and subtype selectors. A subtype alone includes Kindred cards.
    let single_permanent_subtype = card_types
        == vizier_content_magic::RegionCardType::PERMANENT_MASK
        && matches!(subtypes.as_deref(), Some([_]))
        && supertype.is_none();
    if !requires_instruction
        && !matches!(filter, ObjectFilter::Any)
        && !exclude_card_types
        && !exclude_supertype
        && names.is_none()
        && mana_value.is_none()
        && !single_permanent_subtype
        && !basic_land_type
        && !(subtype_disjunction && matches!(filter, ObjectFilter::AllOf(_)))
    {
        return None;
    }
    Some(SearchFilter {
        card_types,
        exclude_card_types,
        supertype,
        exclude_supertype,
        maximum,
        policy: vizier_rules::LibrarySelectionPolicy::default(),
        subtypes: if basic_land_type {
            Some(SubtypeFilter::BasicLandType)
        } else {
            subtypes.map(|subtypes| {
                let positive_card_types = if exclude_card_types { 0 } else { card_types };
                subtype_filter(positive_card_types, subtypes)
            })
        },
        names,
        mana_value,
    })
}

fn card_type_alternatives(alternatives: &[ObjectFilter]) -> Option<u8> {
    alternatives
        .iter()
        .try_fold(0, |mask, alternative| {
            let ObjectFilter::CardType(kind) = alternative else {
                return None;
            };
            Some(mask | region_card_type(kind)?.runtime_bit())
        })
        .filter(|mask| *mask != 0)
}

pub(in super::super) fn region_card_type(
    kind: &oracle_ir_grammar::model::mtg_types::CardType,
) -> Option<vizier_content_magic::RegionCardType> {
    use oracle_ir_grammar::model::mtg_types::CardType;
    use vizier_content_magic::RegionCardType;
    Some(match kind {
        CardType::Battle => RegionCardType::Battle,
        CardType::Instant => RegionCardType::Instant,
        CardType::Sorcery => RegionCardType::Sorcery,
        kind => RegionCardType::Permanent(super::super::target_move::permanent_type(kind)?),
    })
}

fn mana_value_filter(test: &ir::NumberTest) -> Option<ManaValueFilter> {
    use ir::NumberTest;
    let (any, terms) = match test {
        NumberTest::Compare { .. } => (false, std::slice::from_ref(test)),
        NumberTest::AllOf(terms) => (false, terms.as_slice()),
        NumberTest::AnyOf(terms) => (true, terms.as_slice()),
        NumberTest::AnyProperty { .. } => return None,
    };
    if !(1..=vizier_rules::MAXIMUM_MANA_VALUE_COMPARISONS).contains(&terms.len()) {
        return None;
    }
    let comparisons = terms
        .iter()
        .map(mana_value_comparison)
        .collect::<Option<Vec<_>>>()?;
    Some(ManaValueFilter { any, comparisons })
}

fn mana_value_comparison(test: &ir::NumberTest) -> Option<ManaValueComparison> {
    let ir::NumberTest::Compare { comparison, value } = test else {
        return None;
    };
    let comparison = super::super::integer_comparison(comparison)?;
    let bound = match value {
        Expr::Constant(value) => ManaValueBound::Constant(*value),
        Expr::AnnouncedX => ManaValueBound::ChosenX,
        _ => return None,
    };
    Some(ManaValueComparison { comparison, bound })
}

fn subtype_filter(card_types: u8, subtypes: Vec<String>) -> SubtypeFilter {
    // Schema 239 expands "a basic land type" to the complete land-subtype
    // disjunction under the Land card type. Use the rule category for it.
    if card_types == vizier_content_magic::PermanentType::Land.runtime_bit()
        && subtypes.len() == vizier_content_magic::BasicLandType::ALL.len()
        && vizier_content_magic::BasicLandType::ALL
            .into_iter()
            .all(|land| subtypes.iter().any(|name| name == land.oracle_name()))
    {
        SubtypeFilter::BasicLandType
    } else {
        SubtypeFilter::AnyOf(subtypes)
    }
}

fn subtype_alternatives(alternatives: &[ObjectFilter]) -> Option<Vec<String>> {
    if !(2..=vizier_rules::MAXIMUM_SUBTYPE_ALTERNATIVES).contains(&alternatives.len()) {
        return None;
    }
    alternatives
        .iter()
        .map(|filter| {
            let ObjectFilter::Subtype(subtype) = filter else {
                return None;
            };
            super::super::target_move::permanent_subtype(subtype)
        })
        .collect()
}

pub(in super::super) fn runtime_supertype(kind: &SuperType) -> vizier_content_magic::Supertype {
    use vizier_content_magic::Supertype;
    match kind {
        SuperType::Basic => Supertype::Basic,
        SuperType::Snow => Supertype::Snow,
        SuperType::Legendary => Supertype::Legendary,
        SuperType::Ongoing => Supertype::Ongoing,
        SuperType::World => Supertype::World,
    }
}

fn qualified_kind(filters: &[ObjectFilter]) -> Option<crate::ResolutionObjectChoiceSpec> {
    use super::super::target_move::{permanent_subtype, permanent_type};
    use ObjectFilter::{CardType, Subtype, Supertype};
    let (types, subtypes, supertype) = match filters {
        [CardType(kind), Supertype(supertype)] | [Supertype(supertype), CardType(kind)] => {
            (vec![permanent_type(kind)?], Vec::new(), supertype)
        }
        [Subtype(subtype), Supertype(supertype)] | [Supertype(supertype), Subtype(subtype)] => {
            (Vec::new(), vec![permanent_subtype(subtype)?], supertype)
        }
        _ => return None,
    };
    let qualifier = runtime_supertype(supertype).oracle_name();
    Some(crate::compiler_library_search::library_choice(
        types,
        vec![qualifier.to_owned()],
        subtypes,
    ))
}

fn card_types(filter: &ObjectFilter) -> Option<Vec<String>> {
    use super::super::target_move::zone_card_type_name;
    match filter {
        ObjectFilter::CardType(kind) => Some(vec![zone_card_type_name(kind)?]),
        ObjectFilter::AnyOf(filters) if filters.len() > 1 => filters
            .iter()
            .map(|filter| {
                let ObjectFilter::CardType(kind) = filter else {
                    return None;
                };
                zone_card_type_name(kind)
            })
            .collect(),
        _ => None,
    }
}

fn lower(step: &Instruction, result: &ir::ResultId) -> Option<SelectedLibraryEffect> {
    let Instruction::Effect { operation, .. } = step else {
        return None;
    };
    let selected =
        |objects: &ObjectSet| matches!(objects, ObjectSet::Selected(bound) if bound.0 == result.0);
    Some(match operation {
        Operation::Reveal { objects } if selected(objects) => SelectedLibraryEffect::Reveal,
        Operation::Move {
            objects,
            destination,
            qualifiers,
        } if selected(objects) && qualifiers.is_empty() => {
            let (destination, controller) = movement(destination)?;
            SelectedLibraryEffect::Move {
                objects: crate::ability_spec::LibraryMoveSet::Selected,
                destination,
                controller,
            }
        }
        Operation::Shuffle {
            players: PlayerSet::One(shuffler),
            excluding,
        } if excluding.as_ref().is_none_or(selected) => SelectedLibraryEffect::Shuffle {
            player: player(shuffler)?,
            excluding_selected: excluding.is_some(),
        },
        Operation::ReorderLibrary {
            chooser: PlayerRef::AbilityController,
            library_owner: PlayerRef::AbilityController,
            objects,
            end,
            order: ir::CardOrder::Chosen,
        } if selected(objects) => SelectedLibraryEffect::Place {
            objects: crate::ability_spec::LibraryMoveSet::Selected,
            random: false,
            bottom: match end {
                ir::SequenceEnd::Top => false,
                ir::SequenceEnd::Bottom => true,
            },
        },
        _ => return None,
    })
}

fn player(reference: &PlayerRef) -> Option<EffectPlayer> {
    match reference {
        PlayerRef::AbilityController => Some(EffectPlayer::AbilityController),
        reference if super::is_targeted_player(reference) => Some(EffectPlayer::Target),
        _ => None,
    }
}

pub(in super::super) fn movement(
    destination: &ir::MovementDestination,
) -> Option<(Destination, EffectPlayer)> {
    let controller = EffectPlayer::AbilityController;
    match destination {
        ir::MovementDestination::OwnersHand(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Some((Destination::OwnersHand, controller))
        }
        ir::MovementDestination::OwnersGraveyard(arrival)
            if arrival.counters.is_empty() && arrival.states.is_empty() =>
        {
            Some((Destination::OwnersGraveyard, controller))
        }
        ir::MovementDestination::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            Some((Destination::Exile, controller))
        }
        ir::MovementDestination::Battlefield {
            controller: ir::EntryController::Player(recipient),
            arrival,
        } if arrival.controller.is_none()
            && arrival.counters.is_empty()
            && arrival.states.is_empty() =>
        {
            Some((
                Destination::Battlefield {
                    tapped: arrival.tapped,
                },
                player(recipient)?,
            ))
        }
        _ => None,
    }
}
