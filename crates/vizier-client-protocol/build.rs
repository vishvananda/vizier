use std::env;
use std::error::Error;
use std::fmt;
use std::io;
use std::path::PathBuf;

#[derive(Debug)]
enum BuildError {
    MissingManifestDirectory,
    Proto(protox::Error),
    Io(io::Error),
}

impl fmt::Display for BuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingManifestDirectory => {
                formatter.write_str("Cargo did not provide CARGO_MANIFEST_DIR")
            }
            Self::Proto(error) => write!(formatter, "Protobuf compilation failed: {error}"),
            Self::Io(error) => write!(formatter, "Protobuf code generation failed: {error}"),
        }
    }
}

impl Error for BuildError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Proto(error) => Some(error),
            Self::Io(error) => Some(error),
            Self::MissingManifestDirectory => None,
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
    // OUT_DIR includes a host-dependent package hash. A stable generated path
    // keeps those source locations from making the checked-in Wasm host-specific.
    let generated_dir = manifest_dir.join("../../target/generated/vizier-client-protocol");
    let files = [
        proto_dir.join("vizier/analysis/v8/action.proto"),
        proto_dir.join("vizier/core/v1/core.proto"),
        proto_dir.join("vizier/mtg/v2/semantic.proto"),
        proto_dir.join("vizier/mtg/v2/boundary.proto"),
        proto_dir.join("vizier/protocol/v1/protocol.proto"),
        proto_dir.join("vizier/recipient/v1/player_view.proto"),
        proto_dir.join("vizier/recipient/v1/checkpoint.proto"),
        proto_dir.join("vizier/recipient/v1/knowledge.proto"),
        proto_dir.join("vizier/recipient/v1/history.proto"),
    ];

    // Watched paths are named relative to the package, the form Cargo itself stores.
    // An absolute path pins the recorded output to this checkout's location, so a
    // copied or snapshotted target directory would rerun every dependent crate.
    for file in &files {
        let watched = file.strip_prefix(&manifest_dir).unwrap_or(file);
        println!("cargo:rerun-if-changed={}", watched.display());
    }

    let mut compiler = protox::Compiler::new([&proto_dir])?;
    compiler.include_imports(true).open_files(&files)?;

    let mut prost = prost_build::Config::new();
    std::fs::create_dir_all(&generated_dir)?;
    prost.out_dir(&generated_dir);
    prost.include_file("vizier.rs");
    prost.type_attribute(".vizier.mtg.v2.VisiblePermanentDetail",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent projected facts are not mutually exclusive states")]"#);
    prost.type_attribute(".vizier.mtg.v2.ManaPaymentRequest",
        r#"#[expect(clippy::struct_excessive_bools, reason = "several payment options can be available at the same time")]"#);
    prost.type_attribute(".vizier.mtg.v2.HistoryMove",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent facts of one zone change are not mutually exclusive states")]"#);
    prost.message_attribute(".vizier.mtg.v2.StackChoices",
        r#"#[expect(clippy::struct_excessive_bools, reason = "independent choices of one casting are not mutually exclusive states")]"#);
    prost.compile_fds(compiler.file_descriptor_set())?;
    println!(
        "cargo:rustc-env=VIZIER_CLIENT_PROTOCOL_GENERATED=../../../target/generated/vizier-client-protocol"
    );
    Ok(())
}
