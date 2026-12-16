import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import { JSDOM } from 'jsdom';

test('baseline, staged factory settings and module diagnostics use the desktop commands', async () => {
  const html = fs.readFileSync(new URL('../x5-ui/index.html', import.meta.url), 'utf8');
  const dom = new JSDOM(html, { url: 'http://localhost/', pretendToBeVisual: true });
  globalThis.window = dom.window;
  globalThis.document = dom.window.document;
  globalThis.requestAnimationFrame = () => 0;
  const now = Date.now();
  const calls = [];
  const session = {
    id: '23-42', mode: 'simulator', started_at_ms: now, updated_at_ms: now,
    modules: [], identities: [], module_details: [], factory_reads: [], samples: [], traffic: [],
  };
  const snapshot = { connection: 'connected', session, supported_pids: [] };
  const view = {
    sha256: 'f'.repeat(64), module_count: 1, function_count: 1, report_mode: 'simulator',
    definitions: [{ name: 'CIC.C1A', matched: true }],
    summary: { address: 99, definition: 'CIC.C1A', captured_blocks: 5, expected_blocks: 5, missing_blocks: [] },
    fields: [{
      name: 'SERVICE_HISTORY', label: 'iDrive service history', detail: 'Show the service screen.',
      block: '3000', offset: 22, current: 'nicht_aktiv', options: ['aktiv','nicht_aktiv'], draftable: true,
    }], total: 1,
  };
  window.__TAURI__ = { core: { invoke: async (name, args) => {
    calls.push([name,args]);
    if (name === 'x5_snapshot') return structuredClone(snapshot);
    if (name === 'x5_ports') return [];
    if (name === 'x5_baseline') {
      session.modules = [{ name: 'CIC', address: 99, detected: true, faults: [], description: 'iDrive' }];
      session.updated_at_ms++;
      return structuredClone(snapshot);
    }
    if (name === 'x5_factory_library') {
      if (args.request.action === 'browse') return structuredClone(view);
      assert.equal(args.request.action, 'draft');
      assert.deepEqual(Object.fromEntries(Object.entries(args.request.edits)), { 'CIC.C1A': ['SERVICE_HISTORY=aktiv'] });
      return { drafts: [{ report_id: session.id, definition: 'CIC.C1A', definition_sha256: 'a'.repeat(64),
        snapshot_sha256: 'b'.repeat(64), missing_coding_blocks: [],
        selections: [{ function: 'SERVICE_HISTORY', parameter: 'aktiv' }],
        changes: [{ block: '3000', before: '00', after: '10', changed_offsets: [22], after_sha256: 'c'.repeat(64) }] }] };
    }
    if (name === 'x5_prepare_coding') {
      assert.equal(args.feature, 'cic_service_history');
      assert.deepEqual(args.draft, {report_id: session.id, definition_sha256: 'a'.repeat(64),
        snapshot_sha256: 'b'.repeat(64), after_sha256: 'c'.repeat(64)});
      snapshot.coding_plan = { id: '99-1', summary: 'Enable iDrive service-history menu', feature: args.feature,
        definition: 'CIC.C1A', target: 99, block: 0x3000, mode: 'simulator', changes: [], ecu_supply_v: 14,
        backup_id: '99-1', backup_path: 'backup.json', backup_sha256: 'd'.repeat(64),
        confirmation: 'ENABLE IDRIVE SERVICE HISTORY', expires_at_ms: now + 120000 };
      session.updated_at_ms++;
      return structuredClone(snapshot);
    }
    if (name === 'x5_apply_coding') {
      assert.deepEqual(args, { id: '99-1', confirmation: 'ENABLE IDRIVE SERVICE HISTORY', conditionsConfirmed: true });
      snapshot.coding_plan = null;
      session.updated_at_ms++;
      session.coding_actions = [{ message: 'CIC saved and read-back verified' }];
      view.fields[0].current = 'aktiv';
      return structuredClone(snapshot);
    }
    if (name === 'x5_read_module_diagnostics') {
      assert.equal(args.address, 99);
      session.factory_reads = [{ address: 99, profile: 'CICR', at_ms: now, complete: true,
        observations: [{ label: 'iDrive network device count', job: 'STATUS_GATEWAY_MOST_DEVICE_COUNT',
          timestamp_ms: now, request: '21 50', response: '61 50 04', results: [{ STAT_MOST_DEVICE_COUNT: 4 }] }] }];
      return structuredClone(snapshot);
    }
    throw Error('Unexpected command ' + name);
  } } };
  const settle = async () => { for (let i = 0; i < 10; i++) await new Promise(resolve => setImmediate(resolve)); };
  const click = async text => {
    const button = [...document.querySelectorAll('button')].find(b => b.textContent === text);
    assert.ok(button && !button.disabled, text);
    button.click();
    await settle();
  };
  try {
    const app = await import('../x5-ui/app.mjs?factory-workbench');
    await app.ready;
    document.querySelector('[data-page="factory"]').click();
    await settle();
    await click('Read my vehicle configuration');
    const option = document.querySelector('[aria-label="Staged value for SERVICE_HISTORY"]');
    assert.ok(option);
    option.value = 'aktiv';
    option.dispatchEvent(new window.Event('change'));
    await click('Preview changes');
    assert.match(document.body.textContent, /Proposed: 10/);
    assert.ok(!calls.some(([name]) => name.startsWith('x5_apply_')));
    await click('Prepare CIC.C1A change');
    const confirmation = document.querySelector('[aria-label="Comfort coding confirmation"]');
    const conditions = document.querySelector('[aria-label="Comfort coding parked power and backup conditions"]');
    const apply = document.querySelector('[data-coding-apply]');
    assert.ok(apply.disabled);
    confirmation.value = 'ENABLE IDRIVE SERVICE HISTORY';
    confirmation.dispatchEvent(new window.Event('input'));
    assert.ok(apply.disabled);
    conditions.checked = true;
    conditions.dispatchEvent(new window.Event('change'));
    await click('Apply reviewed comfort coding');
    assert.match(document.body.textContent, /CIC saved and read-back verified/);
    document.querySelector('[data-page="modules"]').click();
    await click('Open module');
    await click('Read factory diagnostics');
    assert.match(document.body.textContent, /Network devices4/);
    assert.match(document.body.textContent, /61 50 04/);
  } finally {
    dom.window.close();
    delete globalThis.window;
    delete globalThis.document;
    delete globalThis.requestAnimationFrame;
  }
});
