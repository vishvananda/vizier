//! Bind printed face clauses and record programs for their Oracle AST nodes.

use oracle_ir_grammar::model::ir;
use vizier_rules::Ruleset;

use crate::source::NormalizedFace;
use crate::{CardCoverage, CompiledAbility, FrameSyntax, Layout};

use super::super::{LowerRequest, blank_text, input, lower_and_record};
use super::{
    alternates, aura, casting, casting_forms, keyword_presentation, keywords, leveler, lowering,
    station,
};

type LoweredFrame = (
    Vec<FrameSyntax>,
    Option<crate::KickerCost<crate::ManaCostExpr>>,
    input::AstFace,
);

pub(super) fn lower_face(
    (index, layout, inset, meld): (
        usize,
        Layout,
        Option<usize>,
        Option<lowering::meld::Pair<'_>>,
    ),
    face: &mut NormalizedFace,
    parsed: &ir::Card,
    ruleset: &Ruleset,
    abilities: &mut Vec<crate::CompiledAbility>,
    coverage: &mut CardCoverage,
    frame_offset: usize,
) -> Result<LoweredFrame, (usize, &'static str)> {
    if let Some((ordinal, _)) = parsed
        .abilities
        .iter()
        .enumerate()
        .filter(|(_, ability)| {
            matches!(
                lowering::without_presentation(ability),
                ir::Ability::Mechanic {
                    mechanic: ir::Mechanic::Casualty | ir::Mechanic::CasualtyX,
                    ..
                }
            )
        })
        .nth(1)
    {
        return Err((
            ordinal,
            "multiple casualty instances need independent casting elections",
        ));
    }
    let artifact = face
        .type_line
        .card_types
        .iter()
        .any(|kind| kind == "Artifact");
    let artifact_creature = artifact
        && face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Creature");
    let equipment = artifact
        && face
            .type_line
            .subtypes
            .iter()
            .any(|kind| kind == "Equipment");
    let aura_host = aura::face_host(face, &parsed.abilities)?
        .or_else(|| lowering::licid::face_host(&parsed.abilities));
    let mut damage_source_types =
        face.type_line
            .card_types
            .iter()
            .filter_map(|kind| match kind.as_str() {
                "Creature" => Some(crate::PermanentType::Creature),
                "Land" => Some(crate::PermanentType::Land),
                _ => None,
            });
    let damage_source = damage_source_types
        .next()
        .filter(|_| damage_source_types.next().is_none());
    let mut alternate_links = alternates::link_graveyard_permissions(&parsed.abilities)?;
    let linked_exile = lowering::linked_exile::pair(&parsed.abilities);
    let spell_cost_bodies = lowering::spell_cost::link(&parsed.abilities, &mut alternate_links);
    let printed = crate::compiler_reminder::strip(&face.oracle_text).ok();
    let source_clauses = printed
        .as_deref()
        .map(crate::compiler_modal::source_clauses);
    let split_clauses = source_clauses.as_deref().and_then(|clauses| {
        lowering::spell_cost::split_standalone_costs(clauses, &parsed.abilities, &spell_cost_bodies)
    });
    let clauses = split_clauses.as_deref().or(source_clauses.as_deref());
    let mut shared_printed_nodes =
        keywords::shared_printed_nodes(clauses.unwrap_or_default(), &parsed.abilities);
    if let Some(inset) = inset {
        shared_printed_nodes[inset] = true;
    }
    let is_saga = face.type_line.subtypes.iter().any(|kind| kind == "Saga");
    let saga =
        lowering::saga::Chapters::bind(is_saga, &parsed.abilities, clauses.unwrap_or_default())?;
    let levels = leveler::Stages::bind(
        layout == Layout::Leveler,
        &parsed.abilities,
        clauses.unwrap_or_default(),
    )?;
    let station = station::Section::bind(layout, face, &parsed.abilities)?;
    if let Some(levels) = &levels
        && !face
            .type_line
            .card_types
            .iter()
            .any(|kind| kind == "Creature")
    {
        return Err((levels.node, "Level Up stages require a creature face"));
    }
    let spell_face = face
        .type_line
        .card_types
        .iter()
        .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery"));
    let ascend_prefix = spell_face
        .then(|| {
            parsed
                .abilities
                .iter()
                .position(|ability| lowering::spell_ascend_tail(ability).is_some())
        })
        .flatten();
    let origins = keywords::bind(
        index,
        clauses,
        &parsed.abilities,
        &spell_cost_bodies,
        &mut shared_printed_nodes,
        |node| {
            saga.as_ref()
                .filter(|saga| saga.node < node)
                .map_or(0, lowering::saga::Chapters::extra_clauses)
                + levels
                    .as_ref()
                    .filter(|levels| levels.node < node)
                    .map_or(0, leveler::Stages::extra_clauses)
                + usize::from(ascend_prefix.is_some_and(|prefix| prefix < node))
        },
    )?
    .into_iter()
    .peekable();
    let is_craft_back = layout == Layout::Transform
        && index == 1
        && abilities
            .iter()
            .any(|ability| ability.mechanic_id == "craft.return_transformed");
    FaceLowering {
        index,
        layout,
        face,
        parsed,
        ruleset,
        abilities,
        coverage,
        source_clauses: source_clauses.as_deref().unwrap_or_default(),
        clauses: clauses.unwrap_or_default(),
        shared_printed_nodes,
        spell_cost_bodies,
        alternate_links,
        linked_exile,
        saga,
        levels,
        station,
        meld,
        origins,
        entry: EntryBindings {
            choices: lowering::entry_values::recorded_choices(&parsed.abilities),
            has_unique_number: lowering::stored_number::has_unique_entry(&parsed.abilities),
            has_life_pair: lowering::entry_life::has_pair(&parsed.abilities),
        },
        artifact_creature,
        equipment,
        aura_host,
        damage_source,
        ascend_prefix,
        is_craft_back,
        recorded: Vec::new(),
        kicker: None,
        variable_constraint: None,
        shared_clauses: 0,
        joined_declarations: 0,
        expanded_clauses: 0,
        folded: None,
    }
    .lower(inset, frame_offset)
}

