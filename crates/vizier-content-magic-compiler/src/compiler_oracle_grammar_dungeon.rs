//! Dungeon geometry binds the printed room effects to command-zone triggers.

use std::collections::BTreeMap;

use oracle_ir_grammar::{export, model::ir};
use vizier_content_magic::dungeon::DungeonRoomId;
use vizier_rules::Ruleset;

use crate::source_dungeon::{NormalizedDungeon, NormalizedDungeonRoom};
use crate::{CardCoverage, CompiledCard, NormalizedCard, compiler_dungeon};

use super::super::lowering_pipeline::Compiler;
use super::{LowerRequest, finish, finish_oracle_source, input, lowering, refuse};

pub(super) fn compile(
    card: NormalizedCard,
    mut coverage: CardCoverage,
    ruleset: &Ruleset,
    reading: &mut impl FnMut(&export::SourceFace) -> Result<ir::Card, String>,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let dungeon = card.dungeon.as_ref().expect("normalized dungeon");
    let location = Some((0, card.faces[0].oracle_text.len()));
    let mut abilities = Vec::new();
    let mut nodes = Vec::with_capacity(dungeon.rooms.len());
    let mut trees = Vec::with_capacity(dungeon.rooms.len());
    for (ordinal, room) in dungeon.rooms.iter().enumerate() {
        let (tree, lowered) = match effect(&card, room, reading) {
            Ok(parsed) => parsed,
            Err(detail) => return Err(refuse(coverage, location, Some(ordinal), detail)),
        };
        match compile_room(
            ruleset,
            &mut abilities,
            &mut coverage,
            ordinal,
            room,
            lowered,
        ) {
            Ok(node) => nodes.push(node),
            Err(error) => return Err(refuse(coverage, location, Some(ordinal), error)),
        }
        trees.push(tree);
    }
    finish_dungeon(card, coverage, ruleset, abilities, &trees, nodes)
}

pub(super) fn compile_face(
    mut card: NormalizedCard,
    mut coverage: CardCoverage,
    ruleset: &Ruleset,
    parsed: &ir::Card,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let location = Some((0, card.faces[0].oracle_text.len()));
    let (geometry, rooms) = match geometry(&card, parsed) {
        Ok(found) => found,
        Err(detail) => return Err(refuse(coverage, location, None, detail)),
    };
    let mut abilities = Vec::new();
    let mut nodes = Vec::with_capacity(rooms.len());
    for (ordinal, (room, ability)) in geometry.rooms.iter().zip(rooms).enumerate() {
        let lowered = match room_effect(&card, room, ability) {
            Ok(lowered) => lowered,
            Err(detail) => return Err(refuse(coverage, location, Some(ordinal), detail)),
        };
        match compile_room(
            ruleset,
            &mut abilities,
            &mut coverage,
            ordinal,
            room,
            lowered,
        ) {
            Ok(node) => nodes.push(node),
            Err(error) => return Err(refuse(coverage, location, Some(ordinal), error)),
        }
    }
    card.dungeon = Some(geometry);
    finish_dungeon(card, coverage, ruleset, abilities, parsed, nodes)
}

