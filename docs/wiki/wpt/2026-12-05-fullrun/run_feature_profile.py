#!/usr/bin/env python3
"""Print focused Servo WPT commands for a matched feature-off/on comparison."""
import argparse
from pathlib import Path
import shlex

CASES = {
    "anchor-syntax": (
        "layout_css_anchor_positioning_enabled",
        (
            "css/css-anchor-position/anchor-parse-valid.html",
            "css/css-anchor-position/anchor-size-parse-valid.html",
        ),
    ),
    "mathml-dom": (
        "mathml_core_enabled",
        ("mathml/relations/html5-tree/math-global-event-handlers.html",),
    ),
}

def command(binary, feature, enabled, out):
    pref, tests = CASES[feature]
    return [
        "python3", "tests/wpt/tests/wpt", "run", "--yes", "--headless",
        "--processes=1", "--test-type=testharness",
        "--binary", str(binary),
        f"--binary-arg=--pref={pref}={str(enabled).lower()}",
        "--log-wptreport", str(out),
        "servo", *tests,
    ]

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feature", choices=CASES)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    args = parser.parse_args()
    for state in (False, True):
        name = f"{args.feature}-{'on' if state else 'off'}.json"
        print(shlex.join(command(args.binary, args.feature, state, args.output_dir / name)))

if __name__ == "__main__":
    main()
