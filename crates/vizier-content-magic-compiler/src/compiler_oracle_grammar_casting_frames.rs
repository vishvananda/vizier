//! Alternative costs with existing face-local casting procedures.

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

use crate::compiler_escape::EscapeSpec;
use crate::compiler_mayhem::MayhemSpec;
use crate::compiler_mutate::{self, MutateDeclaration};
use crate::compiler_splice::{SpliceQualificationSpec, SpliceSpec};
use crate::source::NormalizedFace;
use crate::{CardCoverage, FrameSyntax, FrameSyntaxSubject, ManaCostExpr, NormalizedCard};

use super::super::lowering::splice_cost;
use super::{
    Lowered, bind_mana_cost, bind_printed_declaration, bind_printed_form, parsed_mana_cost,
    parsed_mana_symbols, printed_mana,
};

pub(in crate::compiler) enum FrameCost {
    Bestow(ManaCostExpr),
    Disturb(ManaCostExpr),
    Escape(EscapeSpec),
    Freerunning(ManaCostExpr),
    GraveyardDiscardPermission,
    Harmonize(ManaCostExpr),
    Mayhem(MayhemSpec),
    Miracle(ManaCostExpr),
    Mutate(MutateDeclaration),
    Prowl(ManaCostExpr),
    Sneak(ManaCostExpr),
    Splice(SpliceSpec),
}

pub(super) fn declaration(ability: &ir::Ability) -> Option<(FrameCost, Option<Lowered>)> {
    use ir::Mechanic;

    if let Some(cost) = graveyard_source_play_cost(ability) {
        let frame = match cost {
            ir::PlayCost::Using(ir::CostedKeyword::Mutate) => {
                FrameCost::Mutate(MutateDeclaration::GraveyardPermission)
            }
            ir::PlayCost::Additional(ir::Operand::Cost(cost))
                if matches!(
                    cost.parts.as_slice(),
                    [ir::CostPart::Discard {
                        count: ir::Expr::Constant(1),
                        filter: ir::ObjectFilter::Any,
                        random: false,
                    }]
                ) =>
            {
                FrameCost::GraveyardDiscardPermission
            }
            _ => return None,
        };
        return Some((frame, None));
    }
    let ir::Ability::Mechanic {
        mechanic,
        cost,
        amount: None,
        filter,
    } = ability
    else {
        return None;
    };
    let frame = match (mechanic, cost.as_ref(), filter.as_ref()) {
        (Mechanic::Bestow | Mechanic::BestowX, Some(cost), None) => {
            let (ast, _, mechanic) = super::super::aura::Host::Creature.attachment();
            let frame = FrameCost::Bestow(parsed_mana_cost(cost)?);
            return Some((frame, Some((ast, "keyword.bestow", mechanic))));
        }
        (Mechanic::Disturb, Some(cost), None) => FrameCost::Disturb(parsed_mana_cost(cost)?),
        (Mechanic::Escape, Some(cost), None) => FrameCost::Escape(escape(cost)?),
        (Mechanic::Freerunning | Mechanic::FreerunningX, Some(cost), None) => {
            FrameCost::Freerunning(parsed_mana_cost(cost)?)
        }
        (Mechanic::Harmonize, Some(cost), None) => FrameCost::Harmonize(parsed_mana_cost(cost)?),
        (Mechanic::BasicMayhem, None, None) => FrameCost::Mayhem(MayhemSpec { mana_cost: None }),
        (Mechanic::Mayhem, Some(cost), None) => FrameCost::Mayhem(MayhemSpec {
            mana_cost: Some(parsed_mana_cost(cost)?),
        }),
        (Mechanic::Miracle, Some(cost), None) => {
            let frame = FrameCost::Miracle(parsed_mana_cost(cost)?);
            return Some((
                frame,
                Some((
                    crate::compiler_miracle::trigger_ast(),
                    "keyword.miracle_mana",
                    "casting.miracle",
                )),
            ));
        }
        (Mechanic::Mutate, Some(cost), None) => {
            FrameCost::Mutate(MutateDeclaration::Cost(parsed_mana_cost(cost)?))
        }
        (Mechanic::Prowl, Some(cost), None) => FrameCost::Prowl(parsed_mana_cost(cost)?),
        (Mechanic::Sneak, Some(cost), None) => FrameCost::Sneak(parsed_mana_cost(cost)?),
        (Mechanic::SpliceOnto, Some(cost), Some(filter)) => {
            let (mana_cost, additional_costs) = if let Some(mana) = parsed_mana_cost(cost) {
                (mana, Vec::new())
            } else {
                (
                    ManaCostExpr {
                        symbols: Vec::new(),
                    },
                    vec![splice_cost::lower(cost)?],
                )
            };
            FrameCost::Splice(SpliceSpec {
                qualification: splice_qualification(filter)?,
                mana_cost,
                additional_costs,
            })
        }
        _ => return None,
    };
    Some((frame, None))
}

