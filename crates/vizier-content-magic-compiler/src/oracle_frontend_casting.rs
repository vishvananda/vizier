//! Casting permissions and costs that belong to the compiled face.

use oracle_ir_grammar::model::ir;
use vizier_content_text::syntax::{Recognized, SyntaxForm, SyntaxFormRegistry};

use crate::compiler_buyback::BuybackSpec;
use crate::compiler_evoke::{self, EvokeSpec};
use crate::source::{NormalizedFace, SuspendSpec};
use crate::{
    AdditionalCostSpec, CardCastingRestriction, CardCoverage, FrameSyntax, FrameSyntaxSubject,
    KickerCost, ManaCostExpr, ManaKind, ManaSymbol, NormalizedCard, NumberExpr,
};

use super::super::frame_syntax;
#[path = "oracle_frontend_casting_frames.rs"]
pub(super) mod alternative_frames;

pub(super) enum Declaration {
    /// The mana of a flashback cost and its other parts.
    Flashback(ManaCostExpr, Vec<crate::AdditionalCostSpec>),
    /// The mana of a beam me up cost.
    BeamMeUp(ManaCostExpr),
    Buyback(BuybackSpec),
    Evoke(EvokeSpec),
    Kicker(KickerCost<ManaCostExpr>),
    Suspend(SuspendSpec),
    Madness(ManaCostExpr),
    Spectacle(ManaCostExpr),
    ConvertedCast(ManaCostExpr),
    Alternative(alternative_frames::FrameCost),
    Restriction(CardCastingRestriction),
}

pub(super) fn parsed_mana_cost(cost: &ir::Cost) -> Option<ManaCostExpr> {
    parsed_mana_symbols(cost_symbols(cost)?)
}

pub(super) fn parsed_mana_symbols(symbols: &[ir::ManaSymbol]) -> Option<ManaCostExpr> {
    Some(ManaCostExpr {
        symbols: symbols
            .iter()
            .map(lower_mana_symbol)
            .collect::<Option<_>>()?,
    })
}

fn cost_symbols(cost: &ir::Cost) -> Option<&[ir::ManaSymbol]> {
    let [ir::CostPart::Mana(symbols)] = cost.parts.as_slice() else {
        return None;
    };
    (!symbols.is_empty()).then_some(symbols)
}

pub(super) fn source_mana_symbols(cost: &ManaCostExpr) -> Vec<String> {
    cost.symbols
        .iter()
        .map(|symbol| {
            let printed = crate::mana_symbol_text(symbol);
            printed[1..printed.len() - 1].to_owned()
        })
        .collect()
}

pub(super) fn printed_mana(cost: &ManaCostExpr) -> String {
    cost.symbols.iter().map(crate::mana_symbol_text).collect()
}

pub(super) fn cost_declaration_matches(clause: &str, heading: &str, cost: &ManaCostExpr) -> bool {
    let clause = clause.trim();
    clause.strip_suffix('.').unwrap_or(clause) == format!("{heading}{}", printed_mana(cost))
}

fn lower_mana_symbol(symbol: &ir::ManaSymbol) -> Option<ManaSymbol> {
    use crate::oracle_node::vocabulary::fixed_mana_kind as mana_kind;
    Some(match symbol {
        ir::ManaSymbol::Generic(amount) => ManaSymbol::Generic(*amount),
        ir::ManaSymbol::Color(color) => ManaSymbol::Kind(mana_kind(color)?),
        ir::ManaSymbol::Snow => ManaSymbol::Snow,
        ir::ManaSymbol::X => ManaSymbol::Variable,
        ir::ManaSymbol::Hybrid(left, right) => {
            let (left, right) = (mana_kind(left)?, mana_kind(right)?);
            if left == right || left == ManaKind::Colorless || right == ManaKind::Colorless {
                return None;
            }
            ManaSymbol::Hybrid(left, right)
        }
        ir::ManaSymbol::Phyrexian(colors) => match colors.as_slice() {
            [color] => ManaSymbol::Phyrexian(mana_kind(color)?),
            [left, right] => {
                let (left, right) = (mana_kind(left)?, mana_kind(right)?);
                if left == right || left == ManaKind::Colorless || right == ManaKind::Colorless {
                    return None;
                }
                ManaSymbol::PhyrexianHybrid(left, right)
            }
            [] | [_, _, _, ..] => return None,
        },
        ir::ManaSymbol::MonocoloredHybrid(color) => {
            let kind = mana_kind(color)?;
            if kind == ManaKind::Colorless {
                return None;
            }
            ManaSymbol::GenericHybrid(2, kind)
        }
        ir::ManaSymbol::Rainbow => return None,
    })
}