fn geometry<'a>(
    card: &NormalizedCard,
    parsed: &'a ir::Card,
) -> Result<(NormalizedDungeon, Vec<&'a ir::Ability>), &'static str> {
    let face = &card.faces[0];
    let (restricted, rooms) = match parsed.abilities.as_slice() {
        [
            ir::Ability::Unique(ir::UniqueAbility::VentureOnlyByName),
            rooms @ ..,
        ] => (true, rooms),
        rooms => (false, rooms),
    };
    if restricted
        != face
            .type_line
            .subtypes
            .iter()
            .any(|kind| kind == "Undercity")
    {
        return Err("Dungeon AST entry restriction differs from the source type");
    }
    let mut lines = face.oracle_text.lines().skip(usize::from(restricted));
    let mut names = BTreeMap::new();
    for (index, ability) in rooms.iter().enumerate() {
        let ir::Ability::DungeonRoom { name, .. } = ability else {
            return Err("Expected only room abilities after the dungeon entry restriction");
        };
        let id = u16::try_from(index + 1).map_err(|_| "Dungeon room count exceeds the limit")?;
        if names.insert(name.as_str(), DungeonRoomId(id)).is_some() {
            return Err("Duplicate room name in Dungeon AST");
        }
    }
    let mut geometry = Vec::with_capacity(rooms.len());
    let mut programs = Vec::with_capacity(rooms.len());
    for ability in rooms {
        let ir::Ability::DungeonRoom {
            name,
            body,
            leads_to,
        } = ability
        else {
            return Err("Expected a DungeonRoom AST");
        };
        let (printed_name, text) = lines
            .next()
            .and_then(|line| line.split_once(" — "))
            .ok_or("Dungeon AST room has no printed source line")?;
        if printed_name != name {
            return Err("Dungeon AST room name differs from the printed room");
        }
        let effect = text
            .split_once(" (Leads to: ")
            .map_or(text, |(effect, _)| effect);
        let exits = leads_to
            .iter()
            .map(|target| names.get(target.as_str()).copied())
            .collect::<Option<Vec<_>>>()
            .ok_or("Dungeon AST exit has no room")?;
        let id = names[name.as_str()];
        geometry.push(NormalizedDungeonRoom {
            label: name.clone(),
            oracle_line: id.0 - 1,
            id,
            oracle_effect: effect.to_owned(),
            exits,
        });
        programs.push(body.as_ref());
    }
    let ([entrance, ..], Some(bottom), None) = (geometry.as_slice(), geometry.last(), lines.next())
    else {
        return Err("Dungeon AST room count differs from the printed dungeon");
    };
    Ok((
        NormalizedDungeon {
            entrance: entrance.id,
            bottom: bottom.id,
            rooms: geometry,
        },
        programs,
    ))
}

fn compile_room(
    ruleset: &Ruleset,
    abilities: &mut Vec<crate::CompiledAbility>,
    coverage: &mut CardCoverage,
    ordinal: usize,
    room: &NormalizedDungeonRoom,
    (ast, syntax, mechanic): lowering::Lowered,
) -> Result<input::AstNode, String> {
    let start = abilities.len();
    let mut compiler = Compiler {
        ruleset,
        implicit_trigger: Some(compiler_dungeon::room_trigger(room.id)),
        abilities,
        coverage,
    };
    let request = LowerRequest {
        ast,
        syntax,
        mechanic,
        source: room.oracle_effect.clone(),
        face: 0,
        ability: ordinal,
    };
    vizier_content_text::compilation::lower_and_record(&mut compiler, request)
        .map_err(|error| error.error)?;
    Ok(input::AstNode {
        programs: start..abilities.len(),
        frames: 0..0,
        companion_of: None,
        prototype_inset: false,
    })
}

fn finish_dungeon(
    card: NormalizedCard,
    coverage: CardCoverage,
    ruleset: &Ruleset,
    abilities: Vec<crate::CompiledAbility>,
    tree: &impl serde::Serialize,
    nodes: Vec<input::AstNode>,
) -> Result<CompiledCard, Box<CardCoverage>> {
    let face = match input::AstFace::new(tree, nodes, Vec::new()) {
        Ok(binding) => binding,
        Err(error) => {
            let location = Some((0, card.faces[0].oracle_text.len()));
            return Err(refuse(coverage, location, None, error.to_string()));
        }
    };
    let compiled = finish::finish_card(
        card,
        abilities,
        vec![None],
        input::FrameInput::OracleGrammar {
            frames: Vec::new(),
            faces: vec![face],
        },
        coverage,
        ruleset,
    )?;
    finish_oracle_source(compiled)
}

fn effect(
    card: &NormalizedCard,
    room: &crate::source_dungeon::NormalizedDungeonRoom,
    reading: &mut impl FnMut(&export::SourceFace) -> Result<ir::Card, String>,
) -> Result<(ir::Card, lowering::Lowered), String> {
    // A room's instructions have the same grammar as a standalone spell
    // body. The diagram supplies the trigger and the timing for this body.
    let source = serde_json::json!({
        "oracle_id": card.oracle_id,
        "name": card.name,
        "layout": "normal",
        "type_line": "Sorcery",
        "oracle_text": room.oracle_effect,
    });
    let faces = export::scryfall(&[source])?;
    let [face] = faces.as_slice() else {
        return Err("Dungeon room needs one source body".into());
    };
    let parsed = reading(face)?;
    let [ability] = parsed.abilities.as_slice() else {
        return Err("Dungeon room needs one bound effect program".into());
    };
    let lowered = room_effect(card, room, ability)?;
    Ok((parsed, lowered))
}

fn room_effect(
    card: &NormalizedCard,
    room: &NormalizedDungeonRoom,
    ability: &ir::Ability,
) -> Result<lowering::Lowered, String> {
    let source = lowering::Source {
        text: &room.oracle_effect,
        name: &card.name,
        clause: Some(&room.oracle_effect),
        entry_choices: &[],
        label: None,
        has_unique_entry_number: false,
    };
    let mut lowered = lowering::ability(ability, false, None, None, source)
        .filter(|lowered| lowered.len() == 1)
        .ok_or_else(|| format!("Unsupported Oracle AST room effect: {}", room.label))?;
    let program = lowered.remove(0);
    if !compiler_dungeon::valid_room_effect(&program.0) {
        return Err("Room effects cannot contain spell costs or unsupported choices".into());
    }
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CatalogRulesTextPolicy, OracleGrammarCompiler, compile_catalog, default_ruleset};

    #[test]
    fn full_dungeon_ast_links_printed_exits_to_command_zone_triggers() {
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000d30",
            "name": "Generic Branching Dungeon",
            "layout": "normal",
            "type_line": "Dungeon",
            "oracle_text": "Entrance — Scry 1. (Leads to: Garden, Vault)\n\
                Garden — You gain 1 life. (Leads to: Hall)\n\
                Vault — Create a Treasure token. (Leads to: Hall)\n\
                Hall — Draw a card.",
        });
        let rules = default_ruleset().unwrap();
        let card = OracleGrammarCompiler::shared()
            .unwrap()
            .compile_json_line(&source.to_string(), &rules)
            .unwrap();
        assert_eq!(card.abilities.len(), 4);
        for (index, ability) in card.abilities.iter().enumerate() {
            let id = DungeonRoomId(u16::try_from(index + 1).unwrap());
            assert_eq!(
                ability.spec.trigger.as_ref().unwrap().event,
                crate::TriggerEventKind::DungeonRoomEntered(id)
            );
        }
        let linked = compile_catalog(
            &rules,
            vec![card],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        let dungeon = linked.catalog.dungeons.values().next().unwrap();
        assert_eq!(dungeon.entrance(), DungeonRoomId(1));
        assert_eq!(dungeon.bottom(), DungeonRoomId(4));
        assert_eq!(
            dungeon.room(DungeonRoomId(1)).unwrap().exits,
            [DungeonRoomId(2), DungeonRoomId(3)]
        );
        assert_eq!(
            dungeon.room(DungeonRoomId(3)).unwrap().exits,
            [DungeonRoomId(4)]
        );
    }
}