type PrintedClauses<'a> = &'a [(usize, &'a str)];
type VariableConstraint = (
    usize,
    crate::compiler_variable_x::VariableConstraints,
    crate::compiler_variable_x::syntax::FaceConstraints,
);

struct FaceLowering<'a> {
    index: usize,
    layout: Layout,
    face: &'a mut NormalizedFace,
    parsed: &'a ir::Card,
    ruleset: &'a Ruleset,
    abilities: &'a mut Vec<CompiledAbility>,
    coverage: &'a mut CardCoverage,
    source_clauses: PrintedClauses<'a>,
    clauses: PrintedClauses<'a>,
    shared_printed_nodes: Vec<bool>,
    spell_cost_bodies: Vec<bool>,
    alternate_links: Vec<Option<usize>>,
    linked_exile: Option<lowering::linked_exile::LinkedPair>,
    saga: Option<lowering::saga::Chapters<'a>>,
    levels: Option<leveler::Stages<'a>>,
    station: Option<station::Section>,
    meld: Option<lowering::meld::Pair<'a>>,
    origins: std::iter::Peekable<std::vec::IntoIter<(usize, FrameSyntax)>>,
    entry: EntryBindings,
    artifact_creature: bool,
    equipment: bool,
    aura_host: Option<aura::Host>,
    damage_source: Option<crate::PermanentType>,
    ascend_prefix: Option<usize>,
    is_craft_back: bool,
    recorded: Vec<FrameSyntax>,
    kicker: Option<crate::KickerCost<crate::ManaCostExpr>>,
    variable_constraint: Option<VariableConstraint>,
    shared_clauses: usize,
    joined_declarations: usize,
    expanded_clauses: usize,
    folded: Option<(usize, usize)>,
}

struct EntryBindings {
    choices: Vec<crate::EntryValueKind>,
    has_unique_number: bool,
    has_life_pair: bool,
}

#[derive(Clone, Copy)]
struct PrintedNode<'a> {
    ability: &'a ir::Ability,
    ordinal: usize,
    printed_index: usize,
}