impl Declaration {
    pub(super) fn bind(
        self,
        face: &mut NormalizedFace,
        face_index: usize,
        clauses: &[(usize, &str)],
        printed_clause: Option<&str>,
        kicker: &mut Option<KickerCost<ManaCostExpr>>,
        coverage: &mut CardCoverage,
    ) -> Option<FrameSyntax> {
        let spell = face
            .type_line
            .card_types
            .iter()
            .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery"));
        match self {
            Self::Flashback(cost, additional)
                if spell && additional.is_empty() && face.flashback_cost.is_none() =>
            {
                if cost.symbols.is_empty() {
                    return None;
                }
                let printed = format!("Flashback {}", printed_mana(&cost));
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::FlashbackCost,
                    crate::compiler_flashback::registered_cost_registry(),
                    |text| {
                        // A reduction of this cost can follow on the line.
                        text.strip_prefix(printed.as_str()).is_some_and(|rest| {
                            matches!(rest, "" | ".")
                                || rest
                                    .starts_with(". This spell costs {X} less to cast this way, ")
                        })
                    },
                )?;
                face.flashback_cost = Some(cost);
                crate::compiler_flashback::record(coverage);
                Some(origin)
            }
            // The grammar read the words after "Flashback—" into the cost.
            Self::Flashback(cost, additional) if spell && face.flashback_cost.is_none() => {
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::FlashbackCost,
                    crate::compiler_flashback::registered_cost_registry(),
                    |text| text.starts_with("Flashback\u{2014}"),
                )?;
                face.flashback_cost = Some(cost);
                face.flashback_additional_costs = additional;
                crate::compiler_flashback::record(coverage);
                Some(origin)
            }
            // Beam me up is the graveyard cast of flashback with one more
            // part. The keyword on the face keeps the two apart.
            Self::BeamMeUp(cost) if spell => bind_mana_cost(
                &mut face.flashback_cost,
                cost,
                clauses,
                face_index,
                FrameSyntaxSubject::FlashbackCost,
                "Beam me up",
                crate::compiler_flashback::registered_cost_registry(),
            )
            .inspect(|_| {
                face.flashback_additional_costs = vec![returned_creature()];
                crate::compiler_flashback::record(coverage);
            }),
            Self::Buyback(cost) if spell && face.buyback.is_none() => {
                // The grammar read the words after "Buyback\u{2014}" into
                // the cost, as it does for flashback.
                let printed = cost
                    .additional_costs
                    .is_empty()
                    .then(|| printed_buyback_mana(&cost.mana_cost));
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::BuybackCost,
                    crate::compiler_buyback::registered_cost_registry(),
                    |text| {
                        let text = text.strip_suffix('.').unwrap_or(text);
                        printed.as_ref().map_or_else(
                            || text.starts_with("Buyback\u{2014}"),
                            |mana| {
                                text == format!("Buyback {mana}")
                                    || text == format!("Buyback\u{2014}{mana}")
                            },
                        )
                    },
                )?;
                face.buyback = Some(cost);
                crate::compiler_buyback::record(coverage);
                Some(origin)
            }
            Self::Evoke(cost) if face.evoke_cost.is_none() => {
                let [exile, mana] = compiler_evoke::registry().forms() else {
                    return None;
                };
                let (form, printed) = if let Some(color) = cost.exile_color {
                    (
                        exile,
                        format!(
                            "Evoke—Exile a {} card from your hand",
                            vizier_content_magic::color_name(color)
                        ),
                    )
                } else {
                    (mana, format!("Evoke {}", printed_mana(&cost.mana_cost)))
                };
                let origin = bind_printed_form(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::EvokeCost,
                    form,
                    |text| text == printed || text.strip_suffix('.') == Some(printed.as_str()),
                )?;
                face.evoke_cost = Some(cost.mana_cost);
                face.evoke_exile_color = cost.exile_color;
                compiler_evoke::record(coverage);
                Some(origin)
            }
            Self::Kicker(cost) if kicker.is_none() => {
                let repeats = cost.repeatable;
                let keyword = if repeats { "Multikicker" } else { "Kicker" };
                let mut printed = format!("{keyword} {}", printed_mana(&cost.mana_cost));
                if let Some(second) = &cost.second {
                    printed.push_str(" and/or ");
                    printed.push_str(&printed_mana(second));
                }
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::KickerCost,
                    crate::compiler_kicker::registered_cost_registry(),
                    // A cost with more than mana prints as "Kicker—", its
                    // mana if it has any, and the other words. The grammar
                    // read those words into the cost.
                    |text| {
                        if cost.mana_cost.symbols.is_empty() {
                            !repeats && text.starts_with("Kicker\u{2014}")
                        } else {
                            let mana = printed_mana(&cost.mana_cost);
                            text == printed
                                || !repeats && text.starts_with(&format!("Kicker\u{2014}{mana}, "))
                        }
                    },
                )?;
                *kicker = Some(cost);
                Some(origin)
            }
            Self::Suspend(spec) if face.suspend.is_none() => {
                // No time counters stand for an announced X (rule 702.62a).
                let printed = if spec.time_counters == 0 {
                    format!("Suspend X—{}. X can't be 0", printed_mana(&spec.mana_cost))
                } else {
                    format!(
                        "Suspend {}—{}",
                        spec.time_counters,
                        printed_mana(&spec.mana_cost),
                    )
                };
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::SuspendCost,
                    crate::compiler_suspend::parse_registered_registry(),
                    |text| text.trim_end_matches('.') == printed,
                )?;
                face.suspend = Some(spec);
                crate::compiler_suspend::record(coverage);
                Some(origin)
            }
            Self::Madness(cost) => bind_mana_cost(
                &mut face.madness_cost,
                cost,
                clauses,
                face_index,
                FrameSyntaxSubject::MadnessCost,
                "Madness",
                crate::compiler_madness::parse_registered_registry(),
            ),
            Self::Spectacle(cost) => bind_mana_cost(
                &mut face.spectacle_cost,
                cost,
                clauses,
                face_index,
                FrameSyntaxSubject::SpectacleCost,
                "Spectacle",
                crate::compiler_spectacle::registry(),
            ),
            Self::ConvertedCast(cost) if face_index == 0 => bind_mana_cost(
                &mut face.converted_cast_cost,
                cost,
                clauses,
                face_index,
                FrameSyntaxSubject::ConvertedCastCost,
                "More Than Meets the Eye",
                crate::compiler_converted_cast::registered_cost_registry(),
            )
            .inspect(|_| crate::compiler_converted_cast::record(coverage)),
            Self::Alternative(frame) => {
                frame.bind(face, face_index, clauses, printed_clause, coverage)
            }
            Self::Restriction(restriction) => {
                let [canonical, named] =
                    crate::compiler_casting_timing::registered_restriction_registry().forms()
                else {
                    return None;
                };
                let (form, printed) = if restriction
                    == CardCastingRestriction::NoPermanentNamedOnBattlefield
                {
                    (
                        named,
                        std::borrow::Cow::Owned(format!(
                            "Cast this spell only if no permanents named {} are on the battlefield.",
                            face.name,
                        )),
                    )
                } else {
                    (
                        canonical,
                        std::borrow::Cow::Borrowed(vizier_content_magic::casting_restriction_text(
                            restriction,
                        )),
                    )
                };
                bind_printed_form(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::CastingRestriction(restriction),
                    form,
                    |text| text == printed,
                )
            }
            Self::Flashback(..)
            | Self::BeamMeUp(_)
            | Self::Buyback(_)
            | Self::Evoke(_)
            | Self::Kicker(_)
            | Self::Suspend(_)
            | Self::ConvertedCast(_) => None,
        }
    }
}

