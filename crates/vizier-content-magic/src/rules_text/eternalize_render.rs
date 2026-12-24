//! Decode the activation and copiable exceptions without consulting Oracle text.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, ActivationSourceDisposition,
    ActivationTiming, DefinitionCatalog, ManaColor,
};
use vizier_rules::{ActionKind, Operation, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("eternalize activation and copy");
    let activation = ability.activation.as_ref().ok_or_else(invalid)?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [source, definition, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt {
            out: power,
            value: 4,
        },
        Operation::ConstInt {
            out: toughness,
            value: 4,
        },
        Operation::ApplyAction {
            kind: ActionKind::InstantiateCopy,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    let token = catalog.token(*token).ok_or_else(invalid)?;
    let [zombie] = token.type_line.subtypes.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Graveyard]
        || activation.timing != ActivationTiming::Sorcery
        || activation.source_disposition != ActivationSourceDisposition::Exile
        || activation.taps_source
        || !ability.targets.is_empty()
        || source.value_type != ValueType::Object
        || definition.value_type != ValueType::Definition
        || controller.value_type != ValueType::Player
        || inputs != &[*source, *definition, *controller, *power, *toughness]
        || token.colors.bits() != 4
        || !token.colors.contains(ManaColor::Black)
        || catalog
            .registries
            .subtypes
            .get(*zombie)
            .is_none_or(|s| s.external_id != "Zombie")
    {
        return Err(invalid());
    }
    let mut cost =
        super::fragments::mana_cost_tokens(catalog, activation.mana_cost.ok_or_else(invalid)?)?;
    if cost.is_empty() {
        cost.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    // A cost with a part beside mana is printed after a dash (702.129a).
    let parts = super::fragments::additional_cost_tokens(catalog, &ability.additional_costs)?;
    let mut lead = "Eternalize ";
    if !parts.is_empty() {
        lead = "Eternalize\u{2014}";
        cost.push(RulesTextToken::Text(", ".to_owned()));
        cost.extend(parts);
    }
    let mut output = vec![RulesTextToken::Text(lead.to_owned())];
    output.extend(cost.clone());
    if reminder {
        output.push(RulesTextToken::Text(" (".to_owned()));
        output.extend(cost);
        let mut subtypes = vec!["Zombie".to_owned()];
        for subtype in &face.type_line.subtypes {
            let name = &catalog
                .registries
                .subtypes
                .get(*subtype)
                .ok_or_else(invalid)?
                .external_id;
            if name != "Zombie" {
                subtypes.push(name.clone());
            }
        }
        output.push(RulesTextToken::Text(format!(
            ", Exile this card from your graveyard: Create a token that's a copy of it, except it's a 4/4 black {} with no mana cost. Eternalize only as a sorcery.)",
            subtypes.join(" "),
        )));
    }
    Ok(output)
}
