//! Casting permissions and costs that belong to the compiled face.

use crate::compiler::oracle_grammar::lowering::conditions::control_count;

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_content_text::syntax::{Recognized, SyntaxForm, SyntaxFormRegistry};

use crate::compiler_buyback::BuybackSpec;
use crate::compiler_evoke::{self, EvokeSpec};
use crate::source::{NormalizedFace, SuspendSpec};
use crate::{
    AdditionalCostSpec, CardCastingRestriction, CardCoverage, FrameSyntax, FrameSyntaxSubject,
    KickerCost, Layout, ManaCostExpr, ManaKind, ManaSymbol, NormalizedCard, NumberExpr,
};

use super::super::frame_syntax;
use super::lowering::{self, Lowered, counter, single_operation, unannounced};

#[path = "compiler_oracle_grammar_casting_frames.rs"]
mod alternative_frames;

pub(super) enum Declaration {
    Flashback(ManaCostExpr),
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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum StructuredOrder {
    Miracle,
    Evoke,
    Madness,
    FrameOnly,
}

pub(super) fn declaration(
    ability: &ir::Ability,
    name: &str,
) -> Option<(Declaration, Option<Lowered>)> {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => return declaration(ability, name),
        ir::Ability::CostBranch {
            keyword,
            cost,
            paid,
            unpaid,
        } if keyword == "Kicker" => {
            let frame = Declaration::Kicker(KickerCost::once(parsed_mana_cost(cost)?));
            let spell =
                crate::compiler_kicker::draw_instead(spell_draw(unpaid)?, spell_draw(paid)?);
            return Some((frame, Some(spell)));
        }
        ir::Ability::Casting(rule) => match rule {
            ir::CastingRule::Require(condition) => {
                Some(Declaration::Restriction(restriction(condition, name)?))
            }
            ir::CastingRule::ProhibitTargets {
                domain:
                    ir::ObjectDomain {
                        kind: ir::ObjectKind::Permanent,
                        zones,
                    },
                filter: ir::ObjectFilter::Not(excluded),
            } if zones.as_slice() == [ir::EventZone::Battlefield]
                && matches!(excluded.as_ref(), ir::ObjectFilter::Tapped) =>
            {
                Some(Declaration::Restriction(
                    CardCastingRestriction::NoUntappedPermanentTargets,
                ))
            }
            _ => flashback(rule),
        },
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Suspend,
            cost: Some(cost),
            amount: Some(ir::Expr::Constant(count)),
            filter: None,
        } => {
            let spec = SuspendSpec {
                time_counters: u32::try_from(*count).ok()?,
                mana_cost: parsed_mana_cost(cost)?,
            };
            let ability = crate::compiler_suspend::ability(&spec);
            return Some((
                Declaration::Suspend(spec),
                Some((ability, "keyword.suspend_mana", "casting.suspend")),
            ));
        }
        ir::Ability::Mechanic {
            mechanic,
            cost: Some(cost),
            amount: None,
            filter: None,
        } => match mechanic {
            ir::Mechanic::Buyback => Some(Declaration::Buyback(buyback_cost(cost)?)),
            ir::Mechanic::Evoke => {
                return Some((
                    Declaration::Evoke(evoke_cost(cost)?),
                    Some((
                        compiler_evoke::trigger_ast(),
                        "keyword.evoke_mana",
                        "casting.evoke",
                    )),
                ));
            }
            ir::Mechanic::Madness => {
                return Some((
                    Declaration::Madness(parsed_mana_cost(cost)?),
                    Some((
                        crate::compiler_madness::trigger_ast(),
                        "keyword.madness_mana",
                        "casting.madness",
                    )),
                ));
            }
            ir::Mechanic::Spectacle => Some(Declaration::Spectacle(parsed_mana_cost(cost)?)),
            ir::Mechanic::MoreThanMeetsTheEye => {
                Some(Declaration::ConvertedCast(parsed_mana_cost(cost)?))
            }
            ir::Mechanic::Kicker | ir::Mechanic::Multikicker => {
                Some(Declaration::Kicker(KickerCost {
                    mana_cost: parsed_mana_cost(cost)?,
                    repeatable: matches!(mechanic, ir::Mechanic::Multikicker),
                }))
            }
            _ => None,
        },
        _ => None,
    }
    .map(|declaration| (declaration, None))
    .or_else(|| {
        alternative_frames::declaration(ability)
            .map(|(frame, program)| (Declaration::Alternative(frame), program))
    })
}

