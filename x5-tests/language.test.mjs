import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM} from 'jsdom';
test('English and original German restore require review; uncertain failure is recorded without retry',async()=>{
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 const s={id:'123-7',mode:'simulator',started_at_ms:1,updated_at_ms:1,modules:[],samples:[],traffic:[],notes:[],language_actions:[],identities:[],module_details:[]};
 let snap={connection:'connected',session:s,supported_pids:[],language_plan:null},calls=[],fail=false,serial=0;
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);
  switch(name){
   case 'x5_snapshot':return structuredClone(snap);case 'x5_ports':return [];
   case 'x5_language_backups':return [{id:'123-7-8',created_at_ms:1,mode:'simulator',path:'local original German backup',sha256:'a'.repeat(64),label:'Original German coding'}];
   case 'x5_export_language_backup':assert.equal(args.id,'123-7-8');return 'backup-copy.json';
   case 'x5_import_language_backup':return '123-7-8';
   case 'x5_check_language':assert.equal(args.id,'123-7-8');snap.language_plan=null;s.language_checks=[{timestamp_ms:1,state:'original_coding_observed',message:'Original French slot value observed. Read-only comparison.',backup_id:args.id,backup_sha256:'a'.repeat(64),differences:[]}];return structuredClone(snap);
   case 'x5_prepare_language':if(args.direction==='restore_original')assert.equal(args.backupId,'123-7-8');snap.language_plan={id:`plan-${++serial}`,summary:args.direction==='restore_original'?'Restore saved original German coding':'Replace French with English UK',confirmation:args.direction==='restore_original'?'RESTORE ORIGINAL':'ENABLE ENGLISH',direction:args.direction,restore_source_id:args.backupId,offset:11,before:6,after:2,changed_bytes:1,ecu_supply_v:14,backup_path:'local before-change backup',source:'Reference-based test fixture',expires_at_ms:Date.now()+120000};return structuredClone(snap);
   case 'x5_apply_language':assert.equal(args.confirmation,snap.language_plan.confirmation);assert.equal(args.stablePowerConfirmed,true);assert.equal(args.id,snap.language_plan.id);snap.language_plan=null;s.language_actions.push({timestamp_ms:1,status:fail?'unverified_attempt':'verified_read_back',message:fail?'No automatic retry':'One byte verified',backup_path:'local original backup'});if(fail){snap.connection='disconnected';throw Error('Read-back could not be verified');}return structuredClone(snap);
   default:throw Error('Unexpected command '+name);
  }
 }}};
 const settle=async()=>{for(let n=0;n<8;n++)await new Promise(r=>setImmediate(r));};
 const button=t=>[...document.querySelectorAll('button')].find(b=>b.textContent===t);
 const app=await import('../x5-ui/app.mjs');await app.ready;
 document.querySelector('[data-page="workshop"]').click();await settle();
 for(const [failing,restoring] of [[false,false],[false,true],[true,false]]){
  fail=failing;
  if(restoring){button('Find original German backups').click();await settle();assert.equal(document.querySelector('[aria-label="Original German coding backup"]').value,'123-7-8');button('Export original backup copy').click();await settle();assert.match(document.getElementById('notification').textContent,/adjacent .sha256 file/);button('Import original backup copy').click();await settle();assert.ok(!button('Prepare restore French'));button('Prepare restore original German coding').click();}
  else button('Prepare English (UK)').click();await settle();
  const apply=button('Apply reviewed language change');assert.equal(apply.disabled,true);
  const check=document.querySelector('#content input[type="checkbox"]'),input=document.querySelector('[aria-label="Language operation confirmation"]');
  check.checked=true;check.dispatchEvent(new window.Event('change'));assert.equal(apply.disabled,true);
  input.value='wrong';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,true);
  input.value=restoring?'RESTORE ORIGINAL':'ENABLE ENGLISH';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,false);
  apply.click();await settle();
  if(!failing)assert.match(document.getElementById('notification').textContent,/Persistence after shutdown is not yet verified/);
  if(restoring){button('Check current coding against original (read-only)').click();await settle();}
 }
 assert.equal(calls.filter(([n])=>n==='x5_apply_language').length,3);
 assert.equal(calls.filter(([n])=>n==='x5_check_language').length,1);
 assert.equal(calls.filter(([n])=>n==='x5_apply_language').length,3,'comparison must not submit a write');
 assert.match(document.body.textContent,/Original French slot value observed/);
 assert.match(document.body.textContent,/preserves German slot 1 and master/);
 assert.match(document.body.textContent,/not firmware or system images/);
 assert.match(document.body.textContent,/unverified_attempt/);assert.match(document.getElementById('notification').textContent,/could not be verified/);
 assert.match(document.body.textContent,/Immediate read-back only/);
 assert.match(document.body.textContent,/earlier preview could revert after shutdown/);
 assert.equal(button('Prepare English (UK)').disabled,true);
 assert.equal(button('Check current coding against original (read-only)').disabled,true);
 dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
