import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM} from 'jsdom';

test('existing English requires its original backup and a separate reviewed save confirmation',async()=>{
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 const s={id:'123-4',mode:'simulator',started_at_ms:1,updated_at_ms:1,modules:[],samples:[],traffic:[],notes:[],language_actions:[],identities:[],module_details:[]};
 let snap={connection:'connected',session:s,supported_pids:[],language_plan:null};const calls=[];
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);
  if(name==='x5_snapshot')return structuredClone(snap);
  if(name==='x5_ports')return [];
  if(name==='x5_language_backups')return [{id:'123-1',created_at_ms:1,mode:'simulator',path:'original.json',sha256:'a'.repeat(64),label:'Original German'}];
  if(name==='x5_prepare_language'){
   assert.deepEqual(args,{direction:'finalize_english',backupId:'123-1'});
   snap.language_plan={id:'123-5',direction:args.direction,summary:'Save existing English',confirmation:'SAVE ENGLISH',offset:11,before:2,after:2,changed_bytes:0,working_write_required:false,ecu_supply_v:14,backup_path:'before-save.json',restore_source_id:'123-1',expires_at_ms:Date.now()+120000,source:'CICR definition'};
   return structuredClone(snap);
  }
  if(name==='x5_apply_language'){
   assert.deepEqual(args,{id:'123-5',confirmation:'SAVE ENGLISH',stablePowerConfirmed:true});
   snap.language_plan=null;
   s.language_actions.push({timestamp_ms:1,status:'save_acknowledged_read_back',message:'Check after normal shutdown.',backup_path:'before-save.json',steps:[{name:'master_copy',timestamp_ms:1,status:'acknowledged',response:'71 62'},{name:'reference_crc',timestamp_ms:1,status:'acknowledged',response:'71 63'}]});
   return structuredClone(snap);
  }
  throw Error('Unexpected '+name);
 }}};
 const settle=async()=>{for(let i=0;i<8;i++)await new Promise(r=>setImmediate(r));};
 const button=t=>[...document.querySelectorAll('button')].find(b=>b.textContent===t);
 const app=await import('../x5-ui/app.mjs');await app.ready;document.querySelector('[data-page="workshop"]').click();await settle();
 assert.equal(button('Prepare save existing English'),undefined);
 button('Find original German backups').click();await settle();button('Prepare save existing English').click();await settle();
 assert.match(document.body.textContent,/No working-block rewrite/);
 const apply=button('Apply reviewed language change'),input=document.querySelector('[aria-label="Language operation confirmation"]'),check=document.querySelector('#content input[type="checkbox"]');
 assert.equal(apply.disabled,true);input.value='ENABLE ENGLISH';input.dispatchEvent(new window.Event('input'));check.checked=true;check.dispatchEvent(new window.Event('change'));assert.equal(apply.disabled,true);
 input.value='SAVE ENGLISH';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,false);apply.click();await settle();
 assert.match(document.body.textContent,/reference_crc · acknowledged/);
 assert.match(document.getElementById('notification').textContent,/not yet verified/);
 assert.equal(calls.filter(([n])=>n==='x5_apply_language').length,1);
 dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
