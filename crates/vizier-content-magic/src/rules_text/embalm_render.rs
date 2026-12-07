//! Decode the graveyard cost, timing and exact source-copy program of CR 702.128.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, ActivationSourceDisposition,
    ActivationTiming, DefinitionCatalog,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("embalm activation and source copy");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    super::decode::ProgramDecoder::new(program)?.require_action(ActionKind::Embalm)?;
    let [source, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::Embalm,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Graveyard]
        || activation.timing != ActivationTiming::Sorcery
        || activation.source_disposition != ActivationSourceDisposition::Exile
        || activation.taps_source
        || activation.is_mana_ability
        || activation.dynamic_mana_cost.is_some()
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || program.kind != ProgramKind::Resolution
        || !program.captures.is_empty()
        || inputs != &program.parameters
        || source.value_type != ValueType::Object
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
    {
        return Err(invalid());
    }
    let cost = activation.mana_cost.ok_or_else(invalid)?;
    let mut cost_tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if cost_tokens.is_empty() {
        cost_tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let mut tokens = vec![RulesTextToken::Text("Embalm ".to_owned())];
    tokens.extend(cost_tokens.clone());
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(cost_tokens);
        let mut subtypes = vec!["Zombie".to_owned()];
        for id in &face.type_line.subtypes {
            let name = &catalog
                .registries
                .subtypes
                .get(*id)
                .ok_or_else(invalid)?
                .external_id;
            if name != "Zombie" {
                subtypes.push(name.to_owned());
            }
        }
        tokens.push(RulesTextToken::Text(format!(", Exile this card from your graveyard: Create a token that's a copy of it, except it's a white {} with no mana cost. Embalm only as a sorcery.)", subtypes.join(" "))));
    }
    Ok(tokens)
}
