#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Local SQLite maintenance workspace. No network or vehicle access."""
import argparse
from contextlib import closing
from datetime import date
import json
import math
from pathlib import Path
import re
import sqlite3
import sys
from uuid import uuid4

SCHEMA_VERSION = 1
FORMAT = "x5-maintenance/1"
MAX_INPUT = 2 * 1024 * 1024
COMPONENT = re.compile(r"[a-z][a-z0-9_]{0,39}")
PROFILE = re.compile(r"[a-f0-9]{32}")
SESSION = re.compile(r"[0-9-]{1,80}")
VIN = re.compile(r"[A-HJ-NPR-Z0-9]{17}")
RATIOS = {"city_percent": 100, "short_percent": 100, "trip_km": 2000, "trip_minutes": 1440,
          "weekly_km": 10000, "annual_km": 500000, "long_trips_month": 100,
          "cold_starts_week": 100, "parking_days": 365}
CHANNELS = {
    "rpm", "speed", "coolant", "oil", "iat", "voltage", "dpf_soot", "dpf_pressure",
    "dpf_temperature", "dpf_regen", "dpf_requested", "dpf_blocked", "dpf_distance", "dpf_elapsed",
    "dde_rail_actual", "dde_rail_target", "dde_charge_actual", "dde_charge_target",
    "dde_air_actual", "dde_air_target", "dde_egr_command", "dde_egr_error",
    "egs_oil_temp", "egs_gear", "egs_converter", "egs_sampled_slip",
}


def encode(value):
    return json.dumps(value, allow_nan=False, sort_keys=True, ensure_ascii=True, separators=(",", ":"))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def validate_id(value, pattern):
    require(isinstance(value, str) and pattern.fullmatch(value), "Invalid record identifier")
    return value


def text(value, size):
    require(isinstance(value, str) and len(value) <= size and "\x00" not in value, "Invalid text field")
    return value.strip()


def number(value, maximum, integer=False):
    if value is None:
        return None
    require(type(value) in ((int,) if integer else (int, float)) and 0 <= value <= maximum,
            "Invalid numeric field")
    return value


def day(value):
    require(isinstance(value, str) and len(value) == 10, "Use an ISO calendar date")
    try:
        parsed = date.fromisoformat(value)
    except ValueError:
        raise ValueError("Use a valid ISO calendar date") from None
    require(date(1900, 1, 1) <= parsed <= date.today(), "Service or odometer date is out of range")
    return parsed.isoformat()


def profile_settings(raw):
    name = text(raw["name"], 64)
    require(bool(name), "Enter a vehicle name")
    use = raw.get("use", "custom")
    require(use in ("city", "mixed", "highway", "custom"), "Invalid driving profile")
    year = number(raw.get("model_year"), date.today().year + 1, integer=True)
    require(year is None or year >= 1900, "Invalid model year")
    winter = raw.get("winter", False)
    require(type(winter) is bool, "Invalid winter setting")
    return {"name": name, "use": use, "model_year": year, "winter": winter,
            **{key: number(raw.get(key), limit) for key, limit in RATIOS.items()}}


def migrate(db, schema):
    # executescript is intentionally avoided because it commits an open transaction.
    with db:
        db.execute("BEGIN IMMEDIATE")
        present = db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='maintenance_migrations'").fetchone()
        version = db.execute("SELECT max(version) FROM maintenance_migrations").fetchone()[0] if present else None
        require(version is None or version <= SCHEMA_VERSION, "Maintenance schema needs a newer app")
        if version != SCHEMA_VERSION:
            for statement in schema.split(";"):
                if statement.strip():
                    db.execute(statement)
            db.execute("INSERT INTO maintenance_migrations(version) VALUES(?)", (SCHEMA_VERSION,))


def profile(db, identifier):
    validate_id(identifier, PROFILE)
    row = db.execute("SELECT * FROM maintenance_profiles WHERE id=?", (identifier,)).fetchone()
    require(row is not None, "Vehicle profile unavailable")
    return row


def mode(value):
    require(value in ("vehicle", "simulator"), "Invalid evidence provenance")
    return value


