#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Append measurement sweeps to the local SQLite recording, or export it."""
import argparse
import csv
import json
from pathlib import Path
import re
import sqlite3
import sys
import tempfile


def safe_cell(value):
    if isinstance(value, str) and value.lstrip().startswith(("=", "+", "-", "@")):
        return "'" + value
    return value


def append_sample(db, session, sample):
    timestamp = sample["timestamp_ms"]
    if not isinstance(timestamp, int) or not 0 <= timestamp < 2**63:
        raise ValueError("Invalid measurement timestamp")
    db.execute("PRAGMA journal_mode=WAL")
    db.execute("PRAGMA synchronous=FULL")
    db.execute("""CREATE TABLE IF NOT EXISTS samples (
        session TEXT NOT NULL, timestamp INTEGER NOT NULL, sample TEXT NOT NULL,
        PRIMARY KEY (session, timestamp)) WITHOUT ROWID""")
    db.execute("INSERT OR IGNORE INTO samples VALUES (?, ?, ?)",
               (session, timestamp, json.dumps(sample, ensure_ascii=True)))
    return {"count": db.execute("SELECT count(*) FROM samples WHERE session=?", (session,)).fetchone()[0]}


def export_csv(db, session, output, mode):
    temporary = None
    count = 0
    try:
        with tempfile.NamedTemporaryFile("w", encoding="utf-8-sig", newline="", delete=False,
                                         dir=output.parent) as stream:
            temporary = Path(stream.name)
            writer = csv.writer(stream)
            writer.writerow(("session", "provenance", "sweep_utc_ms", "measurement_utc_ms",
                             "channel", "label", "value", "unit", "status_or_reason", "raw"))
            for timestamp, encoded in db.execute(
                    "SELECT timestamp,sample FROM samples WHERE session=? ORDER BY timestamp", (session,)):
                count += 1
                for value in json.loads(encoded)["readings"]:
                    writer.writerow(map(safe_cell, (
                        session, mode, timestamp, value["timestamp_ms"], value["id"], value["label"],
                        value["value"], value["unit"], value["reason"], value["raw"])))
        if not count:
            raise ValueError("No local measurement archive for this session")
        temporary.replace(output)
        return {"count": count}
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("append", "export"))
    parser.add_argument("database", type=Path)
    parser.add_argument("session")
    parser.add_argument("--output", type=Path)
    parser.add_argument("--mode", choices=("vehicle", "simulator"))
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9-]{1,80}", args.session):
        parser.error("Invalid session identifier")
    if args.action == "append":
        raw = sys.stdin.buffer.read(65537)
        if len(raw) > 65536:
            raise ValueError("Measurement sweep is too large")
        sample = json.loads(raw)
        args.database.parent.mkdir(parents=True, exist_ok=True)
        with sqlite3.connect(args.database, timeout=2) as db:
            return append_sample(db, args.session, sample)
    if not args.database.is_file() or not args.output or not args.mode:
        raise ValueError("Recording or export destination unavailable")
    if args.output.resolve() in {
        args.database.resolve(), args.database.with_name(args.database.name + "-wal").resolve(),
        args.database.with_name(args.database.name + "-shm").resolve(),
    }:
        raise ValueError("Choose an export destination outside the recording database")
    with sqlite3.connect(args.database.as_uri() + "?mode=ro", uri=True, timeout=2) as db:
        return export_csv(db, args.session, args.output, args.mode)


if __name__ == "__main__":
    try:
        print(json.dumps(run()))
    except (OSError, sqlite3.Error, ValueError, KeyError) as error:
        print(f"Measurement archive: {error}", file=sys.stderr)
        sys.exit(1)
