//! MTCB 2 framing. The caller supplies capabilities and executes each payload.

use std::fmt;
use std::io::{self, BufRead, Read, Write};

pub const MAXIMUM_HEADER_BYTES: usize = 4096;
pub const MAXIMUM_INPUT_BYTES: usize = crate::syntax::MAXIMUM_INPUT_BYTES;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterResult {
    pub code: u8,
    pub output: Vec<u8>,
}

#[derive(Debug)]
pub enum BatchError {
    Invalid(&'static str),
    HeaderEncoding(std::str::Utf8Error),
    Io {
        operation: &'static str,
        source: io::Error,
    },
}

impl fmt::Display for BatchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => formatter.write_str(message),
            Self::HeaderEncoding(error) => write!(formatter, "batch header is not ASCII: {error}"),
            Self::Io { operation, .. } => formatter.write_str(operation),
        }
    }
}

impl std::error::Error for BatchError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Invalid(_) => None,
            Self::HeaderEncoding(error) => Some(error),
            Self::Io { source, .. } => Some(source),
        }
    }
}

/// Serve a batch session with one caller-owned execution/cache context. Result
/// codes are game-adapter outcomes; a refused case does not terminate framing.
///
/// # Errors
/// Rejects malformed/oversized/truncated input frames and transport I/O failures.
pub fn run_batch<R: BufRead, W: Write>(
    reader: &mut R,
    writer: &mut W,
    metadata: &[u8],
    execute: impl FnMut(&[u8]) -> AdapterResult,
) -> Result<(), BatchError> {
    run_batch_with_envelope::<R, W, 0>(reader, writer, metadata, execute)
}

/// Reserve bounded framing space for an explicitly negotiated request envelope.
/// The caller must validate the envelope and enforce the original source limit
/// after removing it. Ordinary MTCB sessions reserve no additional bytes.
/// # Errors
/// Rejects malformed/oversized/truncated frames and transport I/O failures.
pub fn run_batch_with_envelope<R: BufRead, W: Write, const ENVELOPE_BYTES: usize>(
    reader: &mut R,
    writer: &mut W,
    metadata: &[u8],
    mut execute: impl FnMut(&[u8]) -> AdapterResult,
) -> Result<(), BatchError> {
    let maximum = MAXIMUM_INPUT_BYTES
        .checked_add(ENVELOPE_BYTES)
        .ok_or(BatchError::Invalid(
            "request envelope exceeds address space",
        ))?;
    let hello = read_optional_line(reader)?
        .ok_or(BatchError::Invalid("unexpected EOF before batch header"))?;
    if hello != b"MTCB 2" {
        return Err(BatchError::Invalid("expected MTCB 2 batch hello"));
    }
    write_frame_header(writer, format_args!("READY 2 {}", metadata.len()))?;
    write_payload(writer, metadata)?;
    loop {
        let Some(header) = read_optional_line(reader)? else {
            return Ok(());
        };
        let fields = std::str::from_utf8(&header)
            .map_err(BatchError::HeaderEncoding)?
            .split(' ')
            .collect::<Vec<_>>();
        if fields.len() != 3 || fields[0] != "CASE" {
            return Err(BatchError::Invalid("expected CASE batch frame"));
        }
        let request_id = fields[1]
            .parse::<u64>()
            .map_err(|_| BatchError::Invalid("CASE request ID is not unsigned decimal"))?;
        let length = fields[2]
            .parse::<usize>()
            .map_err(|_| BatchError::Invalid("CASE length is not unsigned decimal"))?;
        if length > maximum {
            return Err(BatchError::Invalid("CASE payload exceeds the byte limit"));
        }
        let payload = read_payload(reader, length)?;
        let result = execute(&payload);
        write_frame_header(
            writer,
            format_args!(
                "RESULT {request_id} {} {}",
                result.code,
                result.output.len()
            ),
        )?;
        write_payload(writer, &result.output)?;
    }
}

fn read_optional_line<R: BufRead>(reader: &mut R) -> Result<Option<Vec<u8>>, BatchError> {
    let mut line = Vec::new();
    // Bound allocation before reading, including an unterminated hostile line.
    let count = reader
        .take((MAXIMUM_HEADER_BYTES + 1) as u64)
        .read_until(b'\n', &mut line)
        .map_err(|source| BatchError::Io {
            operation: "read batch header",
            source,
        })?;
    if count == 0 {
        return Ok(None);
    }
    if line.len() > MAXIMUM_HEADER_BYTES || line.last() != Some(&b'\n') {
        return Err(BatchError::Invalid("batch header is too long or truncated"));
    }
    line.pop();
    Ok(Some(line))
}

fn read_payload<R: Read>(reader: &mut R, length: usize) -> Result<Vec<u8>, BatchError> {
    let mut payload = vec![0_u8; length];
    reader
        .read_exact(&mut payload)
        .map_err(|source| BatchError::Io {
            operation: "read batch payload",
            source,
        })?;
    let mut trailer = [0_u8; 1];
    reader
        .read_exact(&mut trailer)
        .map_err(|source| BatchError::Io {
            operation: "read batch payload trailer",
            source,
        })?;
    if trailer != *b"\n" {
        return Err(BatchError::Invalid("batch payload lacks its trailing LF"));
    }
    Ok(payload)
}

fn write_frame_header<W: Write>(
    writer: &mut W,
    header: fmt::Arguments<'_>,
) -> Result<(), BatchError> {
    writer
        .write_fmt(header)
        .and_then(|()| writer.write_all(b"\n"))
        .map_err(|source| BatchError::Io {
            operation: "write batch frame header",
            source,
        })
}

fn write_payload<W: Write>(writer: &mut W, payload: &[u8]) -> Result<(), BatchError> {
    writer
        .write_all(payload)
        .and_then(|()| writer.write_all(b"\n"))
        .and_then(|()| writer.flush())
        .map_err(|source| BatchError::Io {
            operation: "write batch frame payload",
            source,
        })
}

#[cfg(test)]
#[path = "batch_tests.rs"]
mod tests;
