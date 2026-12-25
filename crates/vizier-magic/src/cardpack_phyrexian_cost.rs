use std::collections::BTreeMap;

use vizier_content_magic::{
    CardDefId, CostExprId, FaceDefId, ManaKind as SourceManaKind, ManaSymbol,
};

use super::{CardPack, map_state_color};
use crate::state::{GameInt, ManaRequirement, VariableId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CostPaymentOption {
    pub(crate) requirements: Vec<ManaRequirement>,
    pub(crate) life: u32,
    /// The Phyrexian symbols that this option pays with life (rule 107.4f).
    pub(crate) phyrexian: u32,
}

impl CardPack {
    pub(crate) fn locked_card_cost_payment_options(
        &self,
        card: CardDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<CostPaymentOption>> {
        self.locked_face_cost_payment_options(self.default_face(card)?.id, variables)
    }

    pub(crate) fn locked_face_cost_payment_options(
        &self,
        face: FaceDefId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<CostPaymentOption>> {
        let cost = self.catalog.face(face)?.mana_cost;
        if self.catalog.cost(cost)?.symbols.is_empty() {
            return Some(Vec::new());
        }
        self.locked_cost_payment_options(cost, variables)
    }

    /// Expands each Phyrexian symbol independently, retaining its life cost
    /// alongside the ordinary mana requirements for the chosen alternative.
    pub(crate) fn locked_cost_payment_options(
        &self,
        cost: CostExprId,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<CostPaymentOption>> {
        Self::mana_expression_payment_options(self.catalog.cost(cost)?, variables)
    }

    pub(crate) fn mana_expression_payment_options(
        cost: &vizier_content_magic::ManaCostExpr,
        variables: &BTreeMap<VariableId, GameInt>,
    ) -> Option<Vec<CostPaymentOption>> {
        let mut options = vizier_engine::cost_options::expand(
            &SymbolExpansion { variables },
            CostPaymentOption {
                requirements: Vec::new(),
                life: 0,
                phyrexian: 0,
            },
            &cost.symbols,
        )
        .ok()?;
        options.sort_by_key(|option| option.life);
        Some(options)
    }
}

impl CostPaymentOption {
    pub(crate) fn repeat(base: Vec<Self>, added: &[Self], count: u32) -> Vec<Self> {
        match vizier_engine::cost_options::combine_repeated(&AdditionalOptions, base, added, count)
        {
            Ok(options) => options,
            Err(never) => match never {},
        }
    }

    pub(crate) fn combine(base: Vec<Self>, added: &[Self]) -> Vec<Self> {
        match vizier_engine::cost_options::combine(&AdditionalOptions, base, added) {
            Ok(options) => options,
            Err(never) => match never {},
        }
    }
}

struct AdditionalOptions;
impl vizier_engine::cost_options::CombinationRules for AdditionalOptions {
    type Cost = CostPaymentOption;
    type Choice = CostPaymentOption;
    type Error = std::convert::Infallible;
    fn combine(
        &self,
        base: &CostPaymentOption,
        additional: &CostPaymentOption,
    ) -> Result<Option<CostPaymentOption>, Self::Error> {
        // Additional-cost expansion historically omits only the overflowing
        // branch, whereas symbol expansion refuses the entire calculation.
        let Some(life) = base.life.checked_add(additional.life) else {
            return Ok(None);
        };
        let mut combined = base.clone();
        combined
            .requirements
            .extend_from_slice(&additional.requirements);
        combined.life = life;
        combined.phyrexian = base.phyrexian.saturating_add(additional.phyrexian);
        Ok(Some(combined))
    }
}

struct SymbolExpansion<'a> {
    variables: &'a BTreeMap<VariableId, GameInt>,
}
impl vizier_engine::cost_options::CombinationRules for SymbolExpansion<'_> {
    type Cost = CostPaymentOption;
    type Choice = SymbolChoice;
    type Error = ();
    fn combine(
        &self,
        base: &CostPaymentOption,
        choice: &SymbolChoice,
    ) -> Result<Option<CostPaymentOption>, ()> {
        let mut selected = base.clone();
        if let Some(requirement) = choice.requirement {
            selected.requirements.push(requirement);
        }
        selected.life = selected.life.checked_add(choice.life).ok_or(())?;
        selected.phyrexian = selected
            .phyrexian
            .saturating_add(u32::from(choice.phyrexian));
        Ok(Some(selected))
    }
}
impl vizier_engine::cost_options::ExpansionRules for SymbolExpansion<'_> {
    type Term = ManaSymbol;
    fn choices(&self, symbol: &ManaSymbol) -> Result<Vec<SymbolChoice>, ()> {
        symbol_choices(symbol, self.variables).ok_or(())
    }
}

#[derive(Clone, Copy)]
struct SymbolChoice {
    requirement: Option<ManaRequirement>,
    life: u32,
    phyrexian: bool,
}

fn symbol_choices(
    symbol: &ManaSymbol,
    variables: &BTreeMap<VariableId, GameInt>,
) -> Option<Vec<SymbolChoice>> {
    let requirement = match symbol {
        ManaSymbol::Generic(value) => ManaRequirement::Generic(i64::from(*value).into()),
        ManaSymbol::Kind(SourceManaKind::Colorless) => ManaRequirement::Colorless(1_i64.into()),
        ManaSymbol::Kind(kind) => ManaRequirement::Colored(map_state_color(*kind)?, 1_i64.into()),
        ManaSymbol::GenericHybrid(value, kind) => {
            return Some(vec![
                SymbolChoice {
                    requirement: Some(ManaRequirement::Colored(
                        map_state_color(*kind)?,
                        1_i64.into(),
                    )),
                    life: 0,
                    phyrexian: false,
                },
                SymbolChoice {
                    requirement: Some(ManaRequirement::Generic(i64::from(*value).into())),
                    life: 0,
                    phyrexian: false,
                },
            ]);
        }
        ManaSymbol::Snow => ManaRequirement::Snow(1_i64.into()),
        ManaSymbol::Variable => ManaRequirement::Generic(
            variables
                .get(&VariableId(0))
                .copied()
                .filter(|value| *value >= GameInt::ZERO)?,
        ),
        ManaSymbol::Hybrid(first, second) => {
            let first = map_state_color(*first)?;
            let second = map_state_color(*second)?;
            ManaRequirement::Hybrid(first.min(second), first.max(second), 1_i64.into())
        }
        ManaSymbol::PhyrexianHybrid(first, second) => {
            let first = map_state_color(*first)?;
            let second = map_state_color(*second)?;
            return Some(vec![
                SymbolChoice {
                    requirement: Some(ManaRequirement::Hybrid(
                        first.min(second),
                        first.max(second),
                        1_i64.into(),
                    )),
                    life: 0,
                    phyrexian: false,
                },
                SymbolChoice {
                    requirement: None,
                    life: 2,
                    phyrexian: true,
                },
            ]);
        }
        ManaSymbol::Phyrexian(kind) => {
            return Some(vec![
                SymbolChoice {
                    requirement: Some(ManaRequirement::Colored(
                        map_state_color(*kind)?,
                        1_i64.into(),
                    )),
                    life: 0,
                    phyrexian: false,
                },
                SymbolChoice {
                    requirement: None,
                    life: 2,
                    phyrexian: true,
                },
            ]);
        }
    };
    Some(vec![SymbolChoice {
        requirement: Some(requirement),
        life: 0,
        phyrexian: false,
    }])
}

#[cfg(test)]
pub(super) use tests::each_phyrexian_symbol_has_an_independent_mana_or_life_choice;

#[cfg(test)]
#[path = "cardpack_cost_options_tests.rs"]
mod expansion_tests;

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::CardPack;
    use crate::state::{Color, ManaRequirement};

    pub(crate) fn each_phyrexian_symbol_has_an_independent_mana_or_life_choice() {
        let pack = CardPack::from_json_lines(
            r#"{"oracle_id":"00000000-0000-4000-8000-00000000f330","name":"Generic Blue Phyrexian Spell","layout":"normal","mana_cost":"{1}{U/P}{U/P}","type_line":"Artifact Creature — Construct","oracle_text":"({U/P} can be paid with either {U} or 2 life.)","power":"1","toughness":"1"}"#,
        ).expect("compile generic spell");
        let card = pack
            .id_for_name("Generic Blue Phyrexian Spell")
            .expect("card");
        let options = pack
            .locked_card_cost_payment_options(card, &BTreeMap::new())
            .expect("cost");
        assert_eq!(
            options.iter().map(|option| option.life).collect::<Vec<_>>(),
            [0, 2, 2, 4]
        );
        assert_eq!(
            options[0].requirements,
            vec![
                ManaRequirement::Generic(1_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
                ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            ]
        );
        assert_eq!(
            options[3].requirements,
            vec![ManaRequirement::Generic(1_i64.into())]
        );
    }
}
