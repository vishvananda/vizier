//! Lower each operation that consumes a bound library choice.
use crate::ability_spec::{
    LibraryMoveSet, LibrarySearchCount, LibrarySelection, SelectedLibraryEffect,
};
use crate::compiler_object_set::RegisterAllocator;
use crate::semantic_tag::procedures::{
    inspection_predicate as predicate_tag, selected_library as tag,
};
use crate::{
    AbilityKind, AbilitySpec, EffectPlayer, EffectRecipient, EffectSpec,
    ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer,
};
use std::collections::BTreeSet;
use vizier_content_magic::bound_inspection_filter::{InspectionFilter, InspectionPredicate};
use vizier_content_magic::bound_library_inspection::InspectionDomain;
use vizier_content_magic::bound_library_move::Destination;
use vizier_content_magic::bound_library_search::{
    ManaValueBound, ManaValueFilter, SearchFilter, SubtypeFilter,
};
use vizier_core::CanonicalHasher;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    SELECTED_OBJECTS_CAPTURE, SelectorKind, ValueType,
};

pub(crate) fn choice(effects: &[EffectSpec]) -> Option<ResolutionObjectChoiceSpec> {
    let [
        EffectSpec::SelectedLibraryEffects {
            selection: LibrarySelection::ResolutionChoice(choice),
            ..
        },
    ] = effects
    else {
        return None;
    };
    Some((**choice).clone())
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let mut program = lower_with_binding(spec, None)?;
    if spec.mode_choice.is_some() {
        // Modal assembly repeats the first mode in the outer ability spec.
        // Only the selected mode programs own the search and its effects.
        program.parameters.clear();
        program.captures.clear();
        program.required_capabilities.clear();
        program.operations = vec![Operation::Return];
    }
    Some(program)
}

pub(super) fn lower_mode(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind == AbilityKind::Triggered {
        return None;
    }
    let [EffectSpec::SelectedLibraryEffects { selection, .. }] = spec.effects.as_slice() else {
        return None;
    };
    let LibrarySelection::ResolutionChoice(choice) = selection else {
        return lower_with_binding(spec, None);
    };
    let (types, supertype, subtypes) = match &choice.predicate {
        crate::TargetSpecPredicate::SourceControllerZoneCards {
            zone: crate::AbilityZone::Library,
            card_types,
        } => (card_types.as_slice(), None, &[][..]),
        crate::TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
            zone: crate::AbilityZone::Library,
            subtypes,
        } => (&[][..], None, subtypes.as_slice()),
        crate::TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        } if required_subtypes.len() <= 1 => {
            let supertype = match required_supertypes.as_slice() {
                [] => None,
                [name] => Some(
                    vizier_content_magic::Supertype::ALL
                        .into_iter()
                        .find(|kind| kind.oracle_name().eq_ignore_ascii_case(name))?,
                ),
                _ => return None,
            };
            (
                card_types.as_slice(),
                supertype,
                required_subtypes.as_slice(),
            )
        }
        _ => return None,
    };
    if types.is_empty() && subtypes.is_empty() {
        return None;
    }
    lower_with_binding(
        spec,
        Some(&SearchFilter {
            card_types: types.iter().fold(0, |mask, kind| mask | kind.runtime_bit()),
            exclude_card_types: false,
            supertype,
            exclude_supertype: false,
            maximum: choice.maximum,
            policy: vizier_rules::LibrarySelectionPolicy::default(),
            subtypes: (!subtypes.is_empty()).then(|| SubtypeFilter::AnyOf(subtypes.to_vec())),
            names: None,
            mana_value: None,
        }),
    )
}

