#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compile approved local BMW definitions for the bounded BEST/2 reader."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import struct
import sys

from bmw_coding_library import save_json


def compiler():
    here = Path(__file__).resolve().parent
    bundled = here / "bmweb" / "tools"
    tools = bundled if bundled.is_dir() else here.parent / "vendor" / "bmweb" / "tools"
    sys.path[:0] = [str(tools / "sgbd"), str(tools / "export"), str(tools)]
    import sgbd_code
    from sgbd_export import _prg_tables
    return sgbd_code, _prg_tables


def compile_folder(folder, output):
    decoder, load_tables = compiler()
    definitions = json.loads(Path(__file__).with_name("factory_profiles.json").read_text())
    files = {p.stem.upper(): p for p in folder.iterdir() if p.is_file() and p.suffix.lower() == ".prg"}
    result = {"compiled": [], "unavailable": []}
    for profile in definitions:
        name = profile["name"]
        path = files.get(name)
        if path is None or path.stat().st_size > 16 * 1024 * 1024:
            result["unavailable"].append(f"{name}: matching PRG missing")
            continue
        try:
            if sha256(path.read_bytes()).hexdigest() != profile["sha256"]:
                raise ValueError("PRG revision differs from the reviewed definition")
            data, jobs = decoder.S.read_jobs(path)
            selected = {job["name"] for job in profile["jobs"]}
            selected.update(("INITIALISIERUNG", "FS_LESEN", "FS_LESEN_DETAIL"))
            addresses = {job: addr for job, addr in jobs if job in selected}
            if selected != addresses.keys():
                raise ValueError("Required jobs are missing")
            ops, index, strings = decoder.encode(data, addresses.values())
            if decoder.relocate(ops, index) or len(ops) > 150000:
                raise ValueError("Unsupported job instructions")
            tables = load_tables(path)
            if sha256(data).hexdigest() != profile["sha256"] or sha256(path.read_bytes()).hexdigest() != profile["sha256"]:
                raise ValueError("Definition changed during import")
            bundle = {
                "sha256": profile["sha256"],
                "program": {"format": 1, "sgbd": name, "ops": ops, "strings": strings,
                            "jobs": {job: index[addr] for job, addr in addresses.items()}},
                "tables": tables,
            }
            save_json(output / f"{name}.json", bundle)
            result["compiled"].append(name)
        except (KeyError, OSError, ValueError, struct.error) as error:
            result["unavailable"].append(f"{name}: {error}")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ecu", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    if args.output.resolve().is_relative_to(args.ecu.resolve()):
        parser.error("Choose a cache outside the factory data directory")
    try:
        print(json.dumps(compile_folder(args.ecu, args.output), ensure_ascii=True))
    except (OSError, ValueError) as error:
        parser.exit(1, f"Diagnostic definitions: {error}\n")
