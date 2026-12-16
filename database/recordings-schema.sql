-- SPDX-License-Identifier: GPL-3.0-or-later
-- SQLite recording format used by scripts/recording_store.py.
CREATE TABLE IF NOT EXISTS samples (
    session TEXT NOT NULL,
    timestamp INTEGER NOT NULL,
    sample TEXT NOT NULL,
    PRIMARY KEY (session, timestamp)
) WITHOUT ROWID;