fn lower_with_binding(spec: &AbilitySpec, binding: Option<&SearchFilter>) -> Option<Program> {
    let [
        EffectSpec::SelectedLibraryEffects {
            selection,
            chooser,
            library_owner,
            optional,
            steps,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let kind = match (spec.kind, optional) {
        (AbilityKind::Spell | AbilityKind::Activated, false) => ProgramKind::Resolution,
        (AbilityKind::Triggered, _) => ProgramKind::TriggerResolution,
        _ => return None,
    };
    let maximum = selection.maximum();
    let (binding, count) = match selection {
        LibrarySelection::ResolutionChoice(choice)
            if choice.minimum == 0
                && !choice.reveal
                && choice.source_player == TriggerPlayer::AbilityController
                && choice.chooser == TriggerPlayer::AbilityController
                && (!*optional || maximum == 1) =>
        {
            (binding, None)
        }
        LibrarySelection::Inspected(_) => (None, None),
        LibrarySelection::Instruction { filter, count } => (Some(filter), count.as_ref()),
        LibrarySelection::ResolutionChoice(_) => return None,
    };
    let instruction_bound =
        binding.is_some() || matches!(selection, LibrarySelection::Inspected(_));
    let uses_target = uses_target_player(*chooser, *library_owner, count, steps);
    let targeted = match spec.targets.as_slice() {
        [] if !uses_target => false,
        [target]
            if uses_target
                && instruction_bound
                && matches!(
                    target.predicate,
                    TargetSpecPredicate::Player | TargetSpecPredicate::OpponentPlayer
                ) =>
        {
            true
        }
        _ => return None,
    };
    if !valid_steps(steps, maximum) || !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&maximum) {
        return None;
    }
    if maximum > 1
        && matches!(
            steps.last(),
            Some(SelectedLibraryEffect::Place {
                objects: LibraryMoveSet::Selected,
                ..
            })
        )
        && (instruction_bound
            || spec.kind == AbilityKind::Activated
            || !spec.additional_costs.is_empty())
    {
        return None;
    }
    let controller = Register::new(0, ValueType::Player);
    let objects = Register::new(1, ValueType::ObjectSet);
    let chosen_x = selection
        .uses_chosen_x()
        .then(|| Register::new(3, ValueType::Int));
    if chosen_x.is_some() && kind == ProgramKind::TriggerResolution {
        return None;
    }
    let mut registers = RegisterAllocator::at(if chosen_x.is_some() { 4 } else { 3 });
    let mut required_capabilities = BTreeSet::new();
    let mut parameters = Vec::new();
    let mut prefix = Vec::new();
    let target_player = targeted.then(|| {
        let (target, player) = emit_target_player(&mut registers, &mut prefix);
        parameters.push(target);
        required_capabilities.extend([Capability::TargetValidation, Capability::StateQuery]);
        player
    });
    let players = LibraryPlayers {
        controller,
        target: target_player,
        chooser: bind_player(controller, target_player, *chooser)?,
        owner: bind_player(controller, target_player, *library_owner)?,
    };
    let observation = observed_domain(selection, steps, &mut registers);
    let mut operations = emit_steps(
        steps,
        players,
        (objects, maximum),
        observation,
        if chosen_x.is_some() { 4 } else { 3 },
        &mut registers,
        &mut required_capabilities,
    )?;
    parameters.push(controller);
    if !instruction_bound {
        parameters.push(objects);
    }
    parameters.extend(chosen_x);
    operations.push(Operation::Return);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    };
    if let Some(filter) = binding {
        let count = if let Some(count) = count {
            Some(emit_count(
                count,
                chosen_x,
                controller,
                target_player,
                &mut registers,
                &mut prefix,
            )?)
        } else {
            None
        };
        prefix.extend(filter.prefix(
            players.chooser,
            players.owner,
            objects,
            registers.next(ValueType::Region).index,
            chosen_x,
            count,
        )?);
    }
    if let LibrarySelection::Inspected(selection) = selection {
        prefix.extend(selection.prefix(
            players.chooser,
            players.owner,
            objects,
            registers.next(ValueType::Region).index,
            observation.map(|(domain, _)| domain),
        )?);
        program
            .required_capabilities
            .insert(Capability::CoreAction(ActionKind::InspectLibraryTop));
    }
    if instruction_bound {
        program.captures.push(CaptureSpec {
            tag: SELECTED_OBJECTS_CAPTURE,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        });
        program.operations.splice(..0, prefix);
        program.required_capabilities.extend([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::BindLibrarySelection),
        ]);
    }
    if kind == ProgramKind::TriggerResolution {
        crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    }
    Some(program)
}

#[derive(Clone, Copy)]
struct LibraryPlayers {
    controller: Register,
    target: Option<Register>,
    chooser: Register,
    owner: Register,
}

fn bind_player(
    controller: Register,
    target: Option<Register>,
    player: EffectPlayer,
) -> Option<Register> {
    match player {
        EffectPlayer::AbilityController => Some(controller),
        EffectPlayer::Target => target,
        _ => None,
    }
}

