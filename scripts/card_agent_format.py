"""Format only edited, granted Rust files using their Cargo editions."""

import json
from pathlib import Path
import subprocess

import card_agent_contract as contract
import card_agent_draft as draft


def edition_for(path, metadata):
    packages = [p for p in metadata["packages"] if p["source"] is None
                and path.is_relative_to(Path(p["manifest_path"]).parent)]
    if not packages:
        raise ValueError(f"edited Rust file has no local Cargo owner: {path}")
    package = max(packages, key=lambda p: len(Path(p["manifest_path"]).parts))
    target = next((t for t in package["targets"] if Path(t["src_path"]) == path), None)
    edition = (target or package)["edition"]
    if edition not in {"2015", "2018", "2021", "2024"}:
        raise ValueError(f"unsupported Cargo edition: {edition}")
    return edition


def format_changed(root, job, changed):
    if job["job_kind"] == "investigation":
        raise ValueError("read-only investigation cannot format files")
    grant = {"exact": job["allowed_paths"], "roots": job.get("allowed_roots", [])}
    ungranted = sorted(path for path in changed if not contract.grant_allows(grant, path))
    if ungranted:
        # Naming nothing made this unreadable. ice-cap-217f0534 ran `cargo fmt
        # --all`, which formats the whole workspace, and then every gates run
        # died at this preflight; the editor spent its last minutes grepping
        # this file to find out which of eighty-five edits it meant.
        raise ValueError(
            "format cannot modify paths outside the job grant: "
            + ", ".join(ungranted[:8])
            + (f" and {len(ungranted) - 8} more" if len(ungranted) > 8 else "")
            + ". Revert them; a workspace-wide `cargo fmt --all` edits ungranted files."
        )
    limit = job.get("path_grant", {}).get("max_changed_files", len(grant["exact"]))
    if len(changed) > limit:
        raise ValueError(f"format exceeds the changed-path limit: {len(changed)} of {limit}")
    paths = [draft.safe_file(root, p) for p in changed if p.endswith(".rs")]
    paths = [p for p in paths if p.exists()]
    if not paths:
        return 0
    metadata = json.loads(subprocess.run(
        ("cargo", "metadata", "--offline", "--locked", "--no-deps", "--format-version", "1"),
        cwd=root, check=True, capture_output=True, text=True, timeout=30,
    ).stdout)
    formatted = []
    for path in paths:
        original = draft.read_bounded(path, draft.MAX_FILE_BYTES)
        # Stdin mode formats one source only; it never follows `mod` into
        # ungranted files. The file's directory preserves config discovery.
        result = subprocess.run(
            ("rustfmt", "--edition", edition_for(path, metadata), "--emit", "stdout"),
            cwd=path.parent, input=original, capture_output=True, timeout=15,
        )
        if result.returncode:
            raise ValueError("Rust format preflight failed: " + result.stderr.decode(errors="replace")[-4000:])
        if len(result.stdout) > draft.MAX_FILE_BYTES:
            raise ValueError("formatted Rust source exceeds file limit")
        formatted.append((path, original, result.stdout))
    # Parse all files before writing any. A formatter failure spends no
    # candidate check and cannot leave half of the edited files formatted.
    for path, original, output in formatted:
        if path.read_bytes() != original:
            raise ValueError("Rust source changed during format preflight")
    for path, original, output in formatted:
        if output != original:
            path.write_bytes(output)
    return len(formatted)
