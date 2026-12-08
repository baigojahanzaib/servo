#!/usr/bin/env python3
"""Print matched, metadata-free Servo WPT feature-off/on commands."""
import argparse
import os
from pathlib import Path
import shlex
import sys

# A None test type means the runner's normal complete set, including reftests.
CASES = {
    "anchor-syntax": (
        "layout_css_anchor_positioning_enabled", "testharness",
        ("css/css-anchor-position/anchor-parse-valid.html",
         "css/css-anchor-position/anchor-size-parse-valid.html"),
    ),
    "mathml-dom": (
        "mathml_core_enabled", "testharness",
        ("mathml/relations/html5-tree/math-global-event-handlers.html",),
    ),
    "anchor-all": (
        "layout_css_anchor_positioning_enabled", None,
        ("css/css-anchor-position/",),
    ),
    "mathml-all": ("mathml_core_enabled", None, ("mathml/",)),
    "service-workers-all": ("dom_serviceworker_enabled", None, ("service-workers/",)),
    "sanitizer-all": ("dom_sanitizer_enabled", None, ("sanitizer-api/",)),
}


def command(binary, feature, enabled, out, metadata, manifest, python, list_tests=False):
    pref, test_type, tests = CASES[feature]
    args = [
        str(python), "tests/wpt/tests/wpt", "run", "--yes", "--headless",
        "--processes=1", "--binary", str(binary),
        "--tests", "tests/wpt/tests", "--metadata", str(metadata),
        "--manifest", str(manifest), "--no-manifest-update", "--no-manifest-download",
        f"--binary-arg=--pref={pref}={str(enabled).lower()}",
    ]
    if test_type:
        args.append(f"--test-types={test_type}")
    if list_tests:
        args.append("--list-tests")
    else:
        args += ["--log-wptreport", str(out)]
    return args + ["servo", *tests]


def quote_command(args, shell):
    if shell == "powershell":
        return "& " + " ".join("'" + arg.replace("'", "''") + "'" for arg in args)
    return shlex.join(args)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("feature", choices=CASES)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--output-dir", required=True, type=Path)
    parser.add_argument("--metadata-dir", required=True, type=Path,
                        help="Existing empty directory, never Servo's checked-in expectation metadata")
    parser.add_argument("--manifest", required=True, type=Path,
                        help="Existing WPT manifest pinned to the test checkout")
    parser.add_argument("--python", default=sys.executable)
    parser.add_argument("--shell", choices=("posix", "powershell"),
                        default="powershell" if os.name == "nt" else "posix")
    parser.add_argument("--list-tests", action="store_true")
    args = parser.parse_args(argv)
    if not args.binary.is_file():
        parser.error("--binary must identify an existing build")
    if not args.output_dir.is_dir():
        parser.error("--output-dir must already exist")
    if not args.metadata_dir.is_dir() or any(args.metadata_dir.iterdir()):
        parser.error("--metadata-dir must be a dedicated, empty existing directory")
    if not args.manifest.is_file():
        parser.error("--manifest must be an existing pinned manifest")
    pairs = []
    for state in (False, True):
        name = f"{args.feature}-{'on' if state else 'off'}.json"
        out = args.output_dir / name
        if not args.list_tests and out.exists():
            parser.error(f"report already exists: {out}; use a fresh output directory")
        pairs.append(command(args.binary.resolve(), args.feature, state, out.resolve(),
                             args.metadata_dir.resolve(), args.manifest.resolve(),
                             args.python, args.list_tests))
    for cmd in pairs:
        print(quote_command(cmd, args.shell))


if __name__ == "__main__":
    main()