fn observed_domain(
    selection: &LibrarySelection,
    steps: &[SelectedLibraryEffect],
    registers: &mut RegisterAllocator,
) -> Option<(InspectionDomain, u16)> {
    if !steps.iter().any(|step| {
        matches!(
            step,
            SelectedLibraryEffect::OrderRemainder
                | SelectedLibraryEffect::Move {
                    objects: LibraryMoveSet::ObservedInLibrary,
                    ..
                }
                | SelectedLibraryEffect::Place {
                    objects: LibraryMoveSet::ObservedInLibrary,
                    ..
                }
        )
    }) {
        return None;
    }
    let LibrarySelection::Inspected(selection) = selection else {
        return None;
    };
    Some((
        InspectionDomain {
            region: registers.next(ValueType::Region),
            objects: registers.next(ValueType::ObjectSet),
        },
        selection.inspected_count,
    ))
}

fn emit_steps(
    steps: &[SelectedLibraryEffect],
    players: LibraryPlayers,
    selection: (Register, u16),
    observation: Option<(InspectionDomain, u16)>,
    first_register: u16,
    registers: &mut RegisterAllocator,
    required_capabilities: &mut BTreeSet<Capability>,
) -> Option<Vec<Operation>> {
    let mut operations = Vec::new();
    let mut ordered = None;
    let (objects, maximum) = selection;
    let LibraryPlayers {
        controller,
        target,
        chooser,
        owner,
    } = players;
    let viewers = Register::new(2, ValueType::PlayerSet);
    for (index, step) in steps.iter().enumerate() {
        match step {
            SelectedLibraryEffect::OrderRemainder => {
                let (remaining, maximum) = effect_objects(
                    LibraryMoveSet::ObservedInLibrary,
                    selection,
                    observation,
                    ordered,
                    registers,
                    &mut operations,
                )?;
                let result = registers.next(ValueType::ObjectSet);
                let first = registers.next(ValueType::Int).index;
                registers.next(ValueType::Bool);
                registers.next(ValueType::Bool);
                operations.extend(vizier_content_magic::bound_library_remainder::order(
                    chooser, remaining, result, maximum, first,
                )?);
                ordered = Some((result, maximum));
            }
            SelectedLibraryEffect::Reveal => {
                if required_capabilities.insert(Capability::CandidateSelection) {
                    operations.push(Operation::Select {
                        out: viewers,
                        selector: SelectorKind::PlayersInTurnOrder,
                        inputs: Vec::new(),
                        maximum: MAXIMUM_BOUNDED_ITEMS,
                    });
                }
                required_capabilities.insert(Capability::RevealProposal);
                operations.push(Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    inputs: vec![objects, viewers],
                });
            }
            SelectedLibraryEffect::Move {
                objects: source,
                destination,
                controller: destination_controller,
            } => {
                let (objects, maximum) = effect_objects(
                    *source,
                    selection,
                    observation,
                    ordered,
                    registers,
                    &mut operations,
                )?;
                required_capabilities
                    .extend([Capability::RegionQuery, Capability::ZoneMoveProposal]);
                if destination.owned_region().is_some() {
                    required_capabilities.insert(Capability::OwnerQuery);
                }
                operations.push(move_selection(
                    *destination,
                    bind_player(controller, target, *destination_controller)?,
                    objects,
                    maximum,
                    registers,
                ));
            }
            SelectedLibraryEffect::Shuffle {
                player,
                excluding_selected,
            } => {
                let action = ActionKind::ShuffleLibrary;
                required_capabilities.insert(Capability::CoreAction(action));
                operations.push(crate::compiler_library_search::shuffle::operation(
                    bind_player(controller, target, *player)?,
                    excluding_selected.then_some(objects),
                    maximum,
                ));
            }
            SelectedLibraryEffect::Place {
                objects: source,
                bottom,
                random,
            } => {
                if !random && (owner != controller || chooser != controller) {
                    return None;
                }
                let (objects, maximum) = effect_objects(
                    *source,
                    selection,
                    observation,
                    ordered,
                    registers,
                    &mut operations,
                )?;
                let edge = if target.is_some() || *source != LibraryMoveSet::Selected {
                    registers.next(ValueType::Bool)
                } else {
                    Register::new(
                        u16::try_from(index).ok()?.checked_add(first_register)?,
                        ValueType::Bool,
                    )
                };
                let action = ActionKind::ReorderLibraryObjects;
                required_capabilities.insert(Capability::CoreAction(action));
                operations.push(Operation::ConstBool {
                    out: edge,
                    value: *bottom,
                });
                let mut inputs = vec![owner, objects, edge];
                if *random {
                    let mode = registers.next(ValueType::Bool);
                    operations.push(Operation::ConstBool {
                        out: mode,
                        value: true,
                    });
                    inputs.push(mode);
                }
                operations.push(Operation::ApplyAction {
                    kind: action,
                    inputs,
                    continuation_slot: None,
                    item_bound: maximum,
                });
            }
        }
    }
    Some(operations)
}