pub(super) fn variable_maximum(ability: &ir::Ability) -> Option<crate::VariableMaximum> {
    use ir::{Condition, Expr, NumberTest, ObjectFilter, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SuperType;

    let ir::Ability::Casting(ir::CastingRule::Require(Condition::Compare {
        left: Expr::AnnouncedX,
        test:
            NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: Expr::CountObjects(objects),
            },
    })) = lowering::without_presentation(ability)
    else {
        return None;
    };
    let ObjectFilter::AllOf(filters) = objects.battlefield_filter()? else {
        return None;
    };
    (filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::CardType(CardType::Land)))
        && filters
            .iter()
            .any(|filter| matches!(filter, ObjectFilter::Supertype(SuperType::Snow)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                ObjectFilter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
            )
        }))
    .then_some(crate::VariableMaximum::ControlledSnowLands)
}

pub(super) fn is_bestow(ability: &ir::Ability) -> bool {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => is_bestow(ability),
        ir::Ability::Mechanic {
            mechanic: ir::Mechanic::Bestow | ir::Mechanic::BestowX,
            cost: Some(cost),
            amount: None,
            filter: None,
        } => parsed_mana_cost(cost).is_some(),
        _ => false,
    }
}

fn spell_draw(ability: &ir::Ability) -> Option<u32> {
    let ir::Ability::Spell { announcement, body } = ability else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    let ir::Operation::Draw {
        players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        amount: ir::Expr::Constant(count),
    } = single_operation(body)?
    else {
        return None;
    };
    u32::try_from(*count).ok().filter(|count| *count > 1)
}

fn flashback(rule: &ir::CastingRule) -> Option<Declaration> {
    use ir::ObjectFilter::CardType as Type;

    let ir::CastingRule::Permission {
        origin: ir::CastingOrigin::Flashback,
        player: ir::PlayerRef::OwnerOf(source),
        from:
            ir::ZoneScope::Players {
                players: ir::PlayerSet::One(ir::PlayerRef::OwnerOf(owned)),
                zone: ir::EventZone::Graveyard,
            },
        require: ir::ObjectFilter::AnyOf(spell_types),
        cost,
        leave_stack: Some(ir::Destination::Exile),
    } = rule
    else {
        return None;
    };
    if !matches!(**source, ir::ObjectRef::Source)
        || !matches!(**owned, ir::ObjectRef::Source)
        || !matches!(
            spell_types.as_slice(),
            [Type(CardType::Instant), Type(CardType::Sorcery)]
                | [Type(CardType::Sorcery), Type(CardType::Instant)]
        )
    {
        return None;
    }
    Some(Declaration::Flashback(parsed_mana_cost(cost)?))
}

fn buyback_cost(cost: &ir::Cost) -> Option<BuybackSpec> {
    let (symbols, additional_costs) = match cost.parts.as_slice() {
        [ir::CostPart::Life(ir::Expr::Constant(amount))] if u32::try_from(*amount).ok()? > 0 => (
            Vec::new(),
            vec![AdditionalCostSpec::PayLife(NumberExpr::Constant(*amount))],
        ),
        [
            ir::CostPart::Sacrifice {
                choose: Some(ir::Count::Exactly(ir::Expr::Constant(1))),
                objects:
                    ir::ObjectSet::Zone {
                        kind: ir::ObjectKind::Permanent,
                        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                        filter: ir::ObjectFilter::CardType(CardType::Land),
                    },
            },
        ] => (
            Vec::new(),
            vec![AdditionalCostSpec::Sacrifice(
                crate::TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Land]),
            )],
        ),
        _ => (parsed_mana_cost(cost)?.symbols, Vec::new()),
    };
    let symbols = if symbols.as_slice() == [crate::ManaSymbol::Generic(0)] {
        Vec::new()
    } else {
        symbols
    };
    Some(BuybackSpec {
        mana_cost: ManaCostExpr { symbols },
        additional_costs,
    })
}

