//! Lower typed alternative spell branches to the existing casting choices.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::Ruleset;

use crate::compiler_casting_text_forms::{self, TextChange};
use crate::{AbilityAst, CardCoverage, CompiledAbility, ManaCostExpr, NormalizedCard};

use super::{LowerRequest, casting, lower_and_record, lowering};

#[derive(Clone, Copy)]
enum Form {
    Awaken,
    Entwine,
    TextChange(TextChange),
}

impl Form {
    fn keyword(self) -> &'static str {
        match self {
            Self::Awaken => "Awaken",
            Self::Entwine => "Entwine",
            Self::TextChange(kind) => kind.keyword(),
        }
    }
}

pub(super) struct Branch<'a> {
    form: Form,
    cost: &'a ir::Cost,
    paid: &'a ir::Ability,
    unpaid: &'a ir::Ability,
}

impl<'a> Branch<'a> {
    pub(super) fn from_ability(mut ability: &'a ir::Ability) -> Option<Self> {
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        let ir::Ability::CostBranch {
            keyword,
            cost,
            paid,
            unpaid,
        } = ability
        else {
            return None;
        };
        let form = match keyword.as_str() {
            "Awaken" => Form::Awaken,
            "Entwine" => Form::Entwine,
            "Cleave" => Form::TextChange(TextChange::Cleave),
            "Overload" => Form::TextChange(TextChange::Overload),
            _ => return None,
        };
        Some(Self {
            form,
            cost,
            paid,
            unpaid,
        })
    }

    pub(super) fn extra_clauses(&self) -> usize {
        usize::from(!matches!(self.form, Form::Entwine))
    }

    pub(super) fn lower(
        self,
        face: usize,
        clauses: &[(usize, &str)],
        source: lowering::Source<'_>,
        ruleset: &Ruleset,
        coverage: &mut CardCoverage,
    ) -> Option<CompiledAbility> {
        if matches!(self.form, Form::Entwine) {
            let [(_, clause)] = clauses else {
                return None;
            };
            let (body, declaration) = clause.rsplit_once('\n')?;
            if !declaration.starts_with("Entwine") {
                return None;
            }
            let (ast, syntax, mechanic) = self.entwine(lowering::Source {
                clause: Some(body),
                ..source
            })?;
            return record_spell(ast, syntax, mechanic, face, source.text, ruleset, coverage);
        }
        let keyword = self.form.keyword();
        let [(_, first), (_, second)] = clauses else {
            return None;
        };
        let (declaration, body) = match (first.starts_with(keyword), second.starts_with(keyword)) {
            (true, false) => (*first, *second),
            (false, true) => (*second, *first),
            _ => return None,
        };
        let cost = casting::parsed_mana_cost(self.cost)?;
        let mut ordinary = match self.form {
            Form::Entwine => return None,
            Form::Awaken => {
                let awaken = awaken_spec(self.unpaid, self.paid, cost)?;
                let heading = format!("Awaken {}—", awaken.amount);
                if !casting::cost_declaration_matches(declaration, &heading, &awaken.mana_cost) {
                    return None;
                }
                let mut ordinary = spell(self.unpaid, face, body, source, ruleset, coverage)?;
                crate::compiler_awaken::add_form(&mut ordinary, awaken, ruleset).ok()?;
                crate::compiler_awaken::record(coverage);
                ordinary
            }
            Form::TextChange(kind) => {
                if !casting::cost_declaration_matches(declaration, &format!("{keyword} "), &cost) {
                    return None;
                }
                // Bracket-free spellings supply presentation hints only. Both
                // branches' announcements and effects come from their ASTs.
                let cleave = if kind == TextChange::Cleave {
                    Some(crate::compiler_cleave::forms(body).ok()?)
                } else {
                    None
                };
                let (normal_text, paid_text) =
                    cleave.as_ref().map_or((body, body), |(normal, paid)| {
                        (normal.as_str(), paid.as_str())
                    });
                let mut ordinary =
                    spell(self.unpaid, face, normal_text, source, ruleset, coverage)?;
                let mut paid = spell(self.paid, face, paid_text, source, ruleset, coverage)?;
                let mode_bound_search = !plain_modes(&ordinary.ast) || !plain_modes(&paid.ast);
                if mode_bound_search {
                    if kind != TextChange::Cleave {
                        return None;
                    }
                    ordinary =
                        selected_search_spell(self.unpaid, face, normal_text, ruleset, coverage)?;
                    paid = selected_search_spell(self.paid, face, paid_text, ruleset, coverage)?;
                }
                if !plain_modes(&ordinary.ast) || !plain_modes(&paid.ast) {
                    return None;
                }
                compiler_casting_text_forms::add_form(
                    &mut ordinary,
                    &paid,
                    cost,
                    kind,
                    ruleset,
                    mode_bound_search,
                )
                .ok()?;
                compiler_casting_text_forms::record(coverage, kind);
                ordinary
            }
        };
        source.text.clone_into(&mut ordinary.source);
        Some(ordinary)
    }

