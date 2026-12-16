// SPDX-License-Identifier: GPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM} from 'jsdom';
import {chartPoints,formatReading} from '../x5-ui/model.mjs';

test('cached DPF acquisitions are not plotted as new samples and missing status is never No',()=>{
 const sample=(t,v)=>({timestamp_ms:t+1000,readings:[{id:'dpf_regen',timestamp_ms:t,value:v}]});
 assert.deepEqual(chartPoints([sample(100,0),sample(100,0),sample(200,null),sample(300,1)],'dpf_regen'),[{t:100,v:0},{t:200,v:null},{t:300,v:1}]);
 assert.equal(formatReading({id:'dpf_regen',value:null}),'—');
 assert.equal(formatReading({id:'dpf_regen',value:0}),'No');
 assert.equal(formatReading({id:'dpf_regen',value:1}),'Yes');
 assert.equal(formatReading({id:'dpf_regen',value:255}),'255');
});
for(const fail of [false,true])test(`VTG oil service requires review and records ${fail?'an uncertain failure without retry':'both acknowledged steps'}`,async()=>{
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 const s={id:'123-4',mode:'simulator',started_at_ms:1,updated_at_ms:1,modules:[],samples:[],traffic:[],notes:[],language_actions:[],vtg_actions:[],identities:[],module_details:[]};
 const snap={connection:'connected',session:s,supported_pids:[],language_plan:null,vtg_plan:null};const calls=[];
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);
  if(name==='x5_snapshot')return structuredClone(snap);
  if(name==='x5_ports')return [];
  if(name==='x5_prepare_vtg_oil'){
   snap.vtg_plan={id:'123-5',summary:'Oil-service integrators and ordered restart',confirmation:'RESET VTG OIL',record_path:'before.json',record_sha256:'a'.repeat(64),ecu_supply_v:14,expires_at_ms:Date.now()+120000};
   return structuredClone(snap);
  }
  if(name==='x5_apply_vtg_oil'){
   assert.deepEqual(args,{id:'123-5',confirmation:'RESET VTG OIL',oilChangedAndPowerConfirmed:true});
   snap.vtg_plan=null;
   s.vtg_actions.push({id:'123-5',timestamp_ms:1,status:fail?'unverified_attempt':'acknowledged_read_back',message:fail?'Lost acknowledgement. No automatic retry.':'Counters verified; lifetime unchanged.',record_path:'before.json',record_sha256:'a'.repeat(64),steps:[{name:'ho_integrators',timestamp_ms:1,status:'acknowledged',response:'71 20'},...fail?[]:[{name:'service_restart',timestamp_ms:1,status:'acknowledged',response:'51'}]]});
   if(fail){snap.connection='disconnected';throw Error('Lost acknowledgement. No automatic retry.');}
   return structuredClone(snap);
  }
  throw Error('Unexpected '+name);
 }}};
 const settle=async()=>{for(let i=0;i<8;i++)await new Promise(r=>setImmediate(r));};
 const button=t=>[...document.querySelectorAll('button')].find(b=>b.textContent===t);
 const app=await import(`../x5-ui/app.mjs?vtg-${fail}`);await app.ready;document.querySelector('[data-page="workshop"]').click();await settle();
 assert.equal(button('Apply reviewed VTG oil service'),undefined);
 button('Prepare transfer-case oil service').click();await settle();
 const apply=button('Apply reviewed VTG oil service'),input=document.querySelector('[aria-label="VTG oil service confirmation"]'),check=input.closest('article').querySelector('input[type="checkbox"]');
 assert.equal(apply.disabled,true);input.value='RESET VTG OIL';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,true);
 check.checked=true;check.dispatchEvent(new window.Event('change'));assert.equal(apply.disabled,false);
 input.value='RESET ALL';input.dispatchEvent(new window.Event('input'));assert.equal(apply.disabled,true);
 input.value='RESET VTG OIL';input.dispatchEvent(new window.Event('input'));apply.click();apply.click();await settle();
 assert.equal(calls.filter(([n])=>n==='x5_apply_vtg_oil').length,1);
 assert.match(document.body.textContent,fail?/unverified_attempt/:/service_restart · acknowledged/);
 if(fail)assert.equal(button('Prepare transfer-case oil service').disabled,true);
 dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