fn evoke_cost(cost: &ir::Cost) -> Option<EvokeSpec> {
    use ir::{CostPart, Expr::Constant};
    let [
        CostPart::Move {
            destination:
                ir::MovementDestination::Exile {
                    visibility: ir::ExileVisibility::FaceUp,
                    arrival,
                },
            selections,
        },
    ] = cost.parts.as_slice()
    else {
        return Some(EvokeSpec {
            mana_cost: parsed_mana_cost(cost)?,
            exile_color: None,
        });
    };
    let [
        ir::CostObjectSelection {
            choose: Some(ir::Count::Exactly(Constant(1))),
            objects:
                ir::ObjectSet::Zone {
                    kind: ir::ObjectKind::Card,
                    scope:
                        ir::ZoneScope::Players {
                            zone: ir::EventZone::Hand,
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        },
                    filter: ir::ObjectFilter::Color(color),
                },
        },
    ] = selections.as_slice()
    else {
        return None;
    };
    if !arrival.counters.is_empty() || !arrival.states.is_empty() {
        return None;
    }
    let color = super::lowering::color(color)?;
    (color != crate::ManaColor::Colorless).then(|| EvokeSpec {
        mana_cost: ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(0)],
        },
        exile_color: Some(color),
    })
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
    use super::lowering::player_rules::mana_kind;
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
        ir::ManaSymbol::Phyrexian(colors) => {
            let [color] = colors.as_slice() else {
                return None;
            };
            ManaSymbol::Phyrexian(mana_kind(color)?)
        }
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
    pub(super) fn structured_order(
        &self,
        layout: Layout,
        face_count: usize,
    ) -> Option<StructuredOrder> {
        use alternative_frames::FrameCost;
        match self {
            Self::Alternative(FrameCost::Miracle(_)) => Some(StructuredOrder::Miracle),
            Self::Evoke(_) => Some(StructuredOrder::Evoke),
            Self::Madness(_) => Some(StructuredOrder::Madness),
            Self::ConvertedCast(_) | Self::Alternative(FrameCost::Disturb(_))
                if layout == Layout::Transform && face_count == 2 =>
            {
                Some(StructuredOrder::FrameOnly)
            }
            Self::Flashback(_)
            | Self::Suspend(_)
            | Self::Alternative(FrameCost::Escape(_) | FrameCost::Harmonize(_)) => {
                Some(StructuredOrder::FrameOnly)
            }
            _ => None,
        }
    }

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
            Self::Flashback(cost) if spell => bind_mana_cost(
                &mut face.flashback_cost,
                cost,
                clauses,
                face_index,
                FrameSyntaxSubject::FlashbackCost,
                "Flashback",
                crate::compiler_flashback::registered_cost_registry(),
            )
            .inspect(|_| crate::compiler_flashback::record(coverage)),
            Self::Buyback(cost) if spell && face.buyback.is_none() => {
                let printed = printed_buyback_payload(&cost)?;
                let spaced = format!("Buyback {printed}");
                let dashed = format!("Buyback—{printed}");
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::BuybackCost,
                    crate::compiler_buyback::registered_cost_registry(),
                    |text| {
                        let text = text.strip_suffix('.').unwrap_or(text);
                        text == spaced || text == dashed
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
                let keyword = if cost.repeatable {
                    "Multikicker"
                } else {
                    "Kicker"
                };
                let printed = format!("{keyword} {}", printed_mana(&cost.mana_cost));
                let origin = bind_printed_declaration(
                    clauses,
                    face_index,
                    FrameSyntaxSubject::KickerCost,
                    crate::compiler_kicker::registered_cost_registry(),
                    |text| text == printed,
                )?;
                *kicker = Some(cost);
                Some(origin)
            }
            Self::Suspend(spec) if face.suspend.is_none() => {
                let printed = format!(
                    "Suspend {}—{}",
                    spec.time_counters,
                    printed_mana(&spec.mana_cost),
                );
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
            Self::Flashback(_)
            | Self::Buyback(_)
            | Self::Evoke(_)
            | Self::Kicker(_)
            | Self::Suspend(_)
            | Self::ConvertedCast(_) => None,
        }
    }
}

fn printed_buyback_payload(cost: &BuybackSpec) -> Option<String> {
    Some(match cost.additional_costs.as_slice() {
        [] if cost.mana_cost.symbols.is_empty() => "{0}".to_owned(),
        [] => printed_mana(&cost.mana_cost),
        [AdditionalCostSpec::PayLife(NumberExpr::Constant(amount))] => format!("Pay {amount} life"),
        [AdditionalCostSpec::Sacrifice(crate::TargetSpecPredicate::PermanentTypes(types))]
            if types.as_slice() == [crate::PermanentType::Land] =>
        {
            "Sacrifice a land".to_owned()
        }
        _ => return None,
    })
}

