#!/usr/bin/env python3
"""Run authored Vizier .mtg/.check pairs on Cantrip."""

import argparse
from pathlib import Path
import sys
import tomllib

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "compliance" / "runner"))

from mtg_compliance.corpus import Corpus, CorpusError, Suite, _limits, _load_case
from mtg_compliance.executor import AdapterFailure, ExecutionConfig, run_suite


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--adapter", required=True, type=Path)
    parser.add_argument("--transport", choices=("batch", "single"), default="batch")
    parser.add_argument("--timeout", type=float, default=180)
    parser.add_argument("fixtures", nargs="+", type=Path)
    args = parser.parse_args()

    root = ROOT / "compliance"
    with (root / "corpus.conf").open("rb") as stream:
        manifest = tomllib.load(stream)
    limits = _limits(manifest)
    try:
        cases = {}
        for requested in args.fixtures:
            path = requested.resolve()
            if path.suffix != ".mtg":
                raise CorpusError(f"expected an .mtg fixture: {requested}")
            case = _load_case(root, path, limits, {})
            if case.case_id in cases:
                raise CorpusError(f"duplicate case ID: {case.case_id}")
            cases[case.case_id] = case
        suite = Suite("cross-engine", "portability", root, tuple(cases))
        corpus = Corpus(root, manifest, limits, cases, {suite.name: suite})
        config = ExecutionConfig((str(args.adapter.resolve()),), 1, args.transport, args.timeout)
        results = run_suite(corpus, suite, config)
    except (AdapterFailure, CorpusError, OSError, ValueError) as error:
        parser.exit(2, f"{error}\n")

    passed = failed = skipped = 0
    for result in results:
        if result.result_code == 3:
            skipped += 1
            print(f"SKIP {result.case_id}: {result.result_diagnostic}")
        elif result.passed:
            passed += 1
            print(f"PASS {result.case_id}")
        else:
            failed += 1
            print(f"FAIL {result.case_id}: {result.result_diagnostic}")
            for failure in result.failures:
                print(f"  {failure.message}")
    print(f"{passed} passed; {failed} failed; {skipped} unsupported")
    return 1 if failed else 0 if passed else 3


if __name__ == "__main__":
    raise SystemExit(main())