fn effect_objects(
    source: LibraryMoveSet,
    selected: (Register, u16),
    observation: Option<(InspectionDomain, u16)>,
    ordered: Option<(Register, u16)>,
    registers: &mut RegisterAllocator,
    operations: &mut Vec<Operation>,
) -> Option<(Register, u16)> {
    match source {
        LibraryMoveSet::Selected => Some(selected),
        LibraryMoveSet::OrderedRemainder => ordered,
        LibraryMoveSet::ObservedInLibrary => {
            let (domain, maximum) = observation?;
            let remaining = registers.next(ValueType::ObjectSet);
            operations.push(Operation::Select {
                out: remaining,
                selector: SelectorKind::ObjectsInSetInRegion,
                inputs: vec![domain.objects, domain.region],
                maximum,
            });
            Some((remaining, maximum))
        }
    }
}

fn uses_target_player(
    chooser: EffectPlayer,
    owner: EffectPlayer,
    count: Option<&LibrarySearchCount>,
    steps: &[SelectedLibraryEffect],
) -> bool {
    [chooser, owner].contains(&EffectPlayer::Target)
        || matches!(count, Some(LibrarySearchCount::Objects(selector)) if selector.controller == Some(EffectRecipient::Target))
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
        })
}

fn emit_target_player(
    registers: &mut RegisterAllocator,
    prefix: &mut Vec<Operation>,
) -> (Register, Register) {
    let target = registers.next(ValueType::Target);
    let player = registers.next(ValueType::Player);
    prefix.extend([
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: player,
            kind: QueryKind::TargetController,
            inputs: vec![target],
        },
    ]);
    (target, player)
}

fn emit_count(
    count: &LibrarySearchCount,
    chosen_x: Option<Register>,
    controller: Register,
    target: Option<Register>,
    registers: &mut RegisterAllocator,
    operations: &mut Vec<Operation>,
) -> Option<Register> {
    match count {
        LibrarySearchCount::AnnouncedX => chosen_x,
        LibrarySearchCount::Objects(selector) => {
            let player = match selector.controller {
                Some(EffectRecipient::AbilityController) => {
                    Some((EffectRecipient::AbilityController, controller))
                }
                Some(EffectRecipient::Target) => Some((EffectRecipient::Target, target?)),
                None => None,
                _ => return None,
            };
            crate::compiler_object_count::lower(
                selector, None, None, None, player, operations, registers,
            )
        }
    }
}

pub(crate) fn valid_steps(steps: &[SelectedLibraryEffect], maximum: u16) -> bool {
    use SelectedLibraryEffect::{Move, OrderRemainder, Place, Reveal, Shuffle};
    if steps.is_empty() {
        return false;
    }
    let mut edited_library = false;
    let mut moved = false;
    let mut revealed = false;
    let mut ordered = false;
    for step in steps {
        match step {
            Reveal if !edited_library => revealed = true,
            Move {
                objects: LibraryMoveSet::Selected,
                ..
            } if !edited_library => {
                moved = true;
                edited_library = true;
            }
            Place {
                objects: LibraryMoveSet::Selected,
                random: false,
                ..
            } if !moved && (maximum == 1 || revealed) => edited_library = true,
            Move {
                objects: LibraryMoveSet::ObservedInLibrary,
                ..
            }
            | Place {
                objects: LibraryMoveSet::ObservedInLibrary,
                random: true,
                ..
            } if moved => {}
            Shuffle {
                excluding_selected, ..
            } if !*excluding_selected || !moved => {
                edited_library = true;
            }
            OrderRemainder if moved && !ordered => ordered = true,
            Place {
                objects: LibraryMoveSet::OrderedRemainder,
                random: false,
                ..
            }
            | Move {
                objects: LibraryMoveSet::OrderedRemainder,
                ..
            } if ordered => {}
            Reveal | Move { .. } | Place { .. } | Shuffle { .. } | OrderRemainder => return false,
        }
    }
    if maximum == 1 || moved {
        return true;
    }
    let Some((Place { .. }, prefix)) = steps.split_last() else {
        return false;
    };
    revealed
        && prefix.iter().all(|step| {
            matches!(
                step,
                Reveal
                    | Shuffle {
                        excluding_selected: true,
                        ..
                    }
            )
        })
}

