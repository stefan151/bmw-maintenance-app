// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import {mkdtempSync,copyFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {spawnSync} from 'node:child_process';
import test from 'node:test';
import {JSDOM} from 'jsdom';
import {createMaintenanceView} from '../x5-ui/maintenance-view.mjs';
import {simulatedReports} from '../x5-ui/maintenance-simulator.mjs';

test('maintenance UI saves profiles, links a report, renders historical evidence and stores service records',async()=>{
 const dir=mkdtempSync(join(tmpdir(),'x5-ui-'));
 const helper=join(dir,'maintenance_store.py');
 copyFileSync(new URL('../scripts/maintenance_store.py',import.meta.url),helper);
 copyFileSync(new URL('../database/maintenance-schema.sql',import.meta.url),join(dir,'maintenance-schema.sql'));
 const dom=new JSDOM('<main></main>');
 globalThis.window=dom.window;
 globalThis.document=dom.window.document;
 const calls=[],errors=[];
 const report={...simulatedReports('highway')[0],id:'123-2'};
 const api=async (name,args)=>{
  calls.push(name);
  if(name==='x5_history')return [{...report,samples:report.samples.length}];
  if(name==='x5_load'){
   assert.equal(args.id,report.id);
   return report;
  }
  assert.equal(name,'x5_maintenance');
  const request=structuredClone(args.request);
  if(request.action==='attach')request.report={id:report.id,mode:report.mode,started_at_ms:report.started_at_ms};
  const native=spawnSync('python',[helper,join(dir,'store.sqlite3')],{encoding:'utf8',input:JSON.stringify(request)});
  assert.equal(native.status,0,native.stderr);
  return JSON.parse(native.stdout);
 };
 const settle=async()=>{for(let i=0;i<9;i++)await new Promise(r=>setImmediate(r));};
 const click=async label=>{
  const button=[...document.querySelectorAll('button')].find(e=>e.textContent===label);
  assert.ok(button,label);button.click();await settle();
 };
 const field=(name,value)=>{const input=document.querySelector(`[name="${name}"]`);assert.ok(input,name);input.value=value;};
 try{
  createMaintenanceView(api,(e,isError)=>{if(isError)errors.push(e);})(document.querySelector('main'));
  await settle();
  field('name','<script>private-name</script>');field('provenance','simulator');
  await click('Create profile');
  assert.equal(document.querySelectorAll('script').length,0);
  assert.match(document.body.textContent,/Simulator profile/);
  await click('Configuration');
  field('km','200000');await click('Save odometer');
  assert.match(document.body.textContent,/200.000|200,000/);
  await click('Load saved report list');
  await click('Associate report');
  await click('Diagnostic evidence');
  await click('Analyse saved reports');
  assert.match(document.body.textContent,/1 saved report analysed/);
  assert.match(document.body.textContent,/1 completed/);
  await click('Service history');
  field('km','200000');field('notes','Synthetic evidence');await click('Record completed service');
  assert.match(document.body.textContent,/Synthetic evidence/);
  assert.equal(document.querySelectorAll('script').length,0);
  assert.equal(errors.length,0,errors.join('; '));
  assert.ok(calls.every(name=>['x5_maintenance','x5_history','x5_load'].includes(name)));
 }finally{
  dom.window.close();delete globalThis.window;delete globalThis.document;
  rmSync(dir,{recursive:true,force:true});
 }
});