/// "Return a creature you control to its owner's hand."
fn returned_creature() -> AdditionalCostSpec {
    AdditionalCostSpec::Extension(crate::AdditionalCostExtension::ReturnPermanentsToHand {
        predicate: crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]),
        count: NumberExpr::Constant(1),
    })
}

fn printed_buyback_mana(mana: &ManaCostExpr) -> String {
    if mana.symbols.is_empty() {
        "{0}".to_owned()
    } else {
        printed_mana(mana)
    }
}

fn bind_mana_cost<R>(
    slot: &mut Option<ManaCostExpr>,
    cost: ManaCostExpr,
    clauses: &[(usize, &str)],
    face: usize,
    subject: FrameSyntaxSubject,
    keyword: &str,
    registry: &SyntaxFormRegistry<R>,
) -> Option<FrameSyntax> {
    if slot.is_some() || cost.symbols.is_empty() {
        return None;
    }
    let printed = format!("{keyword} {}", printed_mana(&cost));
    let allow_period = subject != FrameSyntaxSubject::SneakCost;
    let frame = bind_printed_declaration(clauses, face, subject, registry, |text| {
        text == printed || (allow_period && text.strip_suffix('.') == Some(printed.as_str()))
    })?;
    *slot = Some(cost);
    Some(frame)
}

