use crate::{EffectSpec, ManaColor, ManaSymbol, ModeChoiceSpec, ModeSpec};

pub(super) fn mana_combination(
    first: ManaColor,
    second: ManaColor,
    amount: u32,
) -> Option<ModeChoiceSpec> {
    let count = u16::try_from(amount.checked_add(1)?).ok()?;
    (first != second && amount > 1 && count <= vizier_rules::MAXIMUM_BOUNDED_ITEMS).then_some(())?;
    let modes = (0..=amount)
        .rev()
        .map(|leading| ModeSpec {
            targets: Vec::new(),
            effects: split_mana_effects(first, leading, second, amount - leading),
            duration: None,
        })
        .collect::<Vec<_>>();
    Some(ModeChoiceSpec {
        allow_repetition: false,
        extension: crate::ModeChoiceExtension {
            choose_on_resolution: false,
            commander_both: false,
            spree_costs: Vec::new(),
            awaken: None,
            cleave: None,
            overload: None,
            escalate: None,
            entwine: None,
        },
        minimum: 1,
        maximum: 1,
        modes,
    })
}

fn split_mana_effects(
    first: ManaColor,
    leading: u32,
    second: ManaColor,
    trailing: u32,
) -> Vec<EffectSpec> {
    [(first, leading), (second, trailing)]
        .into_iter()
        .filter(|(_, amount)| *amount > 0)
        .map(|(color, amount)| {
            crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
                choices: crate::ability_spec::repeated_mana_outputs(&[color], amount),
                recipient: crate::ResourceRecipient::ActivatingPlayer,
                stored_kind: None,
                dynamic_count: None,
                validation: false,
            })
        })
        .collect()
}

pub(super) fn parse_mana_symbol(value: &str) -> Option<ManaSymbol> {
    // Activation and casting costs share the catalog's typed symbol vocabulary.
    // Explicit {0} is handled by the activation envelope, not as a mana unit.
    let symbol = crate::catalog_builder::parse_mana_symbol(value).ok()?;
    (symbol != ManaSymbol::Generic(0)).then_some(symbol)
}
