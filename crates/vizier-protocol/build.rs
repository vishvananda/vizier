use std::env;
use std::error::Error;
use std::fmt;
use std::fs;
use std::io;
use std::path::PathBuf;

#[path = "build_card_fields.rs"]
mod card_fields;

#[derive(Debug)]
enum BuildError {
    MissingManifestDirectory,
    MissingOutputDirectory,
    Proto(protox::Error),
    Io(io::Error),
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingManifestDirectory => {
                formatter.write_str("Cargo did not provide CARGO_MANIFEST_DIR")
            }
            Self::MissingOutputDirectory => formatter.write_str("Cargo did not provide OUT_DIR"),
            Self::Proto(error) => write!(formatter, "Protobuf compilation failed: {error}"),
            Self::Io(error) => write!(formatter, "Protobuf artifact generation failed: {error}"),
        }
    }
}

impl Error for BuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Proto(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::MissingManifestDirectory | Self::MissingOutputDirectory => None,
        }
    }
}

impl From<protox::Error> for BuildError {
    fn from(error: protox::Error) -> Self {
        Self::Proto(error)
    }
}

impl From<io::Error> for BuildError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

fn main() -> Result<(), BuildError> {
    let manifest_dir = PathBuf::from(
        env::var_os("CARGO_MANIFEST_DIR").ok_or(BuildError::MissingManifestDirectory)?,
    );
    let proto_dir = manifest_dir.join("../../proto");
    let reflection = env::var_os("CARGO_FEATURE_REFLECTION").is_some();
    let private_schema = env::var_os("CARGO_FEATURE_PRIVATE_SCHEMA").is_some();
    let mut files = vec![
        proto_dir.join("vizier/analysis/v8/action.proto"),
        proto_dir.join("vizier/analysis/v1/observation.proto"),
        proto_dir.join("vizier/analysis/v2/combat.proto"),
        proto_dir.join("vizier/analysis/v3/simulation.proto"),
        proto_dir.join("vizier/analysis/v4/simulation.proto"),
        proto_dir.join("vizier/analysis/v5/simulation.proto"),
        proto_dir.join("vizier/analysis/v6/simulation.proto"),
        proto_dir.join("vizier/analysis/v7/simulation.proto"),
        proto_dir.join("vizier/analysis/v8/simulation.proto"),
        proto_dir.join("vizier/core/v1/core.proto"),
        proto_dir.join("vizier/mtg/v2/semantic.proto"),
        proto_dir.join("vizier/mtg/v2/state.proto"),
        proto_dir.join("vizier/mtg/v2/event.proto"),
        proto_dir.join("vizier/mtg/v2/boundary.proto"),
        proto_dir.join("vizier/protocol/v1/protocol.proto"),
        proto_dir.join("vizier/recipient/v1/checkpoint.proto"),
        proto_dir.join("vizier/recipient/v1/player_view.proto"),
        proto_dir.join("vizier/recipient/v1/knowledge.proto"),
        proto_dir.join("vizier/recipient/v1/history.proto"),
        proto_dir.join("vizier/recipient/v1/graph.proto"),
        proto_dir.join("vizier/recipient/v1/search.proto"),
    ];
    if private_schema {
        files.push(proto_dir.join("vizier/mtg/v2/private.proto"));
    }
    if reflection {
        files.extend([
            proto_dir.join("vizier/test/v1/scenario.proto"),
            proto_dir.join("vizier/test/compliance/v1/compliance.proto"),
        ]);
    }

    // Watched paths are named relative to the package, the form Cargo itself stores.
    // An absolute path pins the recorded output to this checkout's location, so a
    // copied or snapshotted target directory would rerun every dependent crate.
    for file in &files {
        let watched = file.strip_prefix(&manifest_dir).unwrap_or(file);
        println!("cargo:rerun-if-changed={}", watched.display());
    }

    let mut compiler = protox::Compiler::new([&proto_dir])?;
    compiler
        .include_imports(true)
        .include_source_info(reflection)
        .open_files(&files)?;

    let descriptor_bytes = reflection.then(|| compiler.encode_file_descriptor_set());
    let descriptor_set = compiler.file_descriptor_set();
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or(BuildError::MissingOutputDirectory)?);
    println!("cargo:rerun-if-changed=build_card_fields.rs");
    fs::write(
        out_dir.join("view_card_fields.rs"),
        card_fields::table(&descriptor_set),
    )?;
    if let Some(descriptor_bytes) = descriptor_bytes {
        fs::write(out_dir.join("vizier_descriptor.bin"), descriptor_bytes)?;
    }

    let mut prost = prost_build::Config::new();
    prost.include_file("vizier.rs");
    prost.type_attribute(".vizier.mtg.v2.VisiblePermanentDetail",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent projected facts are not mutually exclusive states")]"#);
    prost.type_attribute(".vizier.mtg.v2.ManaPaymentRequest",
        r#"#[expect(clippy::struct_excessive_bools, reason = "several payment options can be available at the same time")]"#);
    prost.type_attribute(".vizier.mtg.v2.HistoryMove",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent facts of one zone change are not mutually exclusive states")]"#);
    prost.type_attribute(".vizier.mtg.private.v2.EvaluationObjectSelection",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent facts of one selection are not mutually exclusive states")]"#);
    for choices in [
        ".vizier.mtg.v2.StackChoices",
        ".vizier.recipient.v1.Choices",
    ] {
        prost.message_attribute(choices,
            r#"#[expect(clippy::struct_excessive_bools, reason = "independent choices of one casting are not mutually exclusive states")]"#);
    }
    prost.compile_fds(descriptor_set)?;

    Ok(())
}