fn move_selection(
    destination: Destination,
    owner: Register,
    objects: Register,
    maximum: u16,
    registers: &mut RegisterAllocator,
) -> Operation {
    vizier_content_magic::bound_library_move::encode(destination, owner, objects, maximum, |kind| {
        registers.next(kind)
    })
}

fn hash_inspection_filter(hash: &mut CanonicalHasher, filter: &InspectionFilter) {
    if filter.0.is_empty() {
        return;
    }
    if let Some(simple) = filter.simple() {
        hash.tag(tag::INSPECTION_FILTER);
        hash.tag(simple.types);
        hash.tag(simple.excluded_types);
        hash.bool(simple.maximum_mana_value.is_some());
        if let Some(value) = simple.maximum_mana_value {
            hash.i64(value);
        }
        if let Some((comparison, bound)) = simple.power {
            hash.tag(tag::INSPECTION_POWER);
            hash.tag(comparison.tag());
            hash.i64(bound);
        }
    } else {
        hash.tag(tag::INSPECTION_PREDICATES);
        hash_inspection_terms(hash, filter);
    }
}

fn hash_inspection_terms(hash: &mut CanonicalHasher, filter: &InspectionFilter) {
    use InspectionPredicate as Predicate;
    hash.u64(u64::try_from(filter.0.len()).expect("predicate count"));
    for predicate in &filter.0 {
        match predicate {
            Predicate::CardTypes { mask, exclude } => {
                hash.tag(predicate_tag::CARD_TYPES);
                hash.tag(*mask);
                hash.bool(*exclude);
            }
            Predicate::MaximumManaValue(value) => {
                hash.tag(predicate_tag::MAXIMUM_MANA_VALUE);
                hash.i64(*value);
            }
            Predicate::Power(comparison, bound) => {
                hash.tag(predicate_tag::POWER);
                hash.tag(comparison.tag());
                hash.i64(*bound);
            }
            Predicate::Subtype(name) => {
                hash.tag(predicate_tag::SUBTYPE);
                hash.bytes(name.as_bytes());
            }
            Predicate::Supertype(value) => {
                hash.tag(predicate_tag::SUPERTYPE);
                hash.i64(value.runtime_tag());
            }
            Predicate::Color(value) => {
                hash.tag(predicate_tag::COLOR);
                hash.tag(value.runtime_bit());
            }
            Predicate::CardProperty(property) => {
                hash.tag(predicate_tag::CARD_PROPERTY);
                hash.i64(property.runtime_tag());
            }
            Predicate::Any(arms) => {
                hash.tag(predicate_tag::ANY);
                hash.u64(u64::try_from(arms.len()).expect("alternative count"));
                for arm in arms {
                    hash_inspection_terms(hash, arm);
                }
            }
        }
    }
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::SelectedLibraryEffects {
        selection,
        chooser,
        library_owner,
        optional,
        steps,
    } = effect
    else {
        return false;
    };
    match selection {
        LibrarySelection::Inspected(selection) => {
            hash.bytes(tag::INSPECTED_DOMAIN);
            hash.u32(u32::from(selection.inspected_count));
            hash.bool(selection.require_count);
            hash_inspection_filter(hash, &selection.filter);
            if selection.battlefield_eligibility {
                hash.tag(tag::BATTLEFIELD_ELIGIBILITY);
            }
        }
        LibrarySelection::ResolutionChoice(choice) => {
            hash.bytes(tag::DOMAIN);
            crate::hash::target_spec::hash_target_spec_predicate(hash, &choice.predicate);
            hash.u32(u32::from(choice.minimum));
        }
        LibrarySelection::Instruction { filter, count } => {
            hash.bytes(tag::INSTRUCTION_DOMAIN);
            hash.tag(filter.card_types);
            hash.i64(
                filter
                    .supertype
                    .map_or(0, vizier_content_magic::Supertype::runtime_tag),
            );
            match &filter.subtypes {
                None => hash.tag(tag::NO_SUBTYPE_FILTER),
                Some(SubtypeFilter::BasicLandType) => hash.tag(tag::BASIC_LAND_TYPE_FILTER),
                Some(SubtypeFilter::AnyOf(names)) => {
                    hash.tag(tag::SUBTYPE_ALTERNATIVES_FILTER);
                    hash.u64(u64::try_from(names.len()).expect("subtype count"));
                    for name in names {
                        hash.bytes(name.as_bytes());
                    }
                }
            }
            if let Some(names) = &filter.names {
                hash.tag(tag::NAME_FILTER);
                hash.bool(names.exclude);
                hash.u64(u64::try_from(names.names.len()).expect("card name count"));
                for name in &names.names {
                    hash.bytes(name.as_bytes());
                }
            }
            if filter.exclude_card_types || filter.exclude_supertype {
                hash.tag(tag::EXCLUDE_QUALIFIERS);
                hash.bool(filter.exclude_card_types);
                hash.bool(filter.exclude_supertype);
            }
            if filter.policy.require_count || filter.policy.ordered {
                hash.tag(tag::SELECTION_POLICY);
                hash.bool(filter.policy.require_count);
                hash.bool(filter.policy.ordered);
            }
            if let Some(count) = count {
                match count {
                    LibrarySearchCount::AnnouncedX => hash.tag(tag::COUNT_ANNOUNCED_X),
                    LibrarySearchCount::Objects(selector) => {
                        hash.tag(tag::COUNT_OBJECTS);
                        crate::hash::hash_object_set_selector(hash, selector);
                    }
                }
            }
            if let Some(ManaValueFilter { any, comparisons }) = &filter.mana_value {
                hash.tag(tag::MANA_VALUE_FILTER);
                hash.bool(*any);
                hash.u64(u64::try_from(comparisons.len()).expect("comparison count"));
                for test in comparisons {
                    hash.tag(test.comparison.tag());
                    match test.bound {
                        ManaValueBound::Constant(value) => {
                            hash.tag(tag::CONSTANT_BOUND);
                            hash.i64(value);
                        }
                        ManaValueBound::ChosenX => hash.tag(tag::CHOSEN_X_BOUND),
                    }
                }
            }
        }
    }
    if *chooser != EffectPlayer::AbilityController
        || *library_owner != EffectPlayer::AbilityController
    {
        hash.tag(tag::SEARCH_PLAYERS);
        crate::hash::hash_effect_player(hash, *chooser);
        crate::hash::hash_effect_player(hash, *library_owner);
    }
    hash.u32(u32::from(selection.maximum()));
    hash.bool(*optional);
    hash.u64(u64::try_from(steps.len()).expect("effect count"));
    for step in steps {
        match step {
            SelectedLibraryEffect::Reveal => hash.tag(tag::REVEAL),
            SelectedLibraryEffect::OrderRemainder => hash.tag(tag::ORDER_REMAINDER),
            SelectedLibraryEffect::Move {
                objects,
                destination,
                controller,
            } => {
                hash.tag(match objects {
                    LibraryMoveSet::Selected => tag::MOVE,
                    LibraryMoveSet::ObservedInLibrary => tag::MOVE_OBSERVED_IN_LIBRARY,
                    LibraryMoveSet::OrderedRemainder => tag::MOVE_ORDERED,
                });
                match destination {
                    Destination::OwnersHand => hash.tag(tag::OWNERS_HAND),
                    Destination::OwnersGraveyard => hash.tag(tag::OWNERS_GRAVEYARD),
                    Destination::Exile => hash.tag(tag::EXILE),
                    Destination::Battlefield { tapped } => {
                        hash.tag(tag::BATTLEFIELD);
                        hash.bool(*tapped);
                    }
                }
                if *controller != EffectPlayer::AbilityController {
                    hash.tag(tag::STEP_PLAYER);
                    crate::hash::hash_effect_player(hash, *controller);
                }
            }
            SelectedLibraryEffect::Shuffle {
                player,
                excluding_selected,
            } => {
                hash.tag(tag::SHUFFLE);
                hash.bool(*excluding_selected);
                if *player != EffectPlayer::AbilityController {
                    hash.tag(tag::STEP_PLAYER);
                    crate::hash::hash_effect_player(hash, *player);
                }
            }
            SelectedLibraryEffect::Place {
                objects,
                bottom,
                random,
            } => {
                hash.tag(match objects {
                    LibraryMoveSet::Selected => tag::PLACE,
                    LibraryMoveSet::ObservedInLibrary => tag::PLACE_OBSERVED,
                    LibraryMoveSet::OrderedRemainder => tag::PLACE_ORDERED,
                });
                hash.bool(*bottom);
                if *objects == LibraryMoveSet::ObservedInLibrary {
                    hash.bool(*random);
                }
            }
        }
    }
    true
}