impl PrintedNode<'_> {
    fn source<'a>(
        &'a self,
        text: &'a str,
        name: &'a str,
        clauses: PrintedClauses<'a>,
        entry: &'a EntryBindings,
    ) -> lowering::Source<'a> {
        lowering::Source {
            text,
            name,
            clause: clauses.get(self.printed_index).map(|(_, clause)| *clause),
            label: keyword_presentation::presentation_label(self.ability),
            entry_choices: &entry.choices,
            has_unique_entry_number: entry.has_unique_number,
        }
    }
}

#[derive(Default)]
struct ClauseOwnership {
    same_clause: bool,
    shared_tail_clause: bool,
    spell_body_clause: bool,
    following_clauses: usize,
    context_owner: Option<usize>,
}

enum PreparedNode {
    Programs(Vec<lowering::Lowered>),
    Recorded,
}

impl FaceLowering<'_> {
    fn lower(
        mut self,
        inset: Option<usize>,
        frame_offset: usize,
    ) -> Result<LoweredFrame, (usize, &'static str)> {
        let face_program_start = self.abilities.len();
        let mut nodes = Vec::with_capacity(self.parsed.abilities.len());
        for (ordinal, ability) in self.parsed.abilities.iter().enumerate() {
            let companion = self
                .folded
                .and_then(|(owner, end)| (ordinal > owner && ordinal < end).then_some(owner));
            self.shared_clauses += usize::from(
                self.shared_printed_nodes[ordinal]
                    || self.spell_cost_bodies[ordinal]
                    || companion.is_some(),
            );
            let program_start = self.abilities.len();
            let frame_start = frame_offset + self.recorded.len();
            if inset == Some(ordinal) {
                nodes.push(input::AstNode {
                    programs: program_start..program_start,
                    frames: frame_start..frame_start,
                    companion_of: None,
                    prototype_inset: true,
                });
                continue;
            }
            let clause_programs = self
                .entry
                .has_life_pair
                .then(|| lowering::entry_life::lower(ability).map(|part| vec![part]))
                .flatten()
                .or_else(|| lowering::single_clause_programs(ability, self.equipment))
                .or_else(|| lowering::attached_counter_programs(ability, self.aura_host))
                .or_else(|| lowering::entry_copy::with_upkeep_recopy(ability));
            let mut ownership = ClauseOwnership {
                same_clause: clause_programs.is_some(),
                ..ClauseOwnership::default()
            };
            let node = PrintedNode {
                ordinal,
                ability,
                printed_index: self.printed_index(ordinal),
            };
            let lowered =
                if let Some((_, origin)) = self.origins.next_if(|(node, _)| *node == ordinal) {
                    self.recorded.push(origin);
                    None
                } else if self.alternate_links[ordinal].is_some() || companion.is_some() {
                    None
                } else if let Some(prepared) = self.lower_prepared_node(node, &mut ownership)? {
                    match prepared {
                        PreparedNode::Programs(programs) => Some(programs),
                        PreparedNode::Recorded => None,
                    }
                } else if clause_programs.is_some() {
                    clause_programs
                } else {
                    self.lower_effect_node(node, &mut ownership)?
                };
            if let Some(lowered) = lowered {
                self.record_programs(ordinal, program_start, lowered, &ownership);
            }
            self.expanded_clauses += ownership.following_clauses;
            nodes.push(input::AstNode {
                programs: program_start..self.abilities.len(),
                frames: frame_start..frame_offset + self.recorded.len(),
                companion_of: self.alternate_links[ordinal]
                    .or(companion)
                    .or(ownership.context_owner),
                prototype_inset: false,
            });
        }
        let next_clause = self.printed_index(self.parsed.abilities.len());
        blank_text::lower(
            self.face,
            self.index,
            next_clause,
            self.ruleset,
            self.abilities,
            self.coverage,
        );
        let keyword_positions = keyword_presentation::bind_positions(
            &self.parsed.abilities,
            &self.abilities[face_program_start..],
            self.clauses,
        );
        let binding = input::AstFace::new(self.parsed, nodes, keyword_positions)
            .map_err(|_| (0, "cannot bind the Oracle AST face"))?;
        Ok((self.recorded, self.kicker, binding))
    }

    fn printed_index(&self, ordinal: usize) -> usize {
        ordinal + self.joined_declarations + self.expanded_clauses - self.shared_clauses
    }

    fn lower_prepared_node(
        &mut self,
        node: PrintedNode<'_>,
        ownership: &mut ClauseOwnership,
    ) -> Result<Option<PreparedNode>, (usize, &'static str)> {
        let PrintedNode {
            ordinal,
            ability,
            printed_index,
        } = node;
        let Self {
            index,
            layout,
            face,
            parsed,
            ruleset,
            abilities,
            coverage,
            clauses,
            entry,
            is_craft_back,
            ascend_prefix,
            expanded_clauses,
            joined_declarations,
            recorded,
            levels,
            station,
            saga,
            meld,
            ..
        } = self;
        let (index, layout) = (*index, *layout);
        let source = node.source(&face.oracle_text, &face.name, clauses, entry);
        let ClauseOwnership {
            spell_body_clause,
            following_clauses,
            ..
        } = ownership;
        let programs = if index == 0
            && matches!(layout, Layout::Normal | Layout::Transform)
            && let Some(lowered) = lowering::craft::front(ability)
        {
            Some(vec![lowered])
        } else if *is_craft_back && let Some(lowered) = lowering::craft::back(ability) {
            Some(vec![lowered])
        } else if let Some(parts) = lowering::teamwork::lower(
            ability,
            source,
            clauses.get(printed_index + 1).map(|(_, clause)| *clause),
        ) {
            Some(parts)
        } else if *ascend_prefix == Some(ordinal) {
            let (start, clause) = clauses
                .get(printed_index)
                .copied()
                .filter(|(_, clause)| *clause == "Ascend")
                .ok_or((ordinal, "spell Ascend needs a printed keyword clause"))?;
            let flags =
                crate::compiler_keywords::registered_keyword_flags(clause, &["Ascend".to_owned()])
                    .ok_or((ordinal, "cannot bind spell Ascend"))?;
            let program = lowering::lower_ascend_tail(
                ability,
                lowering::Source {
                    clause: clauses.get(printed_index + 1).map(|(_, clause)| *clause),
                    ..source
                },
            )
            .ok_or((ordinal, "unsupported spell Ascend resolution program"))?;
            // The resolution-start keyword and the tail share one spell and target check.
            recorded.extend(crate::compiler::frame_syntax::keyword_flags(
                flags,
                clause,
                (index, printed_index, start),
            ));
            *spell_body_clause = true;
            *following_clauses = 1;
            Some(vec![program])
        } else if let Some(lowered) = lowering::destroy_then_pump_creatures(ability) {
            *following_clauses = usize::from(
                clauses
                    .get(printed_index + 1)
                    .is_some_and(|(_, clause)| clause.starts_with("All creatures get ")),
            );
            Some(vec![lowered])
        } else if let Some(parts) = lowering::split_venture(
            ability,
            source,
            clauses.get(printed_index + 1).map(|(_, clause)| *clause),
        ) {
            Some(parts)
        } else if let Some(lowered) = lowering::block_reactions::untap_then_repeated_pump(ability) {
            *following_clauses =
                usize::from(clauses.get(printed_index + 1).is_some_and(|(_, clause)| {
                    clause.starts_with("Whenever a creature blocks this turn,")
                }));
            Some(vec![lowered])
        } else if let Some(parts) =
            lowering::block_reactions::control_blockers_until_combat_ends(ability)
        {
            Some(parts)
        } else if let Some(branch) = casting_forms::Branch::from_ability(ability) {
            if parsed.abilities.len() != 1 {
                return Err((
                    ordinal,
                    "Oracle AST casting form must bind the full spell face",
                ));
            }
            *expanded_clauses += branch.extra_clauses();
            abilities.push(
                branch
                    .lower(index, clauses, source, ruleset, coverage)
                    .ok_or((ordinal, "unsupported Oracle AST alternative casting branch"))?,
            );
            None
        } else if let Some(gift) = lowering::gift::Gift::from_ast(ability) {
            let (start, declaration) = clauses
                .get(printed_index)
                .copied()
                .ok_or((ordinal, "Gift needs a printed declaration"))?;
            if face.gift.is_some() {
                return Err((
                    ordinal,
                    "multiple Gift declarations need separate casting elections",
                ));
            }
            recorded.push(
                crate::compiler_gift::frame(gift.kind, declaration, (index, printed_index, start))
                    .ok_or((
                        ordinal,
                        "Gift delivery must match the displayed declaration",
                    ))?,
            );
            face.gift = Some(gift.kind);
            let is_spell = face
                .type_line
                .card_types
                .iter()
                .any(|kind| matches!(kind.as_str(), "Instant" | "Sorcery"));
            let lowered = if is_spell {
                let (_, body) = clauses
                    .get(printed_index + 1)
                    .copied()
                    .ok_or((ordinal, "Gift spell needs a printed body"))?;
                *joined_declarations += if gift.has_ordered_phase() { 2 } else { 1 };
                gift.spell(lowering::Source {
                    clause: Some(body),
                    ..source
                })
            } else {
                gift.entry()
            };
            Some(vec![
                lowered.ok_or((ordinal, "unsupported Oracle AST Gift branch"))?,
            ])
        } else if let Some(section) = lowering::staged::Section::from_ability(layout, ability) {
            if ordinal + 1 != parsed.abilities.len() {
                return Err((
                    ordinal,
                    "Oracle AST Class or Case must own the remaining printed clauses",
                ));
            }
            *expanded_clauses += section
                .lower(
                    (index, printed_index),
                    clauses,
                    source,
                    ruleset,
                    abilities,
                    coverage,
                )
                .ok_or((ordinal, "unsupported Oracle AST Class or Case section"))?;
            None
        } else if let Some(levels) = levels.as_ref().filter(|levels| levels.node == ordinal) {
            levels
                .lower((index, printed_index), source, ruleset, abilities, coverage)
                .ok_or((
                    ordinal,
                    "unsupported Oracle AST Level Up cost, range or stage ability",
                ))?;
            *expanded_clauses += levels.extra_clauses();
            None
        } else if let Some(station) = station
            .as_ref()
            .filter(|station| station.owns(ordinal, ability))
        {
            *expanded_clauses += station
                .record(
                    ordinal,
                    ability,
                    station::PrintedStage {
                        face: index,
                        clause: printed_index,
                        source,
                        following: clauses.get(printed_index + 1..).unwrap_or_default(),
                    },
                    ruleset,
                    abilities,
                    coverage,
                )
                .ok_or((
                    ordinal,
                    "unsupported Oracle AST Station threshold or program",
                ))?;
            None
        } else if let Some(saga) = saga.as_ref().filter(|saga| saga.node == ordinal) {
            Some(saga.lower(printed_index, source).ok_or((
                ordinal,
                "unsupported Oracle AST Saga chapters or printed groups",
            ))?)
        } else if let Some(lowered) = saga
            .as_ref()
            .and_then(|saga| saga.read_ahead(ability, source))
        {
            Some(vec![lowered])
        } else if let Some(lowered) = meld.and_then(|pair| pair.lower(ability)) {
            Some(vec![lowered])
        } else {
            return Ok(None);
        };
        Ok(Some(
            programs.map_or(PreparedNode::Recorded, PreparedNode::Programs),
        ))
    }

    fn lower_effect_node(
        &mut self,
        node: PrintedNode<'_>,
        ownership: &mut ClauseOwnership,
    ) -> Result<Option<Vec<lowering::Lowered>>, (usize, &'static str)> {
        let PrintedNode {
            ordinal,
            ability,
            printed_index,
        } = node;
        let index = self.index;
        let face = &mut *self.face;
        let parsed = self.parsed;
        let clauses = self.clauses;
        let aura_host = self.aura_host;
        let source = node.source(&face.oracle_text, &face.name, clauses, &self.entry);
        let ClauseOwnership {
            same_clause,
            shared_tail_clause,
            spell_body_clause,
            context_owner,
            ..
        } = ownership;
        let programs = if let Some(lowered) = self
            .linked_exile
            .as_ref()
            .and_then(|pair| pair.lower(ordinal))
            .or_else(|| {
                lowering::linked_exile::hideaway_return(ability, &parsed.abilities[..ordinal])
            }) {
            Some(vec![lowered])
        } else if let Some(lowered) = lowering::conditional_static::paired_forest_count(
            ability,
            parsed.abilities.get(ordinal + 1),
            source.clause,
        ) {
            self.folded = Some((ordinal, ordinal + 2));
            Some(vec![lowered])
        } else if let Some(lowered) = lowering::graveyard_triggers::combined_attached_return(
            ability,
            parsed.abilities.get(ordinal + 1),
            aura_host,
            source.clause,
        ) {
            self.folded = Some((ordinal, ordinal + 2));
            Some(vec![lowered])
        } else if let Some(lowered) = lowering::static_rules::colorless_damage_sources(
            &parsed.abilities[ordinal..],
            source.clause,
        ) {
            self.folded = Some((ordinal, ordinal + 2));
            Some(vec![lowered])
        } else if let Some(lowered) =
            lowering::chosen_color::global(&parsed.abilities[ordinal..], source)
        {
            self.folded = Some((ordinal, ordinal + 3));
            Some(vec![lowered])
        } else if self.spell_cost_bodies.get(ordinal + 1) == Some(&true) {
            *shared_tail_clause = source
                .clause
                .is_some_and(|clause| lowering::spell_cost::separate_clause(ability, clause));
            *spell_body_clause = *shared_tail_clause;
            Some(
                lowering::spell_cost::lower(
                    ability,
                    &parsed.abilities[ordinal + 1],
                    ordinal,
                    source,
                )
                .ok_or((ordinal, "unsupported Oracle AST casting cost or spell body"))?,
            )
        } else if let Some(lowered) =
            alternates::lower(ability, self.alternate_links.contains(&Some(ordinal))).or_else(
                || {
                    keywords::backup(
                        ability,
                        &parsed.abilities[ordinal + 1..],
                        clauses,
                        printed_index,
                        source,
                    )
                },
            )
        {
            Some(vec![lowered])
        } else if let Some(restriction) = deck_restriction(ability) {
            let (start, clause) = clauses
                .get(printed_index)
                .copied()
                .ok_or((ordinal, "deck permission needs a printed clause"))?;
            self.recorded.push(
                crate::compiler::frame_syntax::bind_deck_restriction(
                    restriction,
                    &face.name,
                    clause,
                    (index, printed_index, start),
                )
                .ok_or((ordinal, "deck permission needs a printed self-reference"))?,
            );
            None
        } else if let Some(constraint) = casting::variable_constraint(ability) {
            let next = ordinal + 1;
            let origins = clauses.get(printed_index).copied().and_then(|clause| {
                crate::compiler_variable_x::syntax::FaceConstraints::from_oracle(
                    constraint,
                    clause,
                    index,
                    printed_index,
                )
            });
            if self.variable_constraint.is_some()
                || !parsed.abilities.get(next).is_some_and(|next| {
                    matches!(
                        lowering::without_presentation(next),
                        ir::Ability::Spell { .. }
                    )
                })
            {
                return Err((
                    ordinal,
                    "X constraint needs a matching printed clause and following spell",
                ));
            }
            *context_owner = Some(next);
            let origins =
                origins.ok_or((ordinal, "X constraint needs a matching printed clause"))?;
            self.variable_constraint = Some((next, constraint, origins));
            None
        } else if let Some((cost, fixed, token)) = lowering::madness_equal_token_life_branch(
            ability,
            clauses.get(printed_index + 1).map(|(_, clause)| *clause),
        ) {
            Some(self.lower_madness_branch(node, (cost, fixed, token))?)
        } else if let Some((cost, program)) = casting::declaration(ability, &face.name) {
            // A Kicker branch folds the printed keyword and the adjacent spell
            // effect into one node. Suspend and Madness each own one clause.
            self.joined_declarations +=
                usize::from(matches!(&cost, casting::Declaration::Kicker(_)) && program.is_some());
            let origin = cost
                .bind(
                    face,
                    index,
                    self.source_clauses,
                    clauses.get(printed_index).map(|(_, clause)| *clause),
                    &mut self.kicker,
                    self.coverage,
                )
                .ok_or((ordinal, "casting cost has no unique matching source clause"))?;
            self.recorded.push(origin);
            program.map(|ability| vec![ability])
        } else if let Some(parts) =
            aura_host.and_then(|host| aura::control_and_suppress(ability, host))
        {
            *shared_tail_clause = source.clause == Some("You control enchanted creature.")
                && clauses.get(printed_index + 1).is_some_and(|(_, clause)| {
                    clause.starts_with("Enchanted creature gets ")
                        && clause.ends_with(" and loses all abilities.")
                });
            *same_clause = !*shared_tail_clause;
            Some(parts)
        } else if let Some(parts) = aura_host.and_then(|host| {
            aura::control_and_evasion(
                host,
                ability,
                parsed.abilities.get(ordinal + 1)?,
                source.clause,
                clauses.get(printed_index + 1).map(|(_, clause)| *clause),
            )
        }) {
            self.folded = Some((ordinal, ordinal + 2));
            *shared_tail_clause = true;
            Some(parts)
        } else if let Some(parts) = aura_host.and_then(|host| {
            aura::split_static(
                ability,
                host,
                source.clause,
                clauses.get(printed_index + 1).map(|(_, clause)| *clause),
            )
        }) {
            *shared_tail_clause = true;
            Some(parts)
        } else if let Some(parts) =
            aura_host.and_then(|host| aura::compound_characteristics(ability, host))
        {
            *same_clause = true;
            Some(parts)
        } else if let Some((parts, shared)) = lowering::attached_grants::lower(
            ability,
            self.equipment,
            aura_host,
            source,
            clauses.get(printed_index + 1).map(|(_, clause)| *clause),
        ) {
            *same_clause = shared;
            Some(parts)
        } else if let Some(parts) =
            lowering::conditional_static::face(ability, self.damage_source, aura_host, source)
        {
            *same_clause = true;
            Some(parts)
        } else if let Some(parts) = lowering::token_events::entry_and_death(ability, source.clause)
            .or_else(|| lowering::hand_shuffle_receipt::entry_and_death(ability))
        {
            *same_clause = true;
            Some(parts)
        } else if let Some(linked) = lowering::imprint::face(ability, &parsed.abilities) {
            Some(vec![linked])
        } else if let Some(parts) = lowering::player_access::lower(
            ability,
            clauses.get(printed_index..).unwrap_or_default(),
            aura_host,
        ) {
            Some(parts)
        } else if let Some(profile) = self
            .artifact_creature
            .then(|| lowering::entry_values::artifact_creature_characteristics(ability))
            .flatten()
        {
            Some(vec![profile])
        } else {
            Some(
                lower_ordinary_or_disjoint_trigger(
                    ability,
                    self.equipment,
                    aura_host,
                    self.damage_source,
                    source,
                    same_clause,
                )
                .or_else(|| {
                    (self.layout == Layout::Normal)
                        .then(|| lowering::fixed_target_exile::lower(ability, &parsed.abilities))
                        .flatten()
                        .map(|lowered| vec![lowered])
                })
                .ok_or((ordinal, "unsupported Oracle AST operands"))?,
            )
        };
        Ok(programs)
    }

    fn lower_madness_branch(
        &mut self,
        node: PrintedNode<'_>,
        (cost, fixed, token): (crate::ManaCostExpr, u16, crate::TokenSpec),
    ) -> Result<Vec<lowering::Lowered>, (usize, &'static str)> {
        let PrintedNode {
            ordinal,
            printed_index,
            ..
        } = node;
        let origin = casting::Declaration::Madness(cost)
            .bind(
                self.face,
                self.index,
                self.source_clauses,
                self.clauses.get(printed_index).map(|(_, clause)| *clause),
                &mut self.kicker,
                self.coverage,
            )
            .ok_or((ordinal, "Madness branch needs a matching printed cost"))?;
        self.recorded.push(origin);
        let life = |amount| {
            crate::EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount,
                recipient: crate::EffectRecipient::AbilityController,
            })
        };
        let branch = crate::EffectSpec::BinaryBranch {
            kind: crate::BinaryBranchKind::AlternativeCostPaid(
                vizier_rules::AlternativeCountCost::Madness,
            ),
            success: vec![
                crate::EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::AnnouncedSpellX,
                    token: token.clone(),
                },
                life(crate::NumberExpr::Variable(crate::NumberVariable::ChosenX)),
            ],
            failure: vec![
                crate::EffectSpec::CreateToken {
                    count: crate::ResolutionNumberExpression::Constant(i64::from(fixed)),
                    token,
                },
                life(crate::NumberExpr::Constant(i64::from(fixed))),
            ],
        };
        Ok(vec![
            (
                crate::compiler_madness::trigger_ast(),
                "keyword.madness_mana",
                "casting.madness",
            ),
            (
                crate::ability_spec::spell_effects(vec![], vec![branch], None),
                "spell.alternative_cost_equal_token_life",
                "object.create_token",
            ),
        ])
    }

    fn record_programs(
        &mut self,
        ordinal: usize,
        program_start: usize,
        lowered: Vec<lowering::Lowered>,
        ownership: &ClauseOwnership,
    ) {
        let ClauseOwnership {
            spell_body_clause,
            shared_tail_clause,
            same_clause,
            ..
        } = *ownership;
        let first = self.printed_index(ordinal);
        if shared_tail_clause {
            self.expanded_clauses += 1;
        } else if !same_clause {
            self.expanded_clauses += lowered.len() - 1;
        }
        let context = self
            .variable_constraint
            .as_ref()
            .filter(|(owner, ..)| *owner == ordinal);
        for (offset, (mut ast, syntax, mechanic)) in lowered.into_iter().enumerate() {
            if let Some((_, constraint, _)) = context {
                ast = crate::compiler_variable_x::apply(ast, *constraint);
            }
            let clause_index = if spell_body_clause {
                first + 1
            } else if shared_tail_clause {
                first + usize::from(offset > 0)
            } else if same_clause {
                first
            } else {
                first + offset
            };
            let source = self
                .clauses
                .get(clause_index)
                .map_or(self.face.oracle_text.as_str(), |(_, clause)| *clause);
            lower_and_record(
                LowerRequest {
                    ast,
                    syntax,
                    mechanic,
                    source: source.to_owned(),
                    face: self.index,
                    ability: clause_index,
                },
                self.ruleset,
                self.abilities,
                self.coverage,
            );
        }
        if let Some((_, _, origins)) = context {
            origins.record(&mut self.abilities[program_start..]);
        }
    }
}