fn restriction(condition: &ir::Condition, name: &str) -> Option<CardCastingRestriction> {
    use CardCastingRestriction as Restriction;
    use ir::{Condition, ObjectFilter, PlayerRef, PlayerSet, TurnWindow as Window};

    match condition {
        Condition::Compare {
            left: ir::Expr::CountObjects(objects),
            test:
                ir::NumberTest::Compare {
                    comparison: ir::Comparison::Equal,
                    value: ir::Expr::Constant(0),
                },
        } if matches!(objects.as_ref(), ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            filter: ObjectFilter::Name(named),
        } if named == name) =>
        {
            Some(Restriction::NoPermanentNamedOnBattlefield)
        }
        Condition::Window(Window::BeforeCombatDamage) => Some(Restriction::BeforeCombatDamage),
        Condition::Window(Window::DeclareBlockers) => Some(Restriction::DeclareBlockersStep),
        Condition::Window(Window::BeforeBlockersDeclared) => Some(Restriction::BeforeBlockers),
        Condition::AllOf(conditions) => match conditions.as_slice() {
            [
                Condition::Window(Window::DeclareAttackers),
                Condition::PlayerState {
                    player: PlayerRef::AbilityController,
                    state: ir::PlayerState::BeingAttacked,
                },
            ] => Some(Restriction::DeclareAttackersStepIfAttacked),
            [
                Condition::Window(Window::DeclareAttackers),
                Condition::PlayerIsActive(PlayerRef::AbilityController),
            ] => Some(Restriction::DeclareAttackersStep),
            [
                Condition::Window(Window::BeforeBlockersDeclared),
                Condition::Window(Window::Combat),
            ] => Some(Restriction::CombatBeforeBlockers),
            [
                Condition::Window(Window::BeforeBlockersDeclared),
                Condition::Window(Window::Combat),
                Condition::PlayerIsActive(PlayerRef::AbilityController),
            ] => Some(Restriction::CombatOnYourTurnBeforeBlockers),
            [
                Condition::Window(window),
                Condition::ExistsPlayer {
                    players: PlayerSet::OpponentsOf(PlayerRef::AbilityController),
                    binding,
                    condition,
                },
            ] if matches!(condition.as_ref(),
                Condition::PlayerIsActive(PlayerRef::Bound(active)) if active.0 == binding.0
            ) =>
            {
                match window {
                    Window::BeforeAttackersDeclared => {
                        Some(Restriction::OpponentTurnBeforeAttackers)
                    }
                    Window::Upkeep => Some(Restriction::OpponentUpkeep),
                    _ => None,
                }
            }
            _ => None,
        },
        condition
            if let Some((PlayerRef::AbilityController, ObjectFilter::AllOf(filters), 1)) =
                control_count(condition)
                && matches!(
                    filters.as_slice(),
                    [
                        ObjectFilter::CardType(CardType::Land),
                        ObjectFilter::Supertype(
                            oracle_ir_grammar::model::mtg_types::SuperType::Snow
                        )
                    ]
                ) =>
        {
            Some(Restriction::ControlledSnowLand)
        }
        _ => None,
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

pub(super) fn is_kicked_source(condition: &ir::Condition) -> bool {
    matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::State(ir::ObjectState::Kicked),
        }
    )
}

pub(super) fn multikicker_entry_life(amount: &ir::Expr) -> Option<Lowered> {
    use ir::Expr::{Constant, TimesKicked};

    let ir::Expr::Multiply(left, right) = amount else {
        return None;
    };
    let ((Constant(value), TimesKicked(ir::ObjectRef::Source))
    | (TimesKicked(ir::ObjectRef::Source), Constant(value))) = (left.as_ref(), right.as_ref())
    else {
        return None;
    };
    let multiplier = u16::try_from(*value).ok().filter(|value| *value > 0)?;
    Some(crate::compiler_triggers::multikicker::entry_life(
        multiplier,
    ))
}

