use crate::{AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate};
use vizier_rules::{ActionKind, Operation, ProgramKind, QueryKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, ability_activation_prefix, activation_suffix};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render_shuffle(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("library shuffle owner");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [parameter] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        binding @ ..,
        Operation::ApplyAction {
            kind: ActionKind::ShuffleLibrary,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let text = match (binding, ability.targets.as_slice()) {
        ([], [])
            if parameter.value_type == ValueType::Player && inputs.as_slice() == [*parameter] =>
        {
            "Shuffle your library."
        }
        (
            [
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::Query {
                    out: owner,
                    kind: QueryKind::TargetController,
                    inputs: query_inputs,
                },
            ],
            [target_spec],
        ) if parameter.value_type == ValueType::Target
            && parameter == target
            && owner.value_type == ValueType::Player
            && query_inputs.as_slice() == [*parameter]
            && inputs.as_slice() == [*owner]
            && target_spec.predicate == TargetPredicate::Player
            && target_spec.minimum == 1
            && target_spec.maximum == 1 =>
        {
            "Target player shuffles their library."
        }
        _ => return Err(invalid()),
    };
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text(text);
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_basic_land_to_battlefield(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "basic-land library search resolution program",
        ))?;
    if program.kind != ProgramKind::Resolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic-land library search program kind",
        ));
    }
    ProgramDecoder::new(program)?.search_library_to_battlefield()?;
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic-land library search choice",
        ));
    };
    let TargetPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = &choice.predicate
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic-land library search predicate",
        ));
    };
    let land = catalog.registries.card_types.id_for("Land").ok_or(
        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::CardType),
    )?;
    let basic = catalog.registries.supertypes.id_for("Basic").ok_or(
        RulesTextErrorKind::InvalidProgramShape("basic supertype registry entry"),
    )?;
    if *zone != AbilityZone::Library
        || choice.minimum != 0
        || choice.maximum != 1
        || card_types.as_slice() != [land]
        || required_supertypes.as_slice() != [basic]
        || !required_subtypes.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "basic-land library search bounds",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text(
        "Search your library for a basic land card, put that card onto the battlefield, then shuffle.",
    );
    Ok(output.finish())
}

pub(super) fn render_activated_basic_land(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("activated basic-land selection");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let arrival = |shuffle| {
        super::selected_movement_decode::battlefield_arrives_tapped(
            program,
            vizier_rules::RegionKind::Library,
            shuffle,
        )
    };
    let (shuffle, tapped) = match arrival(true) {
        Ok(tapped) => (true, tapped),
        Err(_) => (false, arrival(false)?),
    };
    let choice = ability
        .resolution_object_choice
        .as_ref()
        .ok_or_else(invalid)?;
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or_else(invalid)?;
    let basic = catalog
        .registries
        .supertypes
        .id_for("Basic")
        .ok_or_else(invalid)?;
    let controller = crate::TriggerPlayer::AbilityController;
    if choice.predicate
        != (TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types: vec![land],
            required_supertypes: vec![basic],
            required_subtypes: Vec::new(),
        })
        || choice.source_player != controller
        || choice.chooser != controller
        || choice.minimum != 0
        || choice.maximum != 1
        || choice.reveal
    {
        return Err(invalid());
    }
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Search your library for a basic land card, put it onto the battlefield");
    if tapped {
        output.text(" tapped");
    }
    output.text(if shuffle { ", then shuffle." } else { "." });
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(super) fn render_basic_land_to_hand(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("basic-land search to hand");
    ProgramDecoder::new(super::misc_render::resolution_program(catalog, ability)?)?
        .search_library_to_hand()?;
    let choice = ability
        .resolution_object_choice
        .as_ref()
        .ok_or_else(invalid)?;
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or_else(invalid)?;
    let basic = catalog
        .registries
        .supertypes
        .id_for("Basic")
        .ok_or_else(invalid)?;
    if choice.predicate
        != (TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types: vec![land],
            required_supertypes: vec![basic],
            required_subtypes: Vec::new(),
        })
        || choice.minimum != 0
        || choice.maximum != 1
        || !choice.reveal
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Search your library for a basic land card, reveal it, put it into your hand, then shuffle.".to_owned())])
}