fn lower_ordinary_or_disjoint_trigger(
    ability: &ir::Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    damage_source: Option<crate::PermanentType>,
    source: lowering::Source<'_>,
    same_clause: &mut bool,
) -> Option<Vec<lowering::Lowered>> {
    lowering::ability(ability, equipment, aura_host, damage_source, source).or_else(|| {
        let arms = lowering::trigger_alternatives::lower(
            ability,
            equipment,
            aura_host,
            damage_source,
            source,
        )?;
        *same_clause = true;
        Some(arms)
    })
}

fn deck_restriction(ability: &ir::Ability) -> Option<crate::CardDeckRestriction> {
    use crate::CardDeckRestriction;
    use ir::DeckRule;

    let ir::Ability::DeckRule(rule) = lowering::without_presentation(ability) else {
        return None;
    };
    Some(match rule {
        DeckRule::CanBeCommander => CardDeckRestriction::CanBeCommander,
        DeckRule::AnyNumberOfCopies => CardDeckRestriction::UnlimitedCopies,
        DeckRule::RemoveUnlessPlayingForAnte => CardDeckRestriction::RequiresAnte,
        DeckRule::Partner(_)
        | DeckRule::DoctorsCompanion
        | DeckRule::ChooseBackground
        | DeckRule::UpToCopies(_)
        | DeckRule::NoMaximumDeckSize
        | DeckRule::AnyBasicLands
        | DeckRule::AnyCards(_)
        | DeckRule::AnyCardsWithOneAdditionalColor(_)
        | DeckRule::Banned
        | DeckRule::CommanderPair { .. }
        | DeckRule::CommanderNamedPregameSubstitution { .. }
        | DeckRule::CommanderWithCreatedToken { .. } => return None,
    })
}
