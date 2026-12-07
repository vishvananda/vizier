//! Render conditional mana from typed selectors and branch dataflow.

use std::collections::{BTreeMap, BTreeSet};

use vizier_rules::{
    ActionKind, IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, ProgramKind, QueryKind,
    RegionKind, Register, SelectorKind, ValueType,
};

use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, ManaKind, ManaSymbol};

use super::decode::ProgramDecoder;
#[path = "decode_uniform_mana_choice.rs"]
mod uniform_choice;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject,
};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn append_mana_per_source_counter(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    kind: ManaKind,
    counter: crate::CounterKind,
) {
    output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
    output.text(" for each ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" on ");
    output.extend(object_subject(catalog, face, false));
}

pub(super) fn render_choices(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability.activation.as_ref().ok_or(invalid())?;
    let choices = decode_choices(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    for (index, choice) in choices.iter().enumerate() {
        if index > 0 {
            output.text(" or ");
        }
        for kind in choice {
            output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(*kind)));
        }
    }
    output.text(".");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

pub(crate) fn decode_choices(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<Vec<ManaKind>>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .filter(|activation| activation.is_mana_ability)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated mana-choice ability",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "mana-choice resolution program",
        ))?;
    let choices = uniform_choice::decode(program, &activation.mana_kind_choices)
        .map_or_else(|| ProgramDecoder::new(program)?.mana_choices(), Ok)?;
    let discriminators = choices
        .iter()
        .filter_map(|choice| choice.first().copied())
        .collect::<Vec<_>>();
    if discriminators != activation.mana_kind_choices {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "mana-choice activation discriminators",
        ));
    }
    Ok(choices)
}

pub(super) fn is_any_color_choice(choices: &[ManaKind]) -> bool {
    choices.len() == 5
        && [
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ]
        .into_iter()
        .all(|kind| choices.contains(&kind))
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("conditional mana selector and branch dataflow")
}

#[derive(Clone, Default, PartialEq, Eq)]
struct ObjectFilter {
    card_types: u8,
    controller: Option<Register>,
    subtypes: Vec<String>,
}

#[derive(Clone, Default)]
struct Values {
    integers: BTreeMap<Register, i64>,
    subtypes: BTreeMap<Register, String>,
    regions: BTreeSet<Register>,
    sets: BTreeMap<Register, ObjectFilter>,
    counts: BTreeMap<Register, ObjectFilter>,
    predicates: BTreeMap<Register, ObjectFilter>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Mana {
    kind: ManaKind,
    amount: u32,
}

enum Branch {
    Mana(Mana),
    If {
        predicate: ObjectFilter,
        yes: Box<Branch>,
        no: Box<Branch>,
    },
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player || program.kind != ProgramKind::ActivatedCost {
        return Err(invalid());
    }
    let Some((Operation::Return, operations)) = program.operations.split_last() else {
        return Err(invalid());
    };
    let branch = decode(operations, *player, Values::default())?;
    let (conditions, enhanced, base) = conjunction(&branch)?;
    let activation = ability
        .activation
        .as_ref()
        .filter(|activation| activation.is_mana_ability)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Add ");
    append_mana(&mut output, base);
    output.text(". If you control ");
    for (index, condition) in conditions.iter().enumerate() {
        if condition.controller != Some(*player)
            || condition.subtypes.is_empty()
            || condition.card_types != crate::PermanentType::Land.runtime_bit()
        {
            return Err(invalid());
        }
        if index > 0 {
            output.text(" and ");
        }
        let noun = condition.subtypes.join(" ");
        output.text(if noun.starts_with(['A', 'E', 'I', 'O', 'U']) {
            "an "
        } else {
            "a "
        });
        // Subtype tokens preserve effective text-word substitutions.
        for (index, subtype) in condition.subtypes.iter().enumerate() {
            if index > 0 {
                output.text(" ");
            }
            let id = catalog
                .registries
                .subtypes
                .id_for(subtype)
                .ok_or_else(invalid)?;
            output.token(RulesTextToken::Subtype(id, super::TermCase::Canonical));
        }
    }
    output.text(", add ");
    append_mana(&mut output, enhanced);
    output.text(" instead.");
    output.extend(activation_suffix(catalog, face, activation));
    Ok(output.finish())
}

fn append_mana(output: &mut TokenBuilder, mana: Mana) {
    for _ in 0..mana.amount {
        output.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(mana.kind)));
    }
}

fn conjunction(branch: &Branch) -> Result<(Vec<&ObjectFilter>, Mana, Mana), RulesTextErrorKind> {
    let mut conditions = Vec::new();
    let mut current = branch;
    let mut base = None;
    while let Branch::If { predicate, yes, no } = current {
        let Branch::Mana(fallback) = no.as_ref() else {
            return Err(invalid());
        };
        if base.is_some_and(|base| base != *fallback) {
            return Err(invalid());
        }
        base = Some(*fallback);
        conditions.push(predicate);
        current = yes;
    }
    let Branch::Mana(enhanced) = current else {
        return Err(invalid());
    };
    Ok((conditions, *enhanced, base.ok_or_else(invalid)?))
}

