# SPDX-License-Identifier: GPL-3.0-or-later
import copy
from pathlib import Path
import tempfile
import unittest

from bmw_coding_library import Payload, audit_data, daten, offline_draft, selection_tables, vehicle_coverage


def frame(kind, payload):
    data = bytes([len(payload)]) + kind.to_bytes(2, "little") + payload
    checksum = 0
    for byte in data:
        checksum ^= byte
    return data + bytes([checksum])


def fixture():
    module = {
        "file": "KMBI_E70.C03", "sha256": "a" * 64, "coding_indices": [3],
        "organisation": {"STRUKTUR": "BYTE", "TYP": "BLOCK"},
        "groups": [{"id": 0x3000, "start": 0, "length": 2, "kind": "coding"}],
        "fields": [{
            "name": "BC_DIGITAL_V", "block": 0x3000, "offset": 1, "width": 1, "masks": [2],
            "options": [{"name": "aktiv", "data": "01"}, {"name": "nicht_aktiv", "data": "00"}],
        }],
    }
    report = {
        "id": "synthetic", "mode": "simulator",
        "identities": [{"address": 0x60, "profile": "KOMB70", "coding_index": 3, "raw_record": "01 02"}],
        "module_details": [{"address": 0x60, "finished": True, "items": [
            {"request": "1A 80", "data": "01 02", "response": "5A 80 01 02"},
            {"request": "1A 9B", "data": "03", "response": "5A 9B 03"},
            {"request": "22 30 00", "data": "80 AD", "response": "62 30 00 80 AD", "coding_block": True},
        ]}],
    }
    return {"schema": "bmw-coding-library/1", "chassis": "E70", "modules": [module]}, report