def create_profile(db, request):
    identifier = validate_id(request.get("id", uuid4().hex), PROFILE)
    settings = encode(profile_settings(request["settings"]))
    provenance = mode(request["provenance"])
    existing = db.execute("SELECT * FROM maintenance_profiles WHERE id=?", (identifier,)).fetchone()
    if existing:
        require(existing["provenance"] == provenance, "Profile provenance cannot change")
        db.execute("UPDATE maintenance_profiles SET settings=? WHERE id=?", (settings, identifier))
    else:
        require(db.execute("SELECT count(*) FROM maintenance_profiles").fetchone()[0] < 30, "Profile limit reached")
        db.execute("INSERT INTO maintenance_profiles VALUES (?, ?, NULL, ?)", (identifier, provenance, settings))
    return {"id": identifier}


def save_odometer(db, identifier, request):
    on = day(request["day"])
    km = number(request["km"], 3000000, integer=True)
    require(km is not None, "Odometer required")
    lower, upper = db.execute(
        "SELECT max(CASE WHEN day < ? THEN km END), min(CASE WHEN day > ? THEN km END) "
        "FROM maintenance_odometer WHERE profile_id=?", (on, on, identifier)).fetchone()
    require((lower is None or lower <= km) and (upper is None or km <= upper),
            "Odometer conflicts with the chronological history. Check the entry before saving.")
    db.execute("INSERT INTO maintenance_odometer VALUES(?,?,?) ON CONFLICT(profile_id, day) DO UPDATE SET km=excluded.km",
               (identifier, on, km))


def save_rule(db, identifier, request):
    component = validate_id(request["component"], COMPONENT)
    km = number(request.get("km"), 3000000, integer=True)
    months = number(request.get("months"), 240, integer=True)
    require(km != 0 and months != 0, "Choose a positive interval or leave it blank")
    data = encode({"km": km, "months": months})
    db.execute("INSERT INTO maintenance_rules VALUES(?,?,?) ON CONFLICT(profile_id, component) DO UPDATE SET details=excluded.details",
               (identifier, component, data))


def save_service(db, identifier, request):
    component = validate_id(request["component"], COMPONENT)
    record = validate_id(request.get("id", uuid4().hex), PROFILE)
    on = day(request["day"])
    km = number(request.get("km"), 3000000, integer=True)
    require(km is None or all(lower <= km for (lower,) in db.execute(
        "SELECT km FROM maintenance_odometer WHERE profile_id=? AND day<?", (identifier,on))),
        "Service odometer is below a previous odometer observation")
    require(km is None or all(upper >= km for (upper,) in db.execute(
        "SELECT km FROM maintenance_odometer WHERE profile_id=? AND day>?", (identifier,on))),
        "Service odometer is above a later odometer observation")
    details = encode({"km": km, "cost": number(request.get("cost"), 1000000),
                      **{key: text(request.get(key, ""), limit) for key, limit in
                         {"currency": 8, "parts": 240, "fluid": 160, "notes": 750, "invoice": 160}.items()}})
    existing = db.execute("SELECT profile_id, component, day, details FROM maintenance_services WHERE id=?", (record,)).fetchone()
    require(existing is None or tuple(existing) == (identifier, component, on, details),
            "Service identifier conflicts with an existing record")
    db.execute("INSERT INTO maintenance_services VALUES(?,?,?,?,?) ON CONFLICT DO NOTHING",
               (record, identifier, component, on, details))


