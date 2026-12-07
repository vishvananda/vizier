//! Cantrip's version-5 catalog and the bounded ordinary-cost default.
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use cantrip_engine::{CardId, card, cards};
use vizier_compliance::{ComplianceError, ElaborationCatalog, is_published_oracle_id};
use vizier_core::CheckedI64;
use vizier_magic::state::{Color, ManaRequirement, VariableId};
use vizier_protocol::vizier::test::compliance::v1 as proto;

const NAMES: &str = include_str!("../../../compliance/catalog/oracle-names.tsv");
const RELEASE: &str = "# oracle_release = oracle-2026-08-22";
const DIGEST: &str =
    "# oracle_sha256 = efc6edf7af27e1443e3ede8b8e1e6f23ebd04e6fd7eeff3b670b85238b992c92";

struct Names {
    by_id: BTreeMap<&'static str, &'static str>,
    by_name: BTreeMap<String, BTreeSet<&'static str>>,
}

fn names() -> Result<&'static Names, ComplianceError> {
    static NAMES_INDEX: OnceLock<Result<Names, String>> = OnceLock::new();
    NAMES_INDEX
        .get_or_init(|| {
            let mut lines = NAMES.lines();
            if lines.next() != Some(RELEASE) || lines.next() != Some(DIGEST) {
                return Err("Oracle names index does not match the pinned release".to_owned());
            }
            let mut index = Names {
                by_id: BTreeMap::new(),
                by_name: BTreeMap::new(),
            };
            for line in lines {
                let (name, id) = line
                    .split_once('\t')
                    .ok_or("malformed Oracle names index")?;
                if name.is_empty()
                    || !is_published_oracle_id(id)
                    || index.by_id.insert(id, name).is_some()
                {
                    return Err("invalid or duplicate identity in Oracle names index".to_owned());
                }
                index
                    .by_name
                    .entry(name.to_ascii_lowercase())
                    .or_default()
                    .insert(id);
            }
            Ok(index)
        })
        .as_ref()
        .map_err(|error| ComplianceError::fault(error.clone()))
}

fn unique_card(name: &str) -> Result<CardId, ComplianceError> {
    static PRINTED: OnceLock<Result<BTreeMap<String, Vec<CardId>>, String>> = OnceLock::new();
    let index = PRINTED
        .get_or_init(|| {
            let mut found = BTreeMap::<String, Vec<CardId>>::new();
            for (index, definition) in cards().cards.iter().enumerate() {
                if definition.oracle {
                    let index =
                        u16::try_from(index).map_err(|_| "Cantrip card table exceeds ID range")?;
                    found
                        .entry(definition.name.to_ascii_lowercase())
                        .or_default()
                        .push(CardId(index));
                }
            }
            Ok(found)
        })
        .as_ref()
        .map_err(|error| ComplianceError::fault(error.clone()))?;
    match index.get(&name.to_ascii_lowercase()).map(Vec::as_slice) {
        Some([id]) if card(name) == Some(*id) => Ok(*id),
        _ => Err(ComplianceError::unsupported(format!(
            "Cantrip does not have exactly one printed card named {name:?}"
        ))),
    }
}

fn name_for_id(id: &str) -> Result<&'static str, ComplianceError> {
    if !is_published_oracle_id(id) {
        return Err(ComplianceError::invalid(format!(
            "unknown Oracle ID {id:?}"
        )));
    }
    let index = names()?;
    let name = *index.by_id.get(id).ok_or_else(|| {
        ComplianceError::fault(format!("published Oracle ID {id} has no name index entry"))
    })?;
    if index
        .by_name
        .get(&name.to_ascii_lowercase())
        .is_none_or(|ids| ids.len() != 1)
    {
        return Err(ComplianceError::unsupported(format!(
            "Cantrip cannot distinguish the published cards named {name:?}"
        )));
    }
    unique_card(name)?;
    Ok(name)
}

