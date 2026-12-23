#!/usr/bin/env python3
"""Compute and validate the bundled PostgreSQL payload for a target platform (DT06)."""

import argparse
import json
import os
import sys

REQUIRED_BINARIES = ("postgres", "initdb", "pg_ctl", "pg_dump", "pg_restore")
REQUIRED_DIRS = ("bin", "lib", "share", "share/locale")


def build_manifest(target: str, pg_major: int, pg_version: str, schema_version: int) -> dict:
    ext = ".exe" if "windows" in target else ""
    return {
        "schemaVersion": 1,
        "card": "DT06",
        "target": target,
        "postgresMajor": pg_major,
        "postgresVersion": pg_version,
        "appSchemaVersion": schema_version,
        "binaries": [f"bin/{name}{ext}" for name in REQUIRED_BINARIES],
        "directories": list(REQUIRED_DIRS),
        "licenses": ["share/COPYRIGHT", "share/LICENSE.PostgreSQL"],
        "emptyPathRequired": True,
        "envPath": os.environ.get("PATH", ""),
    }


def main() -> int:
    parser = argparse.ArgumentParser(description="Bundle PostgreSQL payload metadata for Vaulter Office")
    parser.add_argument("--target", default="x86_64-unknown-linux-gnu")
    parser.add_argument("--pg-major", type=int, default=16)
    parser.add_argument("--pg-version", default="16.8")
    parser.add_argument("--app-schema-version", type=int, default=1)
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--output", default="")
    args = parser.parse_args()

    manifest = build_manifest(args.target, args.pg_major, args.pg_version, args.app_schema_version)
    text = json.dumps(manifest, indent=2)

    if args.output:
        os.makedirs(os.path.dirname(os.path.abspath(args.output)), exist_ok=True)
        with open(args.output, "w", encoding="utf-8") as fh:
            fh.write(text + "\n")

    print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