def attach(db, row, request):
    report = request["report"]
    identifier = validate_id(report["id"], SESSION)
    require(mode(report["mode"]) == row["provenance"], "Simulator and vehicle records must use separate profiles")
    started = number(report["started_at_ms"], 9007199254740991, integer=True)
    require(started is not None and started > 0, "Missing report timestamp")
    vin = report.get("vin")
    attribution = "simulator"
    if row["provenance"] == "vehicle":
        if vin is None:
            require(request.get("manual") is True, "Explicit attribution is required for a report without a full VIN")
            attribution = "manual"
        else:
            validate_id(vin, VIN)
            require(row["vin"] is None or row["vin"] == vin, "The saved report is for another vehicle")
            if row["vin"] is None:
                db.execute("UPDATE maintenance_profiles SET vin=? WHERE id=?", (vin, row["id"]))
            attribution = "vin"
    existing = db.execute("SELECT profile_id FROM maintenance_reports WHERE session_id=?", (identifier,)).fetchone()
    require(existing is None or existing[0] == row["id"], "Report already belongs to another profile")
    duplicate = db.execute(
        "SELECT 1 FROM maintenance_reports WHERE profile_id=? AND started_at_ms=? AND session_id<>?",
        (row["id"], started, identifier),
    ).fetchone()
    require(duplicate is None, "This profile already has a recording with that start time")
    db.execute("INSERT INTO maintenance_reports VALUES(?,?,?,?) ON CONFLICT DO NOTHING",
               (identifier, row["id"], started, attribution))


def workspace(db, row, include_reports=True):
    identifier = row["id"]
    def rows(sql):
        return [dict(r) for r in db.execute(sql, (identifier,))]
    services = rows("SELECT id, component, day, details FROM maintenance_services WHERE profile_id=? ORDER BY day DESC LIMIT 501")
    odometer = rows("SELECT day, km FROM maintenance_odometer WHERE profile_id=? ORDER BY day DESC LIMIT 501")
    require(len(services) <= 500 and len(odometer) <= 500, "Maintenance history exceeds the supported workspace size")
    rules = rows("SELECT component, details FROM maintenance_rules WHERE profile_id=?")
    result = {"profile": {"id": identifier, "provenance": row["provenance"], "settings": json.loads(row["settings"])},
              "services": [{**{k:v for k,v in r.items() if k!="details"}, **json.loads(r["details"])} for r in services],
              "odometer": odometer, "rules": {r["component"]: json.loads(r["details"]) for r in rules}}
    if include_reports:
        result["reports"] = rows(
            "SELECT r.session_id, r.started_at_ms, r.attribution, e.algorithm AS analysis_version "
            "FROM maintenance_reports AS r LEFT JOIN maintenance_evidence AS e USING(session_id) "
            "WHERE r.profile_id=? ORDER BY r.started_at_ms DESC LIMIT 100"
        )
    return result


def restore(db, bundle):
    require(bundle.get("format") == FORMAT and isinstance(bundle.get("workspace"), dict),
            "Unrecognized maintenance backup")
    data = bundle["workspace"]
    incoming = data["profile"]
    identifier = validate_id(incoming["id"], PROFILE)
    existing = db.execute("SELECT * FROM maintenance_profiles WHERE id=?", (identifier,)).fetchone()
    if existing:
        require(existing["settings"] == encode(profile_settings(incoming["settings"])) and
                existing["provenance"] == incoming["provenance"], "Backup conflicts with existing profile settings")
    create_profile(db, incoming)
    for key in ("odometer", "services"):
        require(isinstance(data[key], list) and len(data[key]) <= 500, "Backup record limit exceeded")
    for entry in sorted(data["odometer"], key=lambda item: item["day"]):
        value = db.execute("SELECT km FROM maintenance_odometer WHERE profile_id=? AND day=?",
                           (identifier, entry["day"])).fetchone()
        require(value is None or value[0] == entry["km"], "Backup conflicts with an existing odometer entry")
        save_odometer(db, identifier, entry)
    for entry in data["services"]:
        save_service(db, identifier, entry)
    require(isinstance(data["rules"], dict) and len(data["rules"]) <= 80, "Backup rule limit exceeded")
    for component, rule in data["rules"].items():
        current = db.execute("SELECT details FROM maintenance_rules WHERE profile_id=? AND component=?",
                             (identifier, component)).fetchone()
        require(current is None or json.loads(current[0]) == rule, "Backup conflicts with an existing interval")
        save_rule(db, identifier, {**rule, "component": component})
    return {"id": identifier}


