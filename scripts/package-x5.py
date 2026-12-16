"""Package an already-built local installer and its corresponding GPL source."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import struct
from datetime import datetime, timezone
import zipfile


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(block)
    return digest.hexdigest()


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument('--output', type=Path, default=None)
    parser.add_argument('--installer', type=Path, required=True)
    parser.add_argument('--executable', type=Path, required=True)
    parser.add_argument('--personal-library', type=Path, help='Optional local E70 catalogue, separate from GPL source')
    parser.add_argument('--personal-ecu-folder', type=Path, help='Owner-provided ECU folder for a private laptop transfer')
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[1]
    delivery = args.output.resolve() if args.output else root / 'delivery'
    version = json.loads((root / 'package.json').read_text(encoding='utf-8'))['version']
    delivery.mkdir(exist_ok=True)
    binary = args.executable.read_bytes()
    if binary[:2] != b'MZ':
        raise SystemExit('Expected a Windows executable')
    pe = struct.unpack_from('<I', binary, 0x3C)[0]
    if binary[pe:pe+4] != b'PE\0\0' or struct.unpack_from('<H', binary, pe+4)[0] != 0x8664:
        raise SystemExit('The application payload is not Windows x64')
    if not args.installer.is_file():
        raise SystemExit('Installer is missing')
    installer = delivery / f'BMW-X5-Diagnostic-Center-{version}-x64-setup.exe'
    shutil.copy2(args.installer, installer)
    if args.personal_library:
        catalogue = json.loads(args.personal_library.read_text(encoding='utf-8-sig'))
        if catalogue.get('schema') != 'bmw-coding-library/1' or catalogue.get('chassis') != 'E70':
            raise SystemExit('Expected an E70 personal catalogue')
        catalogue.get('audit', {}).pop('vehicle_coverage', None)
        catalogue_path = delivery / 'BMW-E70-personal-library.json'
        catalogue_path.write_text(
            json.dumps(catalogue, separators=(',', ':'), ensure_ascii=True) + '\n', encoding='utf-8')
        if args.personal_ecu_folder:
            profiles = json.loads((root / 'scripts/factory_profiles.json').read_text())
            sources = {p.stem.upper(): p for p in args.personal_ecu_folder.iterdir()
                       if p.is_file() and p.suffix.lower() == '.prg'}
            for profile in profiles:
                path = sources.get(profile['name'])
                if path is None or sha256(path) != profile['sha256']:
                    raise SystemExit(f"Missing exact personal diagnostic definition {profile['name']}")
            with zipfile.ZipFile(delivery / 'BMW-E70-personal-data.zip', 'w', zipfile.ZIP_DEFLATED) as archive:
                archive.write(catalogue_path, catalogue_path.name)
                for profile in profiles:
                    archive.write(sources[profile['name']], f"ECU/{profile['name']}.prg")
    elif args.personal_ecu_folder:
        raise SystemExit('A personal ECU transfer needs the compiled personal catalogue')
    for source, name in [
        ('docs/X5-USER-GUIDE.md', 'USER-GUIDE.md'),
        ('docs/X5-VALIDATION.md', 'VALIDATION.md'),
        ('docs/X5-SERVICE-CAPABILITIES.md', 'SERVICE-CAPABILITIES.md'),
        ('docs/X5-MODULE-PROFILES.md', 'MODULE-PROFILES.md'),
        ('docs/X5-ENGLISH-SERVICE.md', 'ENGLISH-SERVICE.md'),
        ('docs/X5-CIC-SAVE-EVIDENCE.md', 'CIC-SAVE-EVIDENCE.md'),
        ('docs/X5-VTG-DPF-RESEARCH.md', 'VTG-DPF-RESEARCH.md'),
        ('docs/X5-DPF-GUIDE.md', 'DPF-GUIDE.md'),
        ('docs/X5-PERSONALISATION.md', 'PERSONALISATION.md'),
        ('docs/X5-COMFORT-CODING.md', 'COMFORT-CODING.md'),
        ('docs/X5-WORKBENCH.md', 'WORKBENCH.md'),
        ('docs/X5-POWERTRAIN.md', 'POWERTRAIN.md'),
        ('docs/X5-PREVENTIVE-MAINTENANCE.md', 'PREVENTIVE-MAINTENANCE.md'),
        ('docs/X5-MAINTENANCE-RULES.md', 'MAINTENANCE-RULES.md'),
        ('docs/X5-DIAGNOSTIC-EVIDENCE.md', 'DIAGNOSTIC-EVIDENCE.md'),
        ('docs/X5-REAL-CAR-VALIDATION.md', 'REAL-CAR-VALIDATION.md'),
        ('LICENSE', 'LICENSE.txt'),
        ('NOTICE-X5.md', 'NOTICE.md'),
        ('THIRD-PARTY-NOTICES.txt', 'THIRD-PARTY-NOTICES.txt'),
    ]:
        shutil.copy2(root / source, delivery / name)
    source_zip = delivery / f'BMW-X5-Diagnostic-Center-{version}-source.zip'
    files = [root / p for p in [
        'LICENSE', 'NOTICE-X5.md', 'THIRD-PARTY-NOTICES.txt', 'CONTRIBUTORS.md',
        'README.md', 'CHANGELOG.md', 'AGENTS.md', 'CONTRIBUTING.md', 'SECURITY.md',
        'package.json', 'package-lock.json', '.cargo/config.toml', '.gitignore',
        'database/recordings-schema.sql', 'database/recordings-sample.sql', 'database/maintenance-schema.sql',
        'scripts/maintenance_store.py', 'scripts/test_maintenance_store.py',
        'docs/X5-PREVENTIVE-MAINTENANCE-PLAN.md', 'docs/X5-PREVENTIVE-MAINTENANCE.md',
        'docs/X5-MAINTENANCE-RULES.md', 'docs/X5-DIAGNOSTIC-EVIDENCE.md', 'docs/X5-REAL-CAR-VALIDATION.md',
        'scripts/build-x5.ps1', 'scripts/package-x5.py',
        'scripts/inspect-cic-save.py', 'scripts/test_inspect_cic_save.py',
        'scripts/inspect-bmw-definitions.py', 'scripts/test_inspect_bmw_definitions.py',
        'scripts/bmw_coding_library.py', 'scripts/test_inspect_coding_library.py',
        'scripts/stage-x5-runtimes.ps1', 'scripts/library_workbench.py', 'scripts/factory_programs.py',
        'scripts/factory_profiles.json', 'scripts/factory_jobs.cjs', 'scripts/recording_store.py',
        'docs/X5-USER-GUIDE.md', 'docs/X5-AUDIT.md', 'docs/X5-VALIDATION.md',
        'docs/X5-LANGUAGE-RESEARCH.md', 'docs/X5-SERVICE-CAPABILITIES.md',
        'docs/X5-MODULE-PROFILES.md', 'docs/X5-ENGLISH-SERVICE.md',
        'docs/X5-CIC-SAVE-EVIDENCE.md', 'docs/X5-VTG-DPF-RESEARCH.md',
        'docs/X5-DPF-GUIDE.md', 'docs/X5-PERSONALISATION.md',
        'docs/X5-CODING-ENGINE.md',
        'docs/X5-COMFORT-CODING.md',
        'docs/X5-WORKBENCH.md',
        'docs/X5-POWERTRAIN.md',
    ]]
    for folder in ['src-tauri', 'x5-ui', 'x5-tests', 'vendor/bmweb']:
        for path in (root / folder).rglob('*'):
            if path.is_file() and not any(
                part.startswith('target') or part in ('gen', 'x5-runtime', '__pycache__')
                for part in path.relative_to(root).parts
            ):
                files.append(path)
    with zipfile.ZipFile(source_zip, 'w', zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in sorted(set(files)):
            archive.write(path, 'BMW-X5-Diagnostic-Center/' + path.relative_to(root).as_posix())
    with zipfile.ZipFile(source_zip) as archive:
        if archive.testzip() is not None:
            raise SystemExit('Source archive integrity check failed')
    artifacts = []
    for path in sorted(delivery.rglob('*')):
        relative = path.relative_to(delivery).as_posix()
        if path.is_file() and relative not in ['SHA256SUMS.txt', 'manifest.json']:
            artifacts.append({'file': relative, 'bytes': path.stat().st_size, 'sha256': sha256(path)})
    manifest = {
        'product': 'BMW X5 Diagnostic Center', 'version': version,
        'platform': 'Windows 10 x64', 'payload_machine': 'AMD64 (0x8664)',
        'built_utc': datetime.now(timezone.utc).isoformat(), 'license': 'GPL-3.0-or-later',
        'upstream': 'https://github.com/ohgeeceee/beemuu', 'upstream_base': 'c1ede90',
        'read_only': False, 'default_requests_read_only': True,
        'write_capabilities': ['cic_c1a_language_slot_2', 'cicr_master_copy', 'cicr_reference_crc',
                               'lmv84_ho_oil_service', 'lmv84_ordered_oil_service_restart',
                               'kmbi_e70_c03_digital_speed', 'kmbi_e70_c03_digital_speed_correction',
                               'kmbi_e70_c03_empty_bc_page', 'hkl_70_c13_remote_closing',
                               'ordered_comfort_module_restart', 'original_comfort_coding_restore',
                               'selected_module_fault_clear', 'cic_c1a_service_history',
                               'd73n57d0_same_spec_battery_registration'],
        'factory_baseline': True, 'factory_library_browse_and_offline_drafts': True,
        'reviewed_factory_draft_preparation': True, 'battery_and_cbs_evidence': True,
        'factory_job_replay_revision': 'e87138ce7e4a2ef9404c3c79e71d31ea7a3ff04b',
        'factory_sidecar_controls_vehicle_transport': False,
        'personal_data_package_included': bool(args.personal_ecu_folder),
        'personal_data_package_is_separate_from_installer_and_source': True,
        'fault_clear_implemented': True, 'battery_registration_implemented': True,
        'real_vehicle_battery_registration_tested': False, 'real_vehicle_cic_service_history_tested': False,
        'cbs_reset_implemented': False, 'sqlite_recording_archive': True,
        'powertrain_recording_presets': ['standard', 'engine', 'cold_drivetrain'],
        'dde_actual_target_measurements': True, 'egs_speed_temperature_converter_measurements': True,
        'egs_learned_clutch_pressure_corrections': True, 'live_gearbox_hydraulic_pressure': False,
        'timestamped_user_symptom_markers': True, 'transmission_adaptation_reset': False,
        'injector_smooth_running_enabled': False, 'powertrain_measurements_read_only': True,
        'real_vehicle_new_powertrain_measurements_tested': False,
        'vtg_oil_reset_implemented': True, 'forced_dpf_regeneration_implemented': False,
        'verified_n57_dpf_channels_implemented': True,
        'dpf_condition_panel_implemented': True, 'dpf_condition_panel_authorizes_regeneration': False,
        'obd_vehicle_speed_implemented': True, 'local_dashboard_preferences': True,
        'e70_cluster_reference_reads_implemented': True, 'e70_cluster_coding_write_implemented': True,
        'e70_cluster_capture_complete_backup': True, 'cic_wallpaper_coding_implemented': False,
        'kmbi_e70_c03_digital_speed_setting_read': True,
        'e70_comfort_coding_implemented': True, 'remote_tailgate_closing_c13_implemented': True,
        'digital_speed_c03_coding_implemented': True, 'comfort_coding_complete_backup': True,
        'comfort_coding_restore_implemented': True, 'real_vehicle_comfort_coding_tested': False,
        'owner_cluster_readback_enabled': True,
        'hkl_c13_identity_index_fallback': True, 'hkl_c13_index_verified_with_owner_capture': True,
        'real_vehicle_hkl_write_tested': False,
        'komb70_definition_sha256': 'eee7b30207d9b05a7b5e5d8ff1bfacf2a5c7c328b3cebb2da0e31200b8d11aa6',
        'local_ecu_library_prg_files': 1813, 'local_ecu_library_readable': 1811,
        'verification_basis': 'Owner-provided driver static analysis and synthetic tests; real-car validation pending',
        'real_vehicle_vtg_oil_service_tested': False, 'real_vehicle_n57_dpf_channels_tested': False,
        'real_vehicle_durable_save_tested': False,
        'real_vehicle_write_tested': False, 'real_vehicle_tested': False, 'owner_supplied_capture_regression': True, 'unsigned_local_build': True,
        'native_simulator_verified': True, 'native_gui_verified': False,
        'hkl_c03_reference_reads': True, 'hkl_c13_reference_reads': True,
        'hkl_remote_close_setting_read': True, 'hkl_remote_close_write_implemented': True,
        'cic_software_reference_read': True, 'cic_map_update_implemented': False,
        'cicr_definition_sha256': 'd52a4b3e41f33af822ccd017cf1eb6792c98d518719b7ebea620ad9d12a6ea0a',
        'cicr_prg_bundled': False, 'per_stage_journaling': True, 'save_only_recovery': True,
        'lmv84_definition_sha256': '492d7368084a7d6001d3c07f68b26168009d71b4a4c0cbd6a452c8fda3a5d817',
        'd73n57d0_definition_sha256': 'c19053fbb2f47f27708bdb8df035b76061967344372a4ebd3093626c2c6a2679',
        'proprietary_prg_files_bundled': False, 'arbitrary_job_execution': False,
        'lifetime_wear_reset_implemented': False, 'standalone_module_reset_implemented': False,
        'original_language': 'German', 'coding_backup_blocks': ['3000', '3001', '3002', '3003', '3004'],
        'backup_export_import': True, 'restore_requires_saved_original': True,
        'firmware_flashing_implemented': False, 'firmware_or_system_recovery_implemented': False,
        'offline_webview2_installer_included': True,
        'application_sha256': sha256(args.executable), 'artifacts': artifacts,
    }
    (delivery / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n', encoding='utf-8')
    sums = ''.join(f"{item['sha256']}  {item['file']}\n" for item in artifacts)
    sums += f"{sha256(delivery / 'manifest.json')}  manifest.json\n"
    (delivery / 'SHA256SUMS.txt').write_text(sums, encoding='utf-8')
    print(json.dumps({'delivery': str(delivery), 'artifacts': artifacts}, indent=2))


if __name__ == '__main__':
    main()
