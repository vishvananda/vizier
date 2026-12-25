use super::{CostPaymentOption, SymbolExpansion, symbol_choices};
use crate::state::{Color, GameInt, ManaRequirement, VariableId};
use std::collections::BTreeMap;
use vizier_content_magic::{ManaKind, ManaSymbol};

fn previous(
    symbols: &[ManaSymbol],
    variables: &BTreeMap<VariableId, GameInt>,
) -> Option<Vec<CostPaymentOption>> {
    let mut options = vec![CostPaymentOption {
        requirements: vec![],
        life: 0,
        phyrexian: 0,
    }];
    for symbol in symbols {
        let choices = symbol_choices(symbol, variables)?;
        let mut next = Vec::new();
        for option in options {
            for choice in &choices {
                let mut selected = option.clone();
                if let Some(requirement) = choice.requirement {
                    selected.requirements.push(requirement);
                }
                selected.life = selected.life.checked_add(choice.life)?;
                selected.phyrexian += u32::from(choice.phyrexian);
                next.push(selected);
            }
        }
        options = next;
    }
    options.sort_by_key(|option| option.life);
    Some(options)
}

#[test]
fn shared_symbol_expansion_preserves_options_and_stable_life_preference() {
    let symbols = [
        ManaSymbol::Generic(0),
        ManaSymbol::Generic(2),
        ManaSymbol::Kind(ManaKind::Colorless),
        ManaSymbol::Kind(ManaKind::Blue),
        ManaSymbol::Snow,
        ManaSymbol::Variable,
        ManaSymbol::Hybrid(ManaKind::Blue, ManaKind::White),
        ManaSymbol::GenericHybrid(2, ManaKind::White),
        ManaSymbol::Phyrexian(ManaKind::Blue),
    ];
    for variable in [None, Some(-1_i64), Some(0), Some(3)] {
        let variables = variable
            .map(|value| (VariableId(0), GameInt::from(value)))
            .into_iter()
            .collect();
        for first in &symbols {
            for second in &symbols {
                for third in &symbols {
                    let terms = [first.clone(), second.clone(), third.clone()];
                    let shared = vizier_engine::cost_options::expand(
                        &SymbolExpansion {
                            variables: &variables,
                        },
                        CostPaymentOption {
                            requirements: vec![],
                            life: 0,
                            phyrexian: 0,
                        },
                        &terms,
                    )
                    .ok()
                    .map(|mut options| {
                        options.sort_by_key(|option| option.life);
                        options
                    });
                    assert_eq!(
                        shared,
                        previous(&terms, &variables),
                        "{terms:?} {variable:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn additional_cost_options_keep_duplicate_branches_and_skip_only_overflow() {
    let base = vec![
        CostPaymentOption {
            requirements: vec![ManaRequirement::Generic(1_i64.into())],
            life: 0,
            phyrexian: 0,
        },
        CostPaymentOption {
            requirements: vec![],
            life: u32::MAX,
            phyrexian: 0,
        },
    ];
    let blue = ManaRequirement::Colored(Color::Blue, 1_i64.into());
    let added = vec![
        CostPaymentOption {
            requirements: vec![blue],
            life: 0,
            phyrexian: 0,
        },
        CostPaymentOption {
            requirements: vec![],
            life: 2,
            phyrexian: 0,
        },
        CostPaymentOption {
            requirements: vec![],
            life: 2,
            phyrexian: 0,
        },
    ];
    let combined = CostPaymentOption::combine(base, &added);
    assert_eq!(
        combined,
        [
            CostPaymentOption {
                requirements: vec![ManaRequirement::Generic(1_i64.into()), blue],
                life: 0,
                phyrexian: 0,
            },
            CostPaymentOption {
                requirements: vec![ManaRequirement::Generic(1_i64.into())],
                life: 2,
                phyrexian: 0,
            },
            CostPaymentOption {
                requirements: vec![ManaRequirement::Generic(1_i64.into())],
                life: 2,
                phyrexian: 0,
            },
            CostPaymentOption {
                requirements: vec![blue],
                life: u32::MAX,
                phyrexian: 0,
            },
        ]
    );
}