def recordings(db, identifier, request):
    session = validate_id(request["session"], SESSION)
    require(db.execute("SELECT 1 FROM maintenance_reports WHERE session_id=? AND profile_id=?",
                      (session, identifier)).fetchone(), "Recording is not associated with the selected profile")
    if not db.execute("SELECT 1 FROM sqlite_master WHERE name='samples' AND type='table'").fetchone():
        return {"samples": [], "truncated": False}
    after = number(request.get("after", 0), 9007199254740991, integer=True)
    require(after is not None, "Invalid recording cursor")
    limit = 600
    raw = db.execute("SELECT timestamp,sample FROM samples WHERE session=? AND timestamp>? ORDER BY timestamp LIMIT ?",
                     (session, after, limit + 1)).fetchall()
    samples = []
    for timestamp, encoded in raw[:limit]:
        if len(encoded) > 65536:
            continue
        sweep = json.loads(encoded)
        samples.append({"timestamp_ms": timestamp, "readings": [
            {k: reading.get(k) for k in ("id", "unit", "value", "timestamp_ms")}
            for reading in sweep["readings"][:32] if reading["id"] in CHANNELS]})
    return {"samples": samples, "truncated": len(raw) > limit,
            "cursor": raw[limit-1][0] if len(raw) > limit else None}


def dispatch(db, request):
    op = request["action"]
    if op == "list":
        return [{"id": r["id"], "provenance": r["provenance"], "name": json.loads(r["settings"])["name"]}
                for r in db.execute("SELECT * FROM maintenance_profiles ORDER BY id")]
    if op == "profile":
        return create_profile(db, request)
    if op == "restore":
        return restore(db, request["bundle"])
    row = profile(db, request["profile"])
    identifier = row["id"]
    if op == "workspace":
        return workspace(db, row)
    if op == "backup":
        return {"format": FORMAT, "workspace": workspace(db, row, include_reports=False)}
    if op == "recordings":
        return recordings(db, identifier, request)
    if op == "attach":
        attach(db, row, request)
    elif op == "odometer":
        save_odometer(db, identifier, request)
    elif op == "service":
        save_service(db, identifier, request)
    elif op == "rule":
        save_rule(db, identifier, request)
    elif op == "evidence":
        session = validate_id(request["session"], SESSION)
        require(db.execute("SELECT 1 FROM maintenance_reports WHERE session_id=? AND profile_id=?",
                           (session, identifier)).fetchone(), "Evidence session is not associated")
        payload = encode(request["summary"])
        require(len(payload) <= 200000, "Evidence summary is too large")
        db.execute("INSERT INTO maintenance_evidence VALUES(?,1,?) ON CONFLICT(session_id) DO UPDATE "
                   "SET algorithm=excluded.algorithm,payload=excluded.payload", (session, payload))
    else:
        raise ValueError("Unsupported maintenance operation")
    return {"ok": True}


def main():
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("database", type=Path)
    options = args.parse_args()
    raw = sys.stdin.buffer.read(MAX_INPUT + 1)
    require(len(raw) <= MAX_INPUT, "Maintenance request exceeds its size limit")
    request = json.loads(raw)
    options.database.parent.mkdir(parents=True, exist_ok=True)
    schema = Path(__file__).with_name("maintenance-schema.sql").read_text(encoding="utf-8")
    with closing(sqlite3.connect(options.database, timeout=5)) as db:
        db.row_factory = sqlite3.Row
        db.execute("PRAGMA foreign_keys=ON")
        migrate(db, schema)
        with db:
            if request["action"] in {"profile", "restore", "attach", "odometer", "service", "rule", "evidence"}:
                db.execute("BEGIN IMMEDIATE")
            result = encode(dispatch(db, request))
            require(len(result) <= 4 * 1024 * 1024, "Maintenance response exceeds its size limit")
    print(result)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, TypeError, KeyError, AttributeError, OverflowError, sqlite3.Error, OSError) as error:
        # Avoid echoing user fields or VINs through errors from native libraries.
        print(f"Maintenance data: {error}" if type(error) is ValueError and not isinstance(error, json.JSONDecodeError)
              else "Maintenance data: invalid payload or local database unavailable", file=sys.stderr)
        sys.exit(1)
