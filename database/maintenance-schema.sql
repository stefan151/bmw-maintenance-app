-- SPDX-License-Identifier: GPL-3.0-or-later
-- Applied as one transaction by maintenance_store.py. Existing samples are unchanged.
CREATE TABLE IF NOT EXISTS maintenance_migrations (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
);
CREATE TABLE IF NOT EXISTS maintenance_profiles (
    id TEXT PRIMARY KEY,
    provenance TEXT NOT NULL CHECK (provenance IN ('vehicle','simulator')),
    vin TEXT,
    settings TEXT NOT NULL,
    UNIQUE (provenance, vin)
);
CREATE TABLE IF NOT EXISTS maintenance_odometer (
    profile_id TEXT NOT NULL REFERENCES maintenance_profiles(id),
    day TEXT NOT NULL,
    km INTEGER NOT NULL CHECK (km >= 0),
    PRIMARY KEY (profile_id, day)
);
CREATE TABLE IF NOT EXISTS maintenance_services (
    id TEXT PRIMARY KEY,
    profile_id TEXT NOT NULL REFERENCES maintenance_profiles(id),
    component TEXT NOT NULL,
    day TEXT NOT NULL,
    details TEXT NOT NULL,
    UNIQUE (profile_id, component, day, details)
);
CREATE INDEX IF NOT EXISTS maintenance_service_lookup
    ON maintenance_services(profile_id, component, day DESC);
CREATE TABLE IF NOT EXISTS maintenance_rules (
    profile_id TEXT NOT NULL REFERENCES maintenance_profiles(id),
    component TEXT NOT NULL,
    details TEXT NOT NULL,
    PRIMARY KEY (profile_id, component)
);
CREATE TABLE IF NOT EXISTS maintenance_reports (
    session_id TEXT PRIMARY KEY,
    profile_id TEXT NOT NULL REFERENCES maintenance_profiles(id),
    started_at_ms INTEGER NOT NULL,
    attribution TEXT NOT NULL CHECK (attribution IN ('vin','manual','simulator'))
);
CREATE INDEX IF NOT EXISTS maintenance_report_lookup
    ON maintenance_reports(profile_id, started_at_ms DESC);
CREATE TABLE IF NOT EXISTS maintenance_evidence (
    session_id TEXT PRIMARY KEY REFERENCES maintenance_reports(session_id),
    algorithm INTEGER NOT NULL,
    payload TEXT NOT NULL
);