fn bind_printed_declaration<R>(
    clauses: &[(usize, &str)],
    face: usize,
    subject: FrameSyntaxSubject,
    registry: &SyntaxFormRegistry<R>,
    matches: impl Fn(&str) -> bool,
) -> Option<FrameSyntax> {
    let [form] = registry.forms() else {
        return None;
    };
    bind_printed_form(clauses, face, subject, form, matches)
}

fn bind_printed_form<R>(
    clauses: &[(usize, &str)],
    face: usize,
    subject: FrameSyntaxSubject,
    form: &SyntaxForm<R>,
    matches: impl Fn(&str) -> bool,
) -> Option<FrameSyntax> {
    let mut matches = clauses
        .iter()
        .enumerate()
        .filter(|(_, (_, text))| matches(text.trim()));
    let (index, (start, text)) = matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    Some(frame_syntax::locate(
        Recognized {
            form,
            value: subject,
        }
        .into_registered(),
        text,
        (face, index, *start),
    ))
}

pub(super) fn retain_keywords(card: &mut NormalizedCard) {
    alternative_frames::retain_keywords(card);
    let has_flashback = card.faces.iter().any(|face| face.flashback_cost.is_some());
    let has_buyback = card.faces.iter().any(|face| face.buyback.is_some());
    let has_evoke = card.faces.iter().any(|face| face.evoke_cost.is_some());
    let has_suspend = card.faces.iter().any(|face| face.suspend.is_some());
    let has_madness = card.faces.iter().any(|face| face.madness_cost.is_some());
    let has_converted_cast = card
        .faces
        .iter()
        .any(|face| face.converted_cast_cost.is_some());
    let has_spectacle = card.faces.iter().any(|face| face.spectacle_cost.is_some());
    card.keywords.retain(|keyword| match keyword.as_str() {
        "Flashback" => !has_flashback,
        "Buyback" => !has_buyback,
        "Evoke" => !has_evoke,
        "Suspend" => !has_suspend,
        "Madness" => !has_madness,
        "Spectacle" => !has_spectacle,
        "More Than Meets the Eye" => !has_converted_cast,
        _ => true,
    });
}

