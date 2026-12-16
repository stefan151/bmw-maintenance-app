# SPDX-License-Identifier: GPL-3.0-or-later
import json
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

import maintenance_store as store
from recording_store import append_sample

SCHEMA = (Path(__file__).parents[1] / "database" / "maintenance-schema.sql").read_text(encoding="utf-8")
PROFILE = {"action": "profile", "settings": {"name": "Synthetic vehicle", "use": "city"}, "provenance": "vehicle"}


class MaintenanceStoreTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.path = Path(self.tmp.name) / "measurements.sqlite3"
        self.db = self.connect()
        self.addCleanup(self.tmp.cleanup)
        self.addCleanup(self.db.close)

    def connect(self):
        connection = sqlite3.connect(self.path)
        connection.row_factory = sqlite3.Row
        connection.execute("PRAGMA foreign_keys=ON")
        return connection

    def call(self, action, **payload):
        with self.db:
            return store.dispatch(self.db, {"action": action, **payload})

    def make_profile(self, provenance="vehicle"):
        return self.call("profile", settings=PROFILE["settings"], provenance=provenance)["id"]

    def test_legacy_sample_table_and_migration_survive_reopen(self):
        with self.db:
            append_sample(self.db, "1-1", {"timestamp_ms": 123, "readings": []})
        before = tuple(self.db.execute("SELECT * FROM samples").fetchone())
        store.migrate(self.db, SCHEMA)
        store.migrate(self.db, SCHEMA)
        profile = self.make_profile()
        with closing(self.connect()) as reopened:
            self.assertEqual(tuple(reopened.execute("SELECT * FROM samples").fetchone()), before)
            self.assertEqual(reopened.execute("SELECT count(*) FROM maintenance_migrations").fetchone()[0], 1)
            self.assertEqual(store.dispatch(reopened, {"action":"list"})[0]["id"], profile)

    def test_interrupted_migration_rolls_back_and_retries(self):
        with self.assertRaises(sqlite3.Error):
            store.migrate(self.db, SCHEMA+"CREATE TABLE invalid_sql(;")
        self.assertIsNone(self.db.execute("SELECT name FROM sqlite_master WHERE name='maintenance_migrations'").fetchone())
        store.migrate(self.db, SCHEMA)
        self.assertEqual(len(self.call("list")), 0)

    def test_migration_refuses_unknown_newer_schema(self):
        store.migrate(self.db, SCHEMA)
        with self.db:
            self.db.execute("INSERT INTO maintenance_migrations(version) VALUES(2)")
        with self.assertRaisesRegex(ValueError, "newer"):
            store.migrate(self.db, SCHEMA)

    def test_profiles_validate_and_isolate_associated_report_modes_and_vins(self):
        store.migrate(self.db, SCHEMA)
        vehicle, other, sim = self.make_profile(), self.make_profile(), self.make_profile("simulator")
        vin = "AAATEST0000000001"
        report = {"id": "1-1", "vin": vin, "mode": "vehicle", "started_at_ms": 123}
        self.call("attach", profile=vehicle, report=report)
        self.call("attach", profile=vehicle, report=report)
        with self.assertRaisesRegex(ValueError, "start time"):
            self.call("attach", profile=vehicle, report={**report,"id":"9-9"})
        with self.assertRaises((ValueError, sqlite3.Error)):
            self.call("attach", profile=other, report=report)
        with self.assertRaises(ValueError):
            self.call("attach", profile=sim, report=report)
        with self.assertRaises(ValueError):
            self.call("attach", profile=vehicle, report={**report,"id":"2-2","vin":"AAATEST0000000002"})
        with self.assertRaises(ValueError):
            self.call("attach", profile=vehicle, report={**report,"id":"2-2","vin":None})
        self.call("attach", profile=vehicle, report={**report,"id":"2-2","vin":None,"started_at_ms":124}, manual=True)
        self.assertEqual(len(self.call("workspace",profile=vehicle)["reports"]), 2)
        self.assertEqual(self.call("workspace",profile=other)["reports"], [])

    def test_backup_restore_is_idempotent_and_does_not_export_identity_or_report_links(self):
        store.migrate(self.db, SCHEMA)
        profile=self.make_profile()
        self.call("rule",profile=profile,component="engine_oil",km=7500,months=12)
        self.call("odometer",profile=profile,day="2024-03-01",km=20000)
        service={"profile":profile,"component":"engine_oil","day":"2024-02-29","km":19500,"notes":"Synthetic"}
        self.call("service",**service)
        self.call("service",**service)
        self.call("attach",profile=profile,report={"id":"1-1","vin":"AAATEST0000000001","mode":"vehicle","started_at_ms":123})
        backup=self.call("backup",profile=profile)
        self.assertNotIn("AAATEST",json.dumps(backup))
        self.assertNotIn("reports",backup["workspace"])
        self.assertEqual(len(backup["workspace"]["services"]),1)
        with closing(sqlite3.connect(":memory:")) as other:
            other.row_factory=sqlite3.Row
            store.migrate(other,SCHEMA)
            for _ in range(2):
                with other: store.dispatch(other,{"action":"restore","bundle":backup})
            restored=store.dispatch(other,{"action":"backup","profile":profile})
            self.assertEqual(restored,backup)

    def test_corrupt_backup_rolls_back_profile_and_earlier_rows(self):
        store.migrate(self.db,SCHEMA)
        bundle={"format":store.FORMAT,"workspace":{"profile":{**PROFILE,"id":"a"*32},
            "odometer":[{"day":"2024-02-29","km":100}],"services":[{"day":"2023-02-29","component":"engine_oil"}],"rules":{}}}
        with self.assertRaises(ValueError):
            self.call("restore",bundle=bundle)
        self.assertEqual(self.call("list"),[])

    def test_invalid_dates_decreasing_odometer_and_foreign_archive_read(self):
        store.migrate(self.db,SCHEMA)
        profile,other=self.make_profile(),self.make_profile()
        self.call("odometer",profile=profile,day="2024-02-29",km=180000)
        with self.assertRaises(ValueError):
            self.call("odometer",profile=profile,day="2024-03-01",km=170000)
        with self.assertRaises(ValueError):
            self.call("service",profile=profile,component="engine_oil",day="9999-01-01")
        with self.db:
            append_sample(self.db, "1-1", {"timestamp_ms":123,"readings":[{"id":"dpf_pressure","unit":"kPa","value":-1,"timestamp_ms":123,"raw":"private"}]})
        self.call("attach",profile=profile,manual=True,report={"mode":"vehicle","id":"1-1","started_at_ms":123})
        reading=self.call("recordings",profile=profile,session="1-1")["samples"][0]["readings"][0]
        self.assertEqual(reading["value"],-1)
        self.assertNotIn("raw",reading)
        with self.assertRaises(ValueError):
            self.call("recordings",profile=other,session="1-1")

    def test_helper_normal_cli_errors_never_return_user_values(self):
        script=Path(store.__file__)
        schema=script.with_name("maintenance-schema.sql")
        helper=Path(self.tmp.name)/script.name
        helper.write_bytes(script.read_bytes())
        helper.with_name(schema.name).write_text(SCHEMA,encoding="utf-8")
        run=lambda request: subprocess.run([sys.executable,str(helper),str(self.path)],input=json.dumps(request),
                                           capture_output=True,text=True)
        answer=run(PROFILE)
        self.assertEqual(answer.returncode,0,answer.stderr)
        self.assertRegex(json.loads(answer.stdout)["id"],r"^[a-f0-9]{32}$")
        result=run({"action":"run_vehicle_command","profile":"private user text"})
        self.assertNotEqual(result.returncode,0)
        self.assertNotIn("private user text",result.stderr)
