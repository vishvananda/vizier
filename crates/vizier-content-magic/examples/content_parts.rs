//! Offline dual-output and native memory experiment. Match mode only reads the
//! descriptor, core, requested index shards and requested card fragments.
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::path::Path;
use vizier_content_magic::content_parts::{
    FragmentInput, MatchParts, ReleaseRoot, ShardInput, load_match_content, produce_release,
    reassemble_release,
};
use vizier_content_magic::{CardDefId, DefinitionCatalog, load_cardpack};
use vizier_core::Hash256;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let mode = args.next().ok_or(
        "usage: content_parts produce PACK DIRECTORY | full PACK | match DIRECTORY ORACLE_ID...",
    )?;
    let file = args.next().ok_or("missing input")?;
    match mode.as_str() {
        "produce" => produce(
            Path::new(&file),
            Path::new(&args.next().ok_or("missing directory")?),
        ),
        "full" => {
            let pack = load_cardpack(&std::fs::read(file)?)?;
            print_catalog(&pack.catalog, 0);
            Ok(())
        }
        "match" => load(Path::new(&file), args.collect()),
        _ => Err("unknown mode".into()),
    }
}
fn produce(file: &Path, directory: &Path) -> Result<(), Box<dyn Error>> {
    let bytes = std::fs::read(file)?;
    let pack = load_cardpack(&bytes)?;
    let release = produce_release(&pack)?;
    if reassemble_release(&release)? != bytes {
        return Err("whole artifact parity failed".into());
    }
    // Do not silently overwrite an earlier immutable experiment.
    std::fs::create_dir(directory)?;
    std::fs::create_dir(directory.join("shards"))?;
    std::fs::create_dir(directory.join("fragments"))?;
    std::fs::write(directory.join("release.root"), release.root.0.0)?;
    std::fs::write(directory.join("release.bin"), &release.descriptor)?;
    std::fs::write(directory.join("core.bin"), &release.core)?;
    std::fs::write(directory.join("evidence.bin"), &release.evidence)?;
    for (index, bytes) in release.shards.iter().enumerate() {
        std::fs::write(directory.join(format!("shards/{index:02x}.bin")), bytes)?;
    }
    let mut index = BTreeMap::new();
    for card in pack
        .catalog
        .cards
        .iter()
        .filter(|card| card.local_id.is_none())
    {
        std::fs::write(
            directory.join(format!("fragments/{}.bin", card.oracle_id)),
            &release.fragments[&card.id],
        )?;
        index.insert(card.oracle_id.clone(), card.id.index());
    }
    // This cold diagnostic map is only for constructing explicit root IDs; it
    // is not read by the match process and is not part of the runtime core.
    std::fs::write(
        directory.join("producer-index.json"),
        serde_json::to_vec(&index)?,
    )?;
    println!(
        "{}",
        serde_json::json!({"core_bytes":release.core.len(),"descriptor_bytes":release.descriptor.len(),"cards":release.fragments.len(),"whole_artifact_parity":true})
    );
    Ok(())
}
fn load(directory: &Path, oracles: Vec<String>) -> Result<(), Box<dyn Error>> {
    let root = std::fs::read(directory.join("release.root"))?;
    let root = ReleaseRoot(Hash256(
        root.try_into().map_err(|_| "invalid release root")?,
    ));
    let descriptor = std::fs::read(directory.join("release.bin"))?;
    let core = std::fs::read(directory.join("core.bin"))?;
    let mut shards = BTreeMap::new();
    let mut fragments = BTreeMap::new();
    for oracle in oracles {
        if vizier_content_magic::card_identity(&oracle, None).is_none() {
            return Err("expected Oracle UUID".into());
        }
        let prefix = u8::from_str_radix(&oracle[..2], 16)?;
        if let std::collections::btree_map::Entry::Vacant(entry) = shards.entry(prefix) {
            entry.insert(std::fs::read(
                directory.join(format!("shards/{prefix:02x}.bin")),
            )?);
        }
        fragments.insert(
            oracle.clone(),
            std::fs::read(directory.join(format!("fragments/{oracle}.bin")))?,
        );
    }
    // The setup's declared IDs are supplied separately, never inferred from
    // arbitrary loaded rows. The experiment takes these IDs in an environment
    // variable so match mode need not read the full producer index.
    let roots: BTreeSet<_> = std::env::var("VIZIER_EXPERIMENT_ROOTS")?
        .split(',')
        .filter(|value| !value.is_empty())
        .map(|value| value.parse::<u32>().map(CardDefId::from_index))
        .collect::<Result<_, _>>()?;
    let shard_inputs: Vec<_> = shards
        .iter()
        .map(|(&prefix, bytes)| ShardInput { prefix, bytes })
        .collect();
    let fragment_inputs: Vec<_> = fragments
        .iter()
        .map(|(oracle, bytes)| FragmentInput {
            oracle_id: oracle,
            bytes,
        })
        .collect();
    let loaded = load_match_content(MatchParts {
        release: root,
        descriptor: &descriptor,
        core: &core,
        roots: &roots,
        shards: &shard_inputs,
        fragments: &fragment_inputs,
    })?;
    let input_bytes = descriptor.len()
        + core.len()
        + shards.values().map(Vec::len).sum::<usize>()
        + fragments.values().map(Vec::len).sum::<usize>();
    print_catalog(loaded.catalog(), input_bytes);
    Ok(())
}
fn print_catalog(catalog: &DefinitionCatalog, input_bytes: usize) {
    println!(
        "{}",
        serde_json::json!({"cards":catalog.cards.len(),"faces":catalog.faces.len(),"abilities":catalog.abilities.len(),"programs":catalog.programs.len(),"costs":catalog.costs.len(),"tokens":catalog.tokens.len(),"components":catalog.components.len(),"printings":catalog.printings.len(),"input_bytes":input_bytes,"measurement":"native resident definition counts; process RSS is measured externally"})
    );
}