fn decode(
    operations: &[Operation],
    player: Register,
    mut values: Values,
) -> Result<Branch, RulesTextErrorKind> {
    let mut result = None;
    for operation in operations {
        if result.is_some() {
            return Err(invalid());
        }
        match operation {
            Operation::ConstInt { out, value } => {
                values.integers.insert(*out, *value);
            }
            Operation::ConstSubtype { out, value } => {
                values.subtypes.insert(*out, value.clone());
            }
            Operation::ResolveRegion {
                out,
                kind: RegionKind::Battlefield,
                owner: None,
            } => {
                values.regions.insert(*out);
            }
            Operation::Select {
                out,
                selector,
                inputs,
                maximum,
            } if *maximum == MAXIMUM_BOUNDED_ITEMS => {
                let selected = select(*selector, inputs, &values)?;
                values.sets.insert(*out, selected);
            }
            Operation::Query {
                out,
                kind: QueryKind::ObjectSetSize,
                inputs,
            } => {
                let [objects] = inputs.as_slice() else {
                    return Err(invalid());
                };
                values
                    .counts
                    .insert(*out, values.sets.get(objects).cloned().ok_or_else(invalid)?);
            }
            Operation::CompareInt {
                out,
                left,
                right,
                comparison: IntegerComparison::GreaterThan,
            } if values.integers.get(right) == Some(&0) => {
                values
                    .predicates
                    .insert(*out, values.counts.get(left).cloned().ok_or_else(invalid)?);
            }
            Operation::If {
                condition,
                then_operations,
                else_operations,
            } => {
                result = Some(Branch::If {
                    predicate: values
                        .predicates
                        .get(condition)
                        .cloned()
                        .ok_or_else(invalid)?,
                    yes: Box::new(decode(then_operations, player, values.clone())?),
                    no: Box::new(decode(else_operations, player, values.clone())?),
                });
            }
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            } => {
                result = Some(Branch::Mana(decode_mana(inputs, player, &values)?));
            }
            _ => return Err(invalid()),
        }
    }
    result.ok_or_else(invalid)
}

fn select(
    kind: SelectorKind,
    inputs: &[Register],
    values: &Values,
) -> Result<ObjectFilter, RulesTextErrorKind> {
    match (kind, inputs) {
        (SelectorKind::ObjectsInRegion, [region]) if values.regions.contains(region) => {
            Ok(ObjectFilter::default())
        }
        (SelectorKind::ObjectsInRegionByCardType, [region, types])
            if values.regions.contains(region) =>
        {
            let card_types = values
                .integers
                .get(types)
                .copied()
                .and_then(|value| u8::try_from(value).ok())
                .ok_or_else(invalid)?;
            Ok(ObjectFilter {
                card_types,
                ..ObjectFilter::default()
            })
        }
        (SelectorKind::ObjectsInSetControlledByPlayer, [objects, player]) => {
            let mut filter = values.sets.get(objects).cloned().ok_or_else(invalid)?;
            if filter
                .controller
                .is_some_and(|controller| controller != *player)
            {
                return Err(invalid());
            }
            filter.controller = Some(*player);
            Ok(filter)
        }
        (SelectorKind::ObjectsInSetWithSubtype, [objects, subtype]) => {
            let mut filter = values.sets.get(objects).cloned().ok_or_else(invalid)?;
            filter
                .subtypes
                .push(values.subtypes.get(subtype).cloned().ok_or_else(invalid)?);
            Ok(filter)
        }
        _ => Err(invalid()),
    }
}

fn decode_mana(
    inputs: &[Register],
    player: Register,
    values: &Values,
) -> Result<Mana, RulesTextErrorKind> {
    let [recipient, kind, amount] = inputs else {
        return Err(invalid());
    };
    if *recipient != player {
        return Err(invalid());
    }
    let kind = super::decode_support::decode_mana_kind(
        values.integers.get(kind).copied().ok_or_else(invalid)?,
    )?;
    let amount = values
        .integers
        .get(amount)
        .copied()
        .and_then(|value| u32::try_from(value).ok())
        .filter(|amount| *amount > 0 && *amount <= u32::from(MAXIMUM_BOUNDED_ITEMS))
        .ok_or_else(invalid)?;
    Ok(Mana { kind, amount })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditional_render_rejects_extra_effects_wrong_recipients_and_unequal_fallbacks() {
        crate::rules_text::trigger_render::entry_damage_source::tests::entry_source_requires_only_its_own_registered_type();
        super::super::blight_render::assert_additional_cost_reminder_handles_single_plural_and_reminder_policy();
        super::super::cantrip_render_tests::assert_ranged_tap_targets_use_the_legal_target_decoder(
        );
        crate::rules_text::assert_packet_contracts();
        super::super::misc_render::token_colors_tests::assert_multicolor_token_oracle_conjunctions(
        );
        super::super::one_or_both_render::tests::
            assert_simple_target_exile_rendering_includes_activation();
        super::super::numeric_render::channel_tests::
            assert_discarded_channel_damage_source_renders_as_it();
        let player = Register::new(0, ValueType::Player);
        let kind = Register::new(1, ValueType::Int);
        let amount = Register::new(2, ValueType::Int);
        let mut operations = vec![
            Operation::ConstInt {
                out: kind,
                value: 0,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
        ];
        assert!(decode(&operations, player, Values::default()).is_ok());
        assert!(
            decode(
                &operations,
                Register::new(3, ValueType::Player),
                Values::default()
            )
            .is_err()
        );
        operations.push(operations[2].clone());
        assert!(decode(&operations, player, Values::default()).is_err());
        for inner_amount in [1, 2] {
            let mana = |amount| {
                Box::new(Branch::Mana(Mana {
                    kind: ManaKind::Colorless,
                    amount,
                }))
            };
            let branch = Branch::If {
                predicate: ObjectFilter::default(),
                yes: Box::new(Branch::If {
                    predicate: ObjectFilter::default(),
                    yes: mana(3),
                    no: mana(inner_amount),
                }),
                no: mana(1),
            };
            assert_eq!(conjunction(&branch).is_ok(), inner_amount == 1);
        }
        assert!(!is_any_color_choice(&[ManaKind::Green, ManaKind::White]));
        assert!(is_any_color_choice(&[
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ]));
    }
}