pub(super) fn kicked_entry_counters(body: &ir::Program) -> Option<Lowered> {
    let [
        ir::Instruction::If {
            condition,
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || !is_kicked_source(condition) {
        return None;
    }
    let [ir::Instruction::Effect { operation, .. }, remaining @ ..] = then.instructions.as_slice()
    else {
        return None;
    };
    let ir::Operation::ModifyEvent {
        change:
            ir::EventChange::AddCounters {
                kind,
                amount: ir::Expr::Constant(count),
            },
    } = operation
    else {
        return None;
    };
    let count = u32::try_from(*count).ok().filter(|count| *count > 0)?;
    let mut effects = vec![crate::EffectSpec::EntersWithCounters {
        counter: counter(kind)?,
        count: crate::EntryCounterAmount::Expression(NumberExpr::Constant(i64::from(count))),
    }];
    match remaining {
        [] => {}
        [
            ir::Instruction::Effect {
                operation:
                    ir::Operation::ModifyEvent {
                        change: ir::EventChange::Entry(ir::BattlefieldState::Changes(changes)),
                    },
                ..
            },
        ] if matches!(
            changes.as_slice(),
            [ir::Change::GrantKeyword(ir::Keyword::Fear)]
        ) =>
        {
            effects.push(crate::EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Fear,
                recipient: crate::EffectRecipient::Source,
            });
        }
        _ => return None,
    }
    crate::compiler_kicked_entry::guarded_entry(effects)
}

pub(super) fn kicked_entry(
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<super::lowering::Lowered> {
    use super::lowering::{first_target, single_target, target_domain};
    use crate::{
        EffectPrimitive, EffectRecipient, EffectSpec, PermanentType, TargetSpecPredicate,
        TriggerEffect, TriggerPlayer,
    };
    use ir::{Expr::Constant, Operation, PlayerRef::AbilityController, PlayerSet::One};

    let (effect, targets, mechanic) = match single_operation(body)? {
        Operation::Draw {
            players: One(AbilityController),
            amount: Constant(count),
        } if *count > 1 && unannounced(announcement) => (
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: NumberExpr::Constant(i64::from(u32::try_from(*count).ok()?)),
                recipient: EffectRecipient::AbilityController,
            }),
            Vec::new(),
            "trigger.kicker_entry_draw",
        ),
        Operation::GainLife {
            players: One(AbilityController),
            amount: Constant(amount),
        } if *amount > 0 && unannounced(announcement) => (
            EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::GainLife {
                    player: TriggerPlayer::AbilityController,
                    amount: *amount,
                },
            },
            Vec::new(),
            "trigger.kicker_entry_life",
        ),
        operation @ Operation::Move {
            destination: ir::MovementDestination::OwnersHand(_),
            ..
        } => {
            let (crate::AbilityAst::SpellEffects(mut spell), _, mechanic) =
                lowering::targeted_graveyard_return(announcement, operation)
                    .or_else(|| lowering::battlefield_owner_hand(announcement, operation))?
            else {
                return None;
            };
            (spell.effects.pop()?, spell.targets, mechanic)
        }
        Operation::Destroy {
            objects,
            regeneration: true,
        } if first_target(objects) => {
            let target = single_target(announcement)?;
            if !target_domain(
                target,
                &ir::ObjectKind::Permanent,
                ir::EventZone::Battlefield,
            ) || !matches!(target.filter, ir::ObjectFilter::CardType(CardType::Land))
            {
                return None;
            }
            (
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                },
                vec![crate::ability_spec::one(
                    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Land]),
                )],
                "trigger.kicker_entry_destroy_land",
            )
        }
        _ => return None,
    };
    Some(crate::compiler_triggers::kicker::kicked_entry(
        effect, targets, mechanic,
    ))
}

pub(super) fn variable_constraint(
    ability: &ir::Ability,
) -> Option<crate::compiler_variable_x::VariableConstraints> {
    if let Some(maximum) = variable_maximum(ability) {
        return Some(crate::compiler_variable_x::VariableConstraints {
            maximum: Some(maximum),
            definition: None,
        });
    }
    let ir::Ability::Casting(ir::CastingRule::Require(ir::Condition::ExistsPlayer {
        players: ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController),
        binding,
        condition,
    })) = lowering::without_presentation(ability)
    else {
        return None;
    };
    let ir::Condition::Compare {
        left: ir::Expr::AnnouncedX,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::Equal,
                value: ir::Expr::CountObjects(objects),
            },
    } = condition.as_ref()
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter: ir::ObjectFilter::AnyOf(types),
    } = objects.as_ref()
    else {
        return None;
    };
    if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(player)) if player.0 == binding.0)
        || !matches!(
            types.as_slice(),
            [
                ir::ObjectFilter::CardType(CardType::Artifact),
                ir::ObjectFilter::CardType(CardType::Creature),
            ] | [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::CardType(CardType::Artifact),
            ]
        )
    {
        return None;
    }
    Some(crate::compiler_variable_x::VariableConstraints {
        maximum: None,
        definition: Some(crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards),
    })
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
        for symbol in [
            SourceSymbol::Color(Chosen),
            SourceSymbol::Hybrid(Blue, Blue),
            SourceSymbol::Hybrid(Colorless, Blue),
            SourceSymbol::MonocoloredHybrid(Colorless),
            SourceSymbol::Phyrexian(vec![Blue, Red]),
            SourceSymbol::Rainbow,
        ] {
            assert!(parsed_mana_symbols(&[symbol]).is_none());
        }
    }
}
