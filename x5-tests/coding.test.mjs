import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM,VirtualConsole} from 'jsdom';

test('comfort coding prepares without writing, requires exact review, and retains uncertain outcomes',async()=>{
 const errors=[],vc=new VirtualConsole();vc.on('jsdomError',e=>errors.push(e.message));
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true,virtualConsole:vc});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 const now=Date.now(),calls=[],s={id:'123-4',mode:'simulator',started_at_ms:now,updated_at_ms:now,modules:[],samples:[],traffic:[],notes:[],identities:[],module_details:[],coding_actions:[]};
 const snap={connection:'connected',session:s,supported_pids:[],language_plan:null,vtg_plan:null,coding_plan:null};let lostAck=true,expired=false;
 const backup={id:'123-5',feature:'digital_speed',timestamp_ms:now,mode:'simulator',label:'Complete original KMBI_E70.C03 coding',path:'coding-backups/123-5.json',sha256:'a'.repeat(64)};
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);
  if(name==='x5_snapshot')return structuredClone(snap);
  if(name==='x5_ports')return [];
  if(name==='x5_coding_backups')return [backup];
  if(name==='x5_cancel'){snap.coding_plan=null;return;}
  if(name==='x5_prepare_coding'){
   const digital=args.feature==='digital_speed';
   snap.coding_plan={id:'123-6',feature:args.feature,direction:args.direction,summary:args.direction==='restore_original'?'Restore original comfort coding':digital?'Enable digital speed':'Enable remote tailgate closing',confirmation:args.direction==='restore_original'?'RESTORE COMFORT CODING':digital?'ENABLE DIGITAL SPEED':'ENABLE REMOTE CLOSE',definition:digital?'KMBI_E70.C03':'HKL_70.C13',target:digital?96:107,block:digital?12288:12304,changes:[{offset:1,before:173,after:175,purpose:'Selected comfort setting'},{offset:0,before:5,after:7,purpose:'Required module checksum'}],backup_id:backup.id,backup_path:backup.path,backup_sha256:backup.sha256,ecu_supply_v:13.8,mode:'simulator',expires_at_ms:expired?now-1:Date.now()+120000};
   return structuredClone(snap);
  }
  if(name==='x5_apply_coding'){
   assert.equal(args.id,'123-6');assert.equal(args.conditionsConfirmed,true);assert.equal(args.confirmation,snap.coding_plan.confirmation);
   snap.coding_plan=null;
   s.coding_actions.push({id:'123-6',feature:'digital_speed',status:lostAck?'stopped_check_outcome':'verified_after_restart',message:lostAck?'Write acknowledgement lost. Original backup retained; no automatic retry.':'Write and restart acknowledged; full coding verified.',backup_id:backup.id,timestamp_ms:now,steps:[{name:'block_write',status:'intent_logged'}]});
   if(lostAck)throw Error('Write acknowledgement lost');return structuredClone(snap);
  }
  throw Error('Unexpected '+name);
 }}};
 const settle=async()=>{for(let n=0;n<8;n++)await new Promise(r=>setImmediate(r));};
 const click=async label=>{const b=[...document.querySelectorAll('button')].find(b=>b.textContent===label);assert.ok(b,label);b.click();await settle();};
 const app=await import('../x5-ui/app.mjs?comfort-coding');await app.ready;
 document.querySelector('[data-page="customize"]').click();await settle();
 assert.equal(calls.some(([n])=>n.includes('prepare')||n.includes('apply')),false);
 await click('Prepare digital speed');assert.equal(calls.filter(([n])=>n==='x5_apply_coding').length,0);
 assert.match(document.body.textContent,/Original coding saved|original coding saved/);
 let apply=document.querySelector('[data-coding-apply]'),check=document.querySelector('[aria-label="Comfort coding parked power and backup conditions"]'),input=document.querySelector('[aria-label="Comfort coding confirmation"]');
 assert.equal(apply.disabled,true);input.value='wrong';input.dispatchEvent(new window.Event('input'));check.checked=true;check.dispatchEvent(new window.Event('change'));assert.equal(apply.disabled,true);
 input.value='ENABLE DIGITAL SPEED';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,false);
 apply.click();await settle();assert.equal(calls.filter(([n])=>n==='x5_apply_coding').length,1);
 assert.match(document.body.textContent,/stopped_check_outcome/);assert.match(document.body.textContent,/Original backup retained/);
 assert.equal(document.querySelector('[data-coding-apply]'),null);
 await click('Prepare remote tailgate closing');assert.equal(calls.at(-1)[0],'x5_prepare_coding');assert.equal(calls.at(-1)[1].feature,'remote_tailgate_closing');
 await click('Discard comfort-coding plan');assert.equal(document.querySelector('[data-coding-apply]'),null);
 await click('Find original comfort-coding backups');
 await click('Prepare original comfort-coding restore');assert.deepEqual(calls.at(-1)[1],{feature:'digital_speed',direction:'restore_original',backupId:'123-5'});
 lostAck=false;apply=document.querySelector('[data-coding-apply]');check=document.querySelector('[aria-label="Comfort coding parked power and backup conditions"]');input=document.querySelector('[aria-label="Comfort coding confirmation"]');
 check.checked=true;check.dispatchEvent(new window.Event('change'));input.value='RESTORE COMFORT CODING';input.dispatchEvent(new window.Event('input'));apply.click();await settle();
 assert.match(document.body.textContent,/verified_after_restart/);assert.equal(calls.filter(([n])=>n==='x5_apply_coding').length,2);
 expired=true;await click('Prepare digital speed');check=document.querySelector('[aria-label="Comfort coding parked power and backup conditions"]');input=document.querySelector('[aria-label="Comfort coding confirmation"]');check.checked=true;input.value='ENABLE DIGITAL SPEED';input.dispatchEvent(new window.Event('input'));assert.equal(document.querySelector('[data-coding-apply]').disabled,true);
 assert.deepEqual(errors,[]);dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