pub(super) fn resolve_ids(input: &mut proto::ComplianceInput) -> Result<(), ComplianceError> {
    fn resolve(reference: &mut proto::DefinitionRef) -> Result<(), ComplianceError> {
        let Some(proto::definition_ref::Kind::OracleId(id)) = &reference.kind else {
            return Err(ComplianceError::invalid(
                "version 5 card reference lacks an Oracle ID",
            ));
        };
        reference.kind = Some(proto::definition_ref::Kind::OracleName(
            name_for_id(id)?.to_owned(),
        ));
        Ok(())
    }
    if let Some(state) = &mut input.state {
        for object in &mut state.objects {
            resolve(
                object
                    .definition
                    .as_mut()
                    .ok_or_else(|| ComplianceError::invalid("object has no definition"))?,
            )?;
        }
    }
    for action in &mut input.actions {
        if let Some(proto::action::Kind::Cast(cast)) = &mut action.kind
            && let Some(proto::object_source_ref::Kind::Definition(reference)) =
                cast.source.as_mut().and_then(|source| source.kind.as_mut())
        {
            resolve(reference)?;
        }
    }
    Ok(())
}

pub(super) struct CantripCatalog;
impl ElaborationCatalog for CantripCatalog {
    fn validate_definition(
        &self,
        definition: &proto::DefinitionRef,
        _local_names: &BTreeMap<String, String>,
    ) -> Result<(), ComplianceError> {
        let Some(proto::definition_ref::Kind::OracleName(name)) = &definition.kind else {
            return Err(ComplianceError::invalid(
                "Cantrip fixture requires a resolved printed card name",
            ));
        };
        unique_card(name).map(|_| ())
    }

    fn ordinary_mana_cost(
        &self,
        definition: &proto::DefinitionRef,
        _local_names: &BTreeMap<String, String>,
        back: bool,
        variables: &BTreeMap<VariableId, CheckedI64>,
    ) -> Result<Vec<ManaRequirement>, ComplianceError> {
        let Some(proto::definition_ref::Kind::OracleName(name)) = &definition.kind else {
            return Err(ComplianceError::invalid(
                "Cantrip fixture requires a resolved printed card name",
            ));
        };
        let definition = cards().get(unique_card(name)?);
        let cost = definition.cost;
        // The pinned snapshot has no {0} adjacent to a colored or colorless
        // symbol. Homogeneous symbols therefore preserve native source indices.
        let unsupported_shape = back
            || !variables.is_empty()
            || !definition.has_cost
            || definition.back.is_some()
            || definition.split.is_some()
            || definition.adventure.is_some()
            || definition.omen.is_some()
            || definition.bestow.is_some()
            || definition.prepare.is_some()
            || definition.meld.is_some()
            || definition.prototype.is_some()
            || cost.generic != 0
            || cost.snow != 0
            || cost.x != 0
            || !cost.x_mana.is_any()
            || cost.not_x != 0
            || cost.hybrid.iter().any(Option::is_some)
            || cost.twobrid.iter().any(|amount| *amount != 0)
            || cost.phyrexian.iter().any(|amount| *amount != 0);
        let nonzero = cost
            .symbols
            .iter()
            .enumerate()
            .filter(|(_, count)| **count != 0)
            .collect::<Vec<_>>();
        if unsupported_shape || nonzero.len() != 1 || *nonzero[0].1 > 512 {
            return Err(ComplianceError::unsupported(
                "Cantrip cannot reproduce inferred mana for this cost; supply explicit mana",
            ));
        }
        let (index, count) = nonzero[0];
        let requirement = match index {
            0 => ManaRequirement::Colored(Color::White, 1_i64.into()),
            1 => ManaRequirement::Colored(Color::Blue, 1_i64.into()),
            2 => ManaRequirement::Colored(Color::Black, 1_i64.into()),
            3 => ManaRequirement::Colored(Color::Red, 1_i64.into()),
            4 => ManaRequirement::Colored(Color::Green, 1_i64.into()),
            5 => ManaRequirement::Colorless(1_i64.into()),
            _ => {
                return Err(ComplianceError::fault(
                    "unexpected Cantrip mana symbol index",
                ));
            }
        };
        Ok(vec![requirement; *count as usize])
    }

    fn overlay_hash(&self) -> Option<Vec<u8>> {
        // Cantrip uses its own registry rather than a Vizier fixture overlay.
        None
    }
}
