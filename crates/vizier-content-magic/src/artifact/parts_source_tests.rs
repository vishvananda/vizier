//! The path loader gives the same cards from an artifact and from a release
//! directory, and refuses a directory that is not whole.

use std::path::{Path, PathBuf};

use super::*;

pub(super) const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
pub(super) const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
pub(super) const WARDEN: &str = "f3fad295-1af2-4ecc-8546-b121ad6be27b";
pub(super) const NOT_RELEASED: &str = "ffffffff-0000-4000-8000-00000000dead";

fn slice() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/cardpacks/vertical-slice.vzc")
}

/// The release directory of the vertical slice, in a folder of one test.
pub(super) struct Directory(pub(super) PathBuf);

impl Directory {
    pub(super) fn new(test: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("vizier-pack-source-{test}-{}", std::process::id()));
        let release = produce_release(&load_pack(&slice()).unwrap()).unwrap();
        write_release_directory(&release, &path).unwrap();
        Self(path)
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        // A failed test leaves no folder for the next run to read.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn both_forms_hold_the_same_pack() {
    let directory = Directory::new("whole");
    let (artifact, artifact_reports) = load_pack_with_reports(&slice()).unwrap().into_parts();
    let (release, release_reports) = load_pack_with_reports(&directory.0).unwrap().into_parts();
    assert_eq!(release.catalog, artifact.catalog);
    assert_eq!(release.ruleset, artifact.ruleset);
    assert_eq!(release.coverage, artifact.coverage);
    assert_eq!(release.manifest, artifact.manifest);
    // A release that fits in one artifact keeps the identity of that artifact.
    assert_eq!(release.artifact_hash, artifact.artifact_hash);
    assert_eq!(release_reports, artifact_reports);
    assert_eq!(pack_identity(&slice()), Ok(artifact.artifact_hash));
    assert_ne!(pack_identity(&directory.0), Ok(artifact.artifact_hash));
}

#[test]
fn both_forms_hold_the_same_named_cards() {
    let directory = Directory::new("named");
    let artifact = load_pack_cards(&slice(), &[MOUNTAIN, BOLT, WARDEN]).unwrap();
    let release = load_pack_cards(&directory.0, &[WARDEN, BOLT, MOUNTAIN, BOLT]).unwrap();
    assert_eq!(release.catalog(), artifact.catalog());
    assert_eq!(release.ruleset(), artifact.ruleset());
    assert_eq!(release.reports(), artifact.reports());
    assert_eq!(release.roots(), artifact.roots());
    assert_eq!(release.release_flags(), artifact.release_flags());
    assert_eq!(artifact.roots().len(), 3);
    let whole = load_pack(&slice()).unwrap();
    assert!(artifact.catalog().cards.len() < whole.catalog.cards.len());
    // Only the content identity names the form.
    assert_ne!(release.release_root(), artifact.release_root());
    assert_ne!(release.closure_hash(), artifact.closure_hash());
}

#[test]
fn a_card_that_is_not_in_the_release_is_refused() {
    let directory = Directory::new("unknown");
    for path in [slice(), directory.0.clone()] {
        for unknown in [NOT_RELEASED, "Lightning Bolt"] {
            assert_eq!(
                load_pack_cards(&path, &[BOLT, unknown]).map(|_| ()),
                Err(PartsError::UnknownCard(unknown.to_owned()))
            );
        }
    }
}

#[test]
fn a_changed_or_missing_shard_is_refused() {
    let directory = Directory::new("shard");
    let shard = directory.0.join(format!("shards/{}.bin", &BOLT[..2]));
    let mut bytes = std::fs::read(&shard).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    std::fs::write(&shard, bytes).unwrap();
    assert_eq!(
        load_pack(&directory.0).map(|_| ()),
        Err(PartsError::HashMismatch)
    );
    assert_eq!(
        load_pack_cards(&directory.0, &[BOLT]).map(|_| ()),
        Err(PartsError::HashMismatch)
    );
    // A match reads only the shard files of its own cards.
    load_pack_cards(&directory.0, &[MOUNTAIN]).unwrap();
    std::fs::remove_file(&shard).unwrap();
    let missing = Err(PartsError::Io(std::io::ErrorKind::NotFound));
    assert_eq!(load_pack(&directory.0).map(|_| ()), missing);
    assert_eq!(load_pack_cards(&directory.0, &[BOLT]).map(|_| ()), missing);
}
