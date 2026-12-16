import test from 'node:test';import assert from 'node:assert/strict';import fs from 'node:fs';
const read=p=>fs.readFileSync(new URL('../'+p,import.meta.url),'utf8');
test('product bundles only the local dedicated UI with a restrictive network policy',()=>{const config=JSON.parse(read('src-tauri/tauri.conf.json'));assert.equal(config.build.frontendDist,'../x5-ui');assert.ok(!config.app.security.csp.includes('https:'));assert.equal(config.bundle.windows.webviewInstallMode.type,'offlineInstaller');const html=read('x5-ui/index.html');assert.ok(!/https?:\/\/|on(click|error|load)=/i.test(html));});
test('shipping IPC exposes only named guarded workflows and omits arbitrary commands',()=>{
 const lib=read('src-tauri/src/lib.rs');
 const names=[...lib.matchAll(/x5::(?:maintenance::)?(x5_\w+)/g)].map(m=>m[1]);
 assert.deepEqual(names.sort(),[
  'x5_ports','x5_connect','x5_disconnect','x5_cancel','x5_scan','x5_baseline',
  'x5_factory_library','x5_import_diagnostic_definitions','x5_read_module_diagnostics',
  'x5_workshop_read','x5_prepare_battery','x5_apply_battery',
  'x5_prepare_fault_clear','x5_apply_fault_clear','x5_inspect','x5_cic_software',
  'x5_prepare_language','x5_language_backups','x5_check_language','x5_export_language_backup',
  'x5_import_language_backup','x5_apply_language','x5_vtg_status','x5_prepare_vtg_oil','x5_apply_vtg_oil',
  'x5_prepare_coding','x5_apply_coding','x5_coding_backups','x5_export_coding_backup','x5_import_coding_backup',
  'x5_sample','x5_transmission_adaptations','x5_mark_symptom','x5_snapshot','x5_save','x5_history','x5_load','x5_import','x5_export','x5_maintenance',
 ].sort());
 assert.ok(!lib.includes('pub mod commands'));
 const protocol=read('src-tauri/src/protocol/mod.rs');
 assert.ok(!/pub fn (clear_dtcs|set_session|routine)/.test(protocol));
 const boundary=read('src-tauri/src/x5/mod.rs');
 assert.match(boundary,/feature:\s*crate::transport::comfort_coding::Feature/);
 assert.match(boundary,/replacement_confirmed:\s*bool/);
 assert.ok(!/pub async fn x5_\w*(raw|send_job|flash|unlock)/.test(boundary));
});
test('transport has a second policy check before its first serial write',()=>{const text=read('src-tauri/src/transport/kdcan.rs').replace(/\s/g,'');assert.ok(text.indexOf('readonly::permitted_for_vehicle')<text.indexOf('self.port.write_all')&&text.indexOf('.consume(')<text.indexOf('self.port.write_all'));assert.ok(text.includes('echo!=frame'));assert.ok(text.includes('Self::receive_complete'));assert.match(read('src-tauri/src/transport/kdcan.rs'),/Response source\/target does not match/);});