    fn entwine(&self, source: lowering::Source<'_>) -> Option<lowering::Lowered> {
        let ir::Ability::Spell { announcement, body } = self.unpaid else {
            return None;
        };
        let ir::Ability::Spell {
            announcement: paid,
            body: paid_body,
        } = self.paid
        else {
            return None;
        };
        let original = announcement.modes.as_ref()?;
        let all = i64::try_from(original.options.len()).ok()?;
        let selection = paid.modes.as_ref()?;
        if original.rules.repetition != ir::ModeRepetition::OnceEach
            || original.rules.surcharge.is_some()
            || !matches!(selection.count, ir::ModeCount { minimum: ir::Expr::Constant(min), maximum: ir::Expr::Constant(max) } if min == all && max == all)
        {
            return None;
        }
        let mut paid = paid.clone();
        paid.modes.as_mut()?.count = original.count.clone();
        if serde_json::to_vec(&paid).ok()? != serde_json::to_vec(announcement).ok()?
            || !body.instructions.is_empty()
            || !paid_body.instructions.is_empty()
        {
            return None;
        }
        let [(ast, _, _)] =
            <[_; 1]>::try_from(lowering::ability(self.unpaid, false, None, None, source)?).ok()?;
        crate::compiler_modal::entwine::apply(ast, entwine_cost(self.cost)?)
    }
}

pub(super) fn finish(card: &mut NormalizedCard, coverage: &CardCoverage) {
    card.keywords.retain(|keyword| {
        let syntax = match keyword.as_str() {
            "Awaken" => "keyword.awaken",
            "Cleave" => "keyword.cleave",
            "Overload" => "keyword.overload",
            "Entwine" => "modal.entwine",
            _ => return true,
        };
        !coverage.syntax_forms.contains(syntax)
    });
}

fn entwine_cost(cost: &ir::Cost) -> Option<crate::ability_spec::EntwineCostSpec> {
    use crate::{AdditionalCostExtension, AdditionalCostSpec, ManaSymbol, TargetSpecPredicate};
    if let Some(mana_cost) = casting::parsed_mana_cost(cost) {
        return (!mana_cost.symbols.contains(&ManaSymbol::Variable)).then_some(
            crate::ability_spec::EntwineCostSpec {
                mana_cost,
                additional_costs: Vec::new(),
            },
        );
    }
    let [
        ir::CostPart::Sacrifice {
            choose: Some(ir::Count::Exactly(ir::Expr::Constant(count))),
            objects,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if !matches!(
        objects.battlefield_filter()?,
        ir::ObjectFilter::CardType(CardType::Land)
    ) {
        return None;
    }
    let count = u16::try_from(*count).ok().filter(|count| *count > 0)?;
    let predicate = TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land]);
    let sacrifice = if count == 1 {
        AdditionalCostSpec::Sacrifice(predicate)
    } else {
        AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificePermanents {
            predicate,
            count,
        })
    };
    Some(crate::ability_spec::EntwineCostSpec {
        mana_cost: ManaCostExpr {
            symbols: Vec::new(),
        },
        additional_costs: vec![sacrifice],
    })
}

fn spell(
    ability: &ir::Ability,
    face: usize,
    text: &str,
    source: lowering::Source<'_>,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
) -> Option<CompiledAbility> {
    let lowered = lowering::ability(
        ability,
        false,
        None,
        None,
        lowering::Source {
            text,
            clause: Some(text),
            ..source
        },
    )?;
    let [(ast @ AbilityAst::SpellEffects(_), syntax, mechanic)]: [lowering::Lowered; 1] =
        lowered.try_into().ok()?
    else {
        return None;
    };
    record_spell(ast, syntax, mechanic, face, text, ruleset, coverage)
}