class CodingLibraryTests(unittest.TestCase):
    def test_factory_selection_matches_new_profiles_without_claiming_a_captured_backup(self):
        library, report = fixture()
        binding = {"definition": "DDE731.C02", "sgbd": "D73N57D0", "script": "A_DMOT"}
        library["audit"] = {"variant_dispatchers": [binding]}
        library["modules"] = [{"file": "DDE731.C02", "coding_indices": [2]}]
        report["identities"] = [{"address": 0x12, "profile": "D73N57D0", "coding_index": 2}]
        entry, = vehicle_coverage(library, report)
        self.assertEqual(entry["required_definition"], "DDE731.C02")
        self.assertEqual(entry["factory_variant_bindings"], [binding])
        self.assertFalse(entry["write_ready"])
        self.assertNotIn("captured_blocks", entry)
        library["audit"]["variant_dispatchers"].append({**binding, "definition": "OTHER.C02"})
        entry, = vehicle_coverage(library, report)
        self.assertNotIn("required_definition", entry)

    def test_version_specific_selection_uses_its_dispatcher_and_preserves_conditions(self):
        header = b"".join([
            frame(0x0300, b"\0\0SGAUSWAHL_SGBD\0"),
            frame(0x0400, b"SSSSSA{B}{\0"),
            frame(0x0500, b"SGNAME,CBD,CABD,SGBD,UMRSG,AUFTRAGSAUSDRUCK,INDEX\0"),
            frame(0xFF00, b""),
        ])
        # S76 + S618. The final two zeroes are the absent index and extension.
        payload = b"CIC\0C1A\0A_CIC\0CICR\0CIC\0\x07SL\0+Sj\x02\0\0"
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "E70SGET.000"
            path.write_bytes(header + frame(0, payload))
            result = selection_tables({path.name: path, "A_CIC.IPO": path, "CICR.PRG": path})
            self.assertEqual(result["invalid_selection_tables"], [])
            binding, = result["variant_dispatchers"]
            self.assertEqual(binding["definition"], "CIC.C1A")
            self.assertEqual(binding["script"], "A_CIC")
            self.assertEqual(binding["condition_hex"], "534C002B536A02")
            self.assertFalse(binding["condition_evaluated"])
            for tail in (payload[:-1] + b"\x01", payload[:-1]):
                path.write_bytes(header + frame(0, tail))
                result = selection_tables({path.name: path})
                self.assertEqual(result["variant_dispatchers"], [])
                self.assertEqual(len(result["invalid_selection_tables"]), 1)

    def test_selection_predicates_and_coding_operation_lists_keep_distinct_types(self):
        self.assertEqual(Payload(b"\x05S\x34\x12\x00\x00").read("A"), [[["S", 0x1234]]])
        self.assertEqual(Payload(b"\x03S\x34\x12", auftrag=True).read("A"), [[0x53, 0x34, 0x12]])
        with self.assertRaises(ValueError):
            Payload(b"\x03S\x34\x12").read("A")

    def test_identical_chassis_copies_are_deduplicated_but_conflicts_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            chassis = root / "E70"
            chassis.mkdir()
            (root / "BR_REF.DAT").write_bytes(b"same global table")
            (chassis / "BR_REF.DAT").write_bytes(b"same global table")
            audit = audit_data(root, None)
            self.assertNotIn("BR_REF.DAT", audit["missing_chassis_files"])
            self.assertEqual(audit["ambiguous_chassis_files"], [])
            self.assertEqual(len(audit["identical_duplicate_files"]), 1)
            (chassis / "BR_REF.DAT").write_bytes(b"different revision")
            audit = audit_data(root, None)
            self.assertIn("BR_REF.DAT", audit["missing_chassis_files"])
            self.assertEqual(audit["ambiguous_chassis_files"], ["BR_REF.DAT"])

    def test_factory_bindings_inventory_exact_scripts_and_definitions(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "E70SGFAM.DAT").write_text(
                "; module CABD C_SGBD\nS CIC A_E65 CICR 0 0\n"
                "S HKL A_E65R HKL_70 0 0\nS KOMBI A_E60KMB KOMB70 0 0\n")
            for name in ("A_E65.IPO", "A_E65R.IPO", "CICR.PRG", "HKL_70.GRP"):
                (root / name).write_bytes(name.encode())
            audit = audit_data(root, None)
            bindings = {b["module"]: b for b in audit["coding_dispatchers"]}
            self.assertEqual(bindings["HKL"]["script"], "A_E65R")
            self.assertTrue(bindings["HKL"]["sgbd_present"])
            self.assertTrue(bindings["CIC"]["script_present"])
            self.assertEqual(len(bindings["CIC"]["script_sha256"]), 64)
            self.assertFalse(bindings["KOMBI"]["script_present"])
            self.assertFalse(bindings["KOMBI"]["sgbd_present"])
            self.assertNotIn("E70DST.000", audit["missing_chassis_files"])

    def test_strict_frames_reject_corruption_truncation_and_unknown_sections(self):
        raw = b"".join([
            frame(0x0100, b"header"),
            frame(0x0300, b"\0\0EXAMPLE\0"),
            frame(0x0400, b"WS\0"),
            frame(0x0500, b"KEY,NAME\0"),
            frame(0xFF00, b""),
            frame(0, b"\x34\x12value\0"),
        ])
        self.assertEqual(daten(raw)[1], [("EXAMPLE", {"KEY": 0x1234, "NAME": "value"})])
        corrupted = bytearray(raw)
        corrupted[-1] ^= 1
        for bad in (raw[:-1], bytes(corrupted), raw + frame(99, b"\0")):
            with self.assertRaises(ValueError):
                daten(bad)

    def test_payload_rejects_bad_flags_counts_strings_and_trailing_bytes(self):
        self.assertEqual(Payload(b"\x01\x34\x12\x02\x00\x09\x08").read("{W}(B)"), [0x1234, [9, 8]])
        for signature, raw in [("{B}", b"\x02"), ("(W)", b"\xff\xff"), ("S", b"abc"), ("B", b"\0\0")]:
            with self.assertRaises(ValueError):
                Payload(raw).read(signature)

    def test_named_edit_changes_only_its_mask_and_preserves_the_source(self):
        library, report = fixture()
        original = copy.deepcopy(report)
        plan = offline_draft(library, report, "KMBI_E70.C03", ["BC_DIGITAL_V=aktiv"])
        self.assertEqual(plan["changes"][0]["before"], "80 AD")
        self.assertEqual(plan["changes"][0]["after"], "80 AF")
        self.assertEqual(plan["changes"][0]["changed_offsets"], [1])
        self.assertEqual(report, original)
        self.assertEqual(plan["vehicle_requests"], [])
        self.assertFalse(plan["write_ready"])

    def test_identity_index_partial_and_response_mismatches_reject_a_draft(self):
        library, report = fixture()
        for change in (
            lambda r: r["identities"][0].update(coding_index=4),
            lambda r: r["identities"][0].update(raw_record="02 03"),
            lambda r: r["module_details"][0].update(finished=False),
            lambda r: r["module_details"][0]["items"][1].update(response="5A 9B 04"),
            lambda r: r["module_details"][0]["items"][2].update(data="80 AD 00"),
            lambda r: r["module_details"][0]["items"].append(r["module_details"][0]["items"][2]),
        ):
            modified = copy.deepcopy(report)
            change(modified)
            with self.assertRaises(ValueError):
                offline_draft(library, modified, "KMBI_E70.C03", ["BC_DIGITAL_V=aktiv"])

    def test_hkl_c13_draft_uses_only_the_exact_identity_index_fallback(self):
        library, report = fixture()
        module = library["modules"][0]
        module.update(file="HKL_70.C13", coding_indices=[0x13])
        module["groups"][0].update(id=0x3010, length=10)
        module["fields"][0].update(name="TASTER_FBD", block=0x3010, offset=0, masks=[8])
        identity = report["identities"][0]
        identity.update(address=0x6B, profile="HKL_70", coding_index=0x13)
        capture = report["module_details"][0]
        capture["address"] = 0x6B
        id_item, index_item, block_item = capture["items"]
        block_data = "80 10 00 20 00 00 00 00 00 00"
        block_item.update(request="22 30 10", data=block_data, response=f"62 30 10 {block_data}")

        def set_identity(raw):
            identity["raw_record"] = raw.hex(" ").upper()
            id_item.update(data=identity["raw_record"], response=f'5A 80 {identity["raw_record"]}')

        raw = bytes.fromhex("00 00 07 31 74 19 10 13 0D 70 53 51") + bytes(17)
        set_identity(raw)
        index_item.update(data=None, response="7F 1A 12")
        plan = offline_draft(library, report, "HKL_70.C13", ["TASTER_FBD=aktiv"])
        self.assertEqual(plan["changes"][0]["after"], "88 10 00 20 00 00 00 00 00 00")
        self.assertFalse(plan["write_ready"])
        self.assertEqual(plan["vehicle_requests"], [])
        for bad in ("7F 1A 31", "5A 9B 03", None):
            index_item["response"] = bad
            with self.assertRaisesRegex(ValueError, "Coding index"):
                offline_draft(library, report, "HKL_70.C13", ["TASTER_FBD=aktiv"])
        index_item["response"] = "7F 1A 12"
        for bad in (raw[:-1], raw[:6] + b"\x11" + raw[7:]):
            set_identity(bad)
            with self.assertRaisesRegex(ValueError, "Coding index"):
                offline_draft(library, report, "HKL_70.C13", ["TASTER_FBD=aktiv"])

    def test_several_named_settings_share_one_preserved_coding_block(self):
        library, report = fixture()
        library["modules"][0]["fields"].append({
            "name": "SECOND_SETTING", "block": 0x3000, "offset": 1, "width": 1,
            "masks": [0x0C], "options": [{"name": "value_one", "data": "01"}],
        })
        plan = offline_draft(library, report, "KMBI_E70.C03",
                             ["BC_DIGITAL_V=aktiv", "SECOND_SETTING=value_one"])
        self.assertEqual(len(plan["selections"]), 2)
        self.assertEqual(plan["changes"][0]["after"], "80 A7")

    def test_missing_unknown_ambiguous_overlapping_or_out_of_range_edits_reject(self):
        library, report = fixture()
        for edits in (["UNKNOWN=aktiv"], ["BC_DIGITAL_V=unknown"],
                      ["BC_DIGITAL_V=aktiv", "BC_DIGITAL_V=aktiv"]):
            with self.assertRaises(ValueError):
                offline_draft(library, report, "KMBI_E70.C03", edits)
        field = library["modules"][0]["fields"][0]
        for value in ("02", "FF"):
            field["options"][0]["data"] = value
            with self.assertRaises(ValueError):
                offline_draft(library, report, "KMBI_E70.C03", ["BC_DIGITAL_V=aktiv"])

    def test_omitted_blocks_are_reported_and_never_filled_with_defaults(self):
        library, report = fixture()
        library["modules"][0]["groups"].append({"id": 0x3001, "start": 0, "length": 8, "kind": "coding"})
        plan = offline_draft(library, report, "KMBI_E70.C03", ["BC_DIGITAL_V=aktiv"])
        self.assertEqual(plan["missing_coding_blocks"], ["3001"])
        self.assertEqual(len(plan["changes"]), 1)


if __name__ == "__main__":
    unittest.main()