fn graveyard_source_play_cost(ability: &ir::Ability) -> Option<&ir::PlayCost> {
    use ir::{
        Ability, Change, EventZone, ObjectFilter, ObjectRef, ObjectSet, PlayerRef, PlayerRule,
        PlayerSet,
    };
    let Ability::Scoped {
        zones,
        condition: None,
        ability,
    } = ability
    else {
        return None;
    };
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(PlayerSet::One(PlayerRef::AbilityController)),
        changes,
    } = ability.as_ref()
    else {
        return None;
    };
    let [
        Change::PlayerRule(PlayerRule::PlayPermission {
            cards: ObjectSet::One(ObjectRef::Source),
            origins: ir::CardPlayOrigins(origins),
            action: ir::CardPlayAction::CastSpell,
            filter: ObjectFilter::Any,
            terms: Some(terms),
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    if origins.as_slice() != [EventZone::Graveyard] || zones.as_slice() != [EventZone::Graveyard] {
        return None;
    }
    super::super::lowering::player_access::plain_play_cost(terms)
}

fn escape(cost: &ir::Cost) -> Option<EscapeSpec> {
    use ir::{CostPart, ObjectFilter, ObjectRef};

    let [
        CostPart::Mana(symbols),
        CostPart::Move {
            selections,
            destination,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    if symbols.is_empty() {
        return None;
    }
    let (ObjectFilter::Not(excluded), exile_count) =
        splice_cost::graveyard_exile(selections, destination)?
    else {
        return None;
    };
    if !matches!(
        excluded.as_ref(),
        ObjectFilter::SameObject(ObjectRef::Source)
    ) {
        return None;
    }
    Some(EscapeSpec {
        mana_cost: parsed_mana_symbols(symbols)?,
        exile_count,
    })
}

fn splice_qualification(filter: &ir::ObjectFilter) -> Option<SpliceQualificationSpec> {
    use ir::ObjectFilter;
    if matches!(filter, ObjectFilter::Subtype(SubType::Arcane)) {
        return Some(SpliceQualificationSpec::Subtype("Arcane".to_owned()));
    }
    let alternatives = match filter {
        ObjectFilter::AnyOf(filters) => filters.as_slice(),
        filter => std::slice::from_ref(filter),
    };
    let mut types = Vec::new();
    for filter in alternatives {
        let ObjectFilter::CardType(kind) = filter else {
            return None;
        };
        let text = match kind {
            CardType::Artifact => "Artifact",
            CardType::Creature => "Creature",
            CardType::Enchantment => "Enchantment",
            CardType::Instant => "Instant",
            CardType::Kindred => "Kindred",
            CardType::Planeswalker => "Planeswalker",
            CardType::Sorcery => "Sorcery",
            _ => return None,
        }
        .to_owned();
        if types.contains(&text) {
            return None;
        }
        types.push(text);
    }
    (!types.is_empty()).then_some(SpliceQualificationSpec::CardTypes(types))
}

impl FrameCost {
    pub(super) fn bind(
        self,
        face: &mut NormalizedFace,
        index: usize,
        clauses: &[(usize, &str)],
        printed_clause: Option<&str>,
        coverage: &mut CardCoverage,
    ) -> Option<FrameSyntax> {
        use FrameSyntaxSubject as Subject;
        match self {
            Self::Bestow(cost) => bind_mana_cost(
                &mut face.bestow_cost,
                cost,
                clauses,
                index,
                Subject::BestowCost,
                "Bestow",
                crate::compiler_bestow::registered_cost_registry(),
            ),
            Self::Disturb(cost) => {
                if index != 0 {
                    return None;
                }
                bind_mana_cost(
                    &mut face.disturb_cost,
                    cost,
                    clauses,
                    index,
                    Subject::DisturbCost,
                    "Disturb",
                    crate::compiler_disturb::registered_cost_registry(),
                )
                .inspect(|_| crate::compiler_disturb::record(coverage))
            }
            Self::Escape(cost) if face.escape.is_none() => {
                let frame = bind_printed_declaration(
                    clauses,
                    index,
                    Subject::EscapeCost,
                    crate::compiler_escape::registered_cost_registry(),
                    |text| escape_declaration_matches(text, &cost),
                )?;
                face.escape = Some(cost);
                crate::compiler_escape::record(coverage);
                Some(frame)
            }
            Self::Freerunning(cost) => bind_mana_cost(
                &mut face.freerunning_cost,
                cost,
                clauses,
                index,
                Subject::FreerunningCost,
                "Freerunning",
                crate::compiler_freerunning::registry(),
            )
            .inspect(|_| crate::compiler_freerunning::record(coverage)),
            Self::GraveyardDiscardPermission if !face.graveyard_discard_permission => {
                let frame = bind_printed_declaration(
                    clauses,
                    index,
                    Subject::GraveyardDiscardPermission,
                    crate::compiler_graveyard_discard::registry(),
                    crate::compiler_graveyard_discard::matches_source_clause,
                )?;
                face.graveyard_discard_permission = true;
                crate::compiler_graveyard_discard::record(coverage);
                Some(frame)
            }
            Self::Harmonize(cost) => bind_mana_cost(
                &mut face.harmonize_cost,
                cost,
                clauses,
                index,
                Subject::HarmonizeCost,
                "Harmonize",
                crate::compiler_harmonize::registered_cost_registry(),
            )
            .inspect(|_| crate::compiler_harmonize::record(coverage)),
            Self::Mayhem(cost) if face.mayhem.is_none() => {
                let printed = cost
                    .mana_cost
                    .as_ref()
                    .map(|mana| format!("Mayhem {}", printed_mana(mana)));
                let frame = bind_printed_declaration(
                    clauses,
                    index,
                    Subject::Mayhem,
                    crate::compiler_mayhem::registry(),
                    |text| match printed.as_deref() {
                        Some(printed) => text == printed || text.strip_suffix('.') == Some(printed),
                        None => text.eq_ignore_ascii_case("Mayhem"),
                    },
                )?;
                face.mayhem = Some(cost);
                crate::compiler_mayhem::record(coverage);
                Some(frame)
            }
            Self::Escape(_) | Self::Mayhem(_) | Self::GraveyardDiscardPermission => None,
            Self::Miracle(cost) => bind_mana_cost(
                &mut face.miracle_cost,
                cost,
                clauses,
                index,
                Subject::MiracleCost,
                "Miracle",
                crate::compiler_miracle::registered_cost_registry(),
            )
            .inspect(|_| crate::compiler_miracle::record(coverage)),
            Self::Mutate(declaration) => {
                let [mana, graveyard] = compiler_mutate::registered_clause_registry().forms()
                else {
                    return None;
                };
                let (form, printed, allow_period) = match &declaration {
                    MutateDeclaration::Cost(cost) => (
                        mana,
                        std::borrow::Cow::Owned(format!("Mutate {}", printed_mana(cost))),
                        true,
                    ),
                    MutateDeclaration::GraveyardPermission => (
                        graveyard,
                        std::borrow::Cow::Borrowed(
                            "You may cast this card from your graveyard using its mutate ability.",
                        ),
                        false,
                    ),
                };
                let frame =
                    bind_printed_form(clauses, index, declaration.subject(), form, |text| {
                        text == printed
                            || (allow_period && text.strip_suffix('.') == Some(printed.as_ref()))
                    })?;
                (!declaration.insert(&mut face.mutate, coverage)).then_some(frame)
            }
            Self::Prowl(cost) => bind_mana_cost(
                &mut face.prowl_cost,
                cost,
                clauses,
                index,
                Subject::ProwlCost,
                "Prowl",
                crate::compiler_prowl::registry(),
            )
            .inspect(|_| crate::compiler_prowl::record(coverage)),
            Self::Sneak(cost) => bind_mana_cost(
                &mut face.sneak_cost,
                cost,
                clauses,
                index,
                Subject::SneakCost,
                "Sneak",
                crate::compiler_sneak::registered_cost_registry(),
            )
            .inspect(|_| crate::compiler_sneak::record(coverage)),
            Self::Splice(cost) => {
                // The parsed splice node owns this clause. Bind its typed cost
                // to that position, including when another splice is printed.
                let printed = printed_clause?.trim();
                if face.splice.contains(&cost) || !splice_declaration_matches(printed, &cost) {
                    return None;
                }
                let frame = bind_printed_declaration(
                    clauses,
                    index,
                    Subject::SpliceCost(face.splice.len()),
                    crate::compiler_splice::registered_cost_registry(),
                    |text| text == printed,
                )?;
                face.splice.push(cost);
                crate::compiler_splice::record(coverage);
                Some(frame)
            }
        }
    }
}

fn splice_declaration_matches(text: &str, spec: &SpliceSpec) -> bool {
    let quality = match &spec.qualification {
        SpliceQualificationSpec::Subtype(subtype) => std::borrow::Cow::Borrowed(subtype.as_str()),
        SpliceQualificationSpec::CardTypes(types) => std::borrow::Cow::Owned(
            types
                .iter()
                .map(|kind| kind.to_ascii_lowercase())
                .collect::<Vec<_>>()
                .join(" or "),
        ),
    };
    let heading = format!("Splice onto {quality}");
    let text = text.strip_suffix('.').unwrap_or(text);
    if spec.additional_costs.is_empty() {
        return text == format!("{heading} {}", printed_mana(&spec.mana_cost));
    }
    text.split_once('—')
        .or_else(|| text.split_once(" -"))
        .is_some_and(|(printed, cost)| printed.trim_end() == heading && !cost.trim().is_empty())
}

fn escape_declaration_matches(text: &str, spec: &EscapeSpec) -> bool {
    let text = text.strip_suffix('.').unwrap_or(text);
    let suffix = if spec.exile_count == 1 {
        " other card from your graveyard"
    } else {
        " other cards from your graveyard"
    };
    let Some((heading, rest)) = text
        .strip_suffix(suffix)
        .and_then(|text| text.split_once(", "))
    else {
        return false;
    };
    let Some((verb, count)) = rest.split_once(' ') else {
        return false;
    };
    heading == format!("Escape—{}", printed_mana(&spec.mana_cost))
        && matches!(verb, "Exile" | "exile")
        && crate::parse_cardinal(count) == Some(u32::from(spec.exile_count))
}

pub(super) fn retain_keywords(card: &mut NormalizedCard) {
    card.keywords.retain(|keyword| {
        !card.faces.iter().any(|face| match keyword.as_str() {
            "Bestow" => face.bestow_cost.is_some(),
            "Disturb" => face.disturb_cost.is_some(),
            "Escape" => face.escape.is_some(),
            "Freerunning" => face.freerunning_cost.is_some(),
            "Harmonize" => face.harmonize_cost.is_some(),
            "Mayhem" => face.mayhem.is_some(),
            "Miracle" => face.miracle_cost.is_some(),
            "Prowl" => face.prowl_cost.is_some(),
            "Sneak" => face.sneak_cost.is_some(),
            "Splice" => !face.splice.is_empty(),
            _ => false,
        })
    });
}