#[cfg(test)]
mod mana_tests {
    use super::*;
    use ir::ManaColor::{Blue, Chosen, Colorless, Red};
    use ir::ManaSymbol as SourceSymbol;

    #[test]
    fn mana_frame_requires_a_unique_matching_source_clause() {
        let bind = |slot: &mut Option<_>, clauses: &[(usize, &str)]| {
            bind_mana_cost(
                slot,
                ManaCostExpr {
                    symbols: vec![ManaSymbol::Kind(ManaKind::Blue)],
                },
                clauses,
                1,
                FrameSyntaxSubject::FlashbackCost,
                "Flashback",
                crate::compiler_flashback::registered_cost_registry(),
            )
        };
        let mut cost = None;
        assert!(bind(&mut cost, &[(0, "Flashback {R}")]).is_none());
        assert!(bind(&mut cost, &[(0, "Flashback {U}"), (16, "Flashback {U}.")]).is_none());
        assert!(cost.is_none());

        let origin = bind(&mut cost, &[(0, "Draw a card."), (13, "Flashback {U}.")]).unwrap();
        assert_eq!(origin.identity().id, "mtg.frame.flashback.mana");
        assert_eq!(origin.value().subject, FrameSyntaxSubject::FlashbackCost);
        assert_eq!(origin.value().face_index, 1);
        assert_eq!(origin.value().clause_index, 1);
        assert_eq!(origin.value().source_start, 13);
        assert_eq!(cost.unwrap().symbols, [ManaSymbol::Kind(ManaKind::Blue)]);
    }

    #[test]
    fn typed_mana_preserves_symbol_order_and_rejects_unsupported_operands() {
        let cost = parsed_mana_symbols(&[
            SourceSymbol::X,
            SourceSymbol::Generic(2),
            SourceSymbol::Color(Colorless),
            SourceSymbol::Snow,
            SourceSymbol::Hybrid(Blue, Red),
            SourceSymbol::MonocoloredHybrid(Red),
            SourceSymbol::Phyrexian(vec![Blue]),
        ])
        .unwrap();
        assert_eq!(
            cost.symbols,
            [
                ManaSymbol::Variable,
                ManaSymbol::Generic(2),
                ManaSymbol::Kind(ManaKind::Colorless),
                ManaSymbol::Snow,
                ManaSymbol::Hybrid(ManaKind::Blue, ManaKind::Red),
                ManaSymbol::GenericHybrid(2, ManaKind::Red),
                ManaSymbol::Phyrexian(ManaKind::Blue),
            ]
        );
        assert!(cost_declaration_matches(
            "Awaken 3—{X}{2}{C}{S}{U/R}{2/R}{U/P}.",
            "Awaken 3—",
            &cost
        ));
        assert!(!cost_declaration_matches(
            "Awaken 4—{X}{2}{C}{S}{U/R}{2/R}{U/P}.",
            "Awaken 3—",
            &cost
        ));
        assert_eq!(
            parsed_mana_symbols(&[SourceSymbol::Phyrexian(vec![Blue, Red])])
                .unwrap()
                .symbols,
            [ManaSymbol::PhyrexianHybrid(ManaKind::Blue, ManaKind::Red)]
        );
        for symbol in [
            SourceSymbol::Color(Chosen),
            SourceSymbol::Hybrid(Blue, Blue),
            SourceSymbol::Hybrid(Colorless, Blue),
            SourceSymbol::MonocoloredHybrid(Colorless),
            SourceSymbol::Phyrexian(vec![Blue, Blue]),
            SourceSymbol::Phyrexian(vec![Colorless, Red]),
            SourceSymbol::Rainbow,
        ] {
            assert!(parsed_mana_symbols(&[symbol]).is_none());
        }
    }
}
