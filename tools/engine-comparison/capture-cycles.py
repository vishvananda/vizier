#!/usr/bin/env python3
"""Capture hardware cycle-weighted stacks from a preserved engine-profile binary."""
import argparse
from datetime import datetime, timezone
import gzip
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import xml.etree.ElementTree as ET

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--revision", required=True)
    parser.add_argument("--mode", choices=["search", "production", "cantrip"], default="search")
    parser.add_argument("--deck-size", type=int, default=60)
    parser.add_argument("--seconds", type=int, default=10)
    parser.add_argument("--startup-grace", type=int, default=25,
                        help="Extra target lifetime for Instruments startup under load")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    assert args.seconds > 0
    assert args.startup_grace >= 25
    binary = args.binary.resolve()
    destination = args.output.resolve()
    destination.mkdir(parents=True, exist_ok=True)
    # Raw Instruments archives contain the process environment. Always retain
    # them under ignored target/, even when sanitized evidence goes in the repo.
    archive_root = ROOT / "target" / "engine-comparison" / "cycle-traces"
    archive_root.mkdir(parents=True, exist_ok=True)
    archive = Path(tempfile.mkdtemp(prefix=args.mode + "-", dir=archive_root))
    process = subprocess.Popen([str(binary), args.mode, str(args.seconds + args.startup_grace), str(args.deck_size)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, cwd=ROOT)
    try:
        ready = process.stdout.readline().strip()
        if not ready.startswith("READY "):
            raise RuntimeError((ready, process.communicate()))
        print(ready, flush=True)
        trace = archive / (args.mode + ".trace")
        with (destination / "record.log").open("w") as log:
            subprocess.run(["xcrun", "xctrace", "record", "--template", "CPU Profiler", "--attach", str(process.pid), "--time-limit", str(args.seconds) + "s", "--output", str(trace), "--no-prompt"], stdout=log, stderr=subprocess.STDOUT, check=True)
        stdout, stderr = process.communicate(timeout=args.startup_grace + 15)
        assert process.returncode == 0, stderr
        toc = subprocess.check_output(["xcrun", "xctrace", "export", "--input", str(trace), "--toc"], text=True)
        tree = ET.fromstring(toc)
        assert any(table.get("schema") == "cpu-profile" for table in tree.findall(".//data/table")), "No hardware cycle profile in the trace"
        # Raw Instruments traces include the process environment. Keep them in
        # ignored output directories; published evidence uses this sanitized TOC.
        for target in tree.findall(".//target"):
            for environment in target.findall("environment"):
                target.remove(environment)
        (destination / "toc-sanitized.xml").write_text(ET.tostring(tree, encoding="unicode"))
        data = subprocess.check_output(["xcrun", "xctrace", "export", "--input", str(trace), "--xpath", '/trace-toc/run[@number="1"]/data/table[@schema="cpu-profile"]'])
        export = destination / "cpu-profile.xml.gz"
        export.write_bytes(gzip.compress(data, mtime=0))
        spec = importlib.util.spec_from_file_location("cycles", HERE / "summarize-cycles.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        summary = module.summarize(export)
        summary["metadata"] = {
            "completed_utc": datetime.now(timezone.utc).isoformat(),
            "runtime_revision": args.revision, "binary": str(binary),
            "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
            "deck_size": args.deck_size, "mode": args.mode,
            "loop_output": stdout.strip(), "sample_seconds": args.seconds,
            "startup_grace_seconds": args.startup_grace,
        }
        (destination / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(json.dumps(summary["inclusive_categories"], indent=2))
    finally:
        if process.poll() is None:
            process.terminate()
            process.wait(timeout=10)


if __name__ == "__main__":
    main()