// Only a complete spell search with mode-owned typed selection can replace a
// legacy top-level resolution choice; never discard branch metadata.
fn selected_search_spell(
    mut ability: &ir::Ability,
    face: usize,
    text: &str,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
) -> Option<CompiledAbility> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    let (ast, syntax, mechanic) = lowering::selected_library_spell(announcement, body)?;
    record_spell(ast, syntax, mechanic, face, text, ruleset, coverage)
}

fn record_spell(
    ast: AbilityAst,
    syntax: &'static str,
    mechanic: &'static str,
    face: usize,
    text: &str,
    ruleset: &Ruleset,
    coverage: &mut CardCoverage,
) -> Option<CompiledAbility> {
    let mut compiled = Vec::new();
    lower_and_record(
        LowerRequest {
            ast,
            syntax,
            mechanic,
            source: text.to_owned(),
            face,
            ability: 0,
        },
        ruleset,
        &mut compiled,
        coverage,
    );
    let [ability]: [CompiledAbility; 1] = compiled.try_into().ok()?;
    Some(ability)
}

// Alternate modes store only their targets, effects, and duration. Reject
// any branch-owned declaration the mode builder would otherwise discard.
fn plain_modes(ability: &AbilityAst) -> bool {
    matches!(ability, AbilityAst::SpellEffects(spell)
        if spell.additional_costs.is_empty()
            && spell.target_count_cost_increase.is_none()
            && spell.mode_choice.is_none()
            && spell.casting_restriction.is_none()
            && spell.variable_mana_requirement.is_none()
            && spell.variable_maximum.is_none()
            && spell.variable_definition.is_none()
            && spell.resolution_payment.is_none()
            && spell.resolution_sacrifice.is_none()
            && spell.resolution_object_choice.is_none())
}

fn awaken_spec(
    unpaid: &ir::Ability,
    paid: &ir::Ability,
    mana_cost: ManaCostExpr,
) -> Option<crate::AwakenSpec> {
    use ir::{Expr, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    let ir::Ability::Spell {
        announcement: ordinary,
        body: ordinary_body,
    } = unpaid
    else {
        return None;
    };
    let ir::Ability::Spell {
        announcement: awakened,
        body: awakened_body,
    } = paid
    else {
        return None;
    };
    let (land, paid_targets) = awakened.targets.split_last()?;
    let (animation, paid_body) = awakened_body.instructions.split_last()?;
    if ordinary.modes.is_some()
        || awakened.modes.is_some()
        || serde_json::to_vec(ordinary.targets.as_slice()).ok()?
            != serde_json::to_vec(paid_targets).ok()?
        || serde_json::to_vec(ordinary_body.instructions.as_slice()).ok()?
            != serde_json::to_vec(paid_body).ok()?
    {
        return None;
    }
    let ir::Instruction::Effect {
        operation:
            ir::Operation::Keyword {
                actor: PlayerSet::One(PlayerRef::AbilityController),
                action:
                    ir::KeywordAction::Awaken {
                        object: ObjectRef::Target { slot, index: 0 },
                        amount: Expr::Constant(amount),
                    },
            },
        ..
    } = animation
    else {
        return None;
    };
    let ObjectFilter::AllOf(filter) = &land.filter else {
        return None;
    };
    if land.slot.0 != slot.0
        || usize::from(land.slot.0) != paid_targets.len()
        || land.chooser.is_some()
        || land.distribute.is_some()
        || land.players.is_some()
        || !land.constraints.is_empty()
        || !matches!(land.count, ir::Count::Exactly(Expr::Constant(1)))
        || !lowering::target_domain(land, &ir::ObjectKind::Permanent, ir::EventZone::Battlefield)
        || !matches!(
            filter.as_slice(),
            [
                ObjectFilter::CardType(CardType::Land),
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            ] | [
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
                ObjectFilter::CardType(CardType::Land)
            ]
        )
    {
        return None;
    }
    Some(crate::AwakenSpec {
        amount: u16::try_from(*amount).ok()?,
        mana_cost,
    })
}
