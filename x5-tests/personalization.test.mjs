// SPDX-License-Identifier: GPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM,VirtualConsole} from 'jsdom';
import {displayedSpeed,normalizePreferences} from '../x5-ui/customization.mjs';
import {channelDefinitions} from '../x5-ui/model.mjs';
test('desktop speed keeps units and unknown values separate from actual zero',()=>{
 assert.equal(displayedSpeed({value:0,unit:'km/h'},'mph'),0);
 assert.equal(displayedSpeed({value:160.9344,unit:'km/h'},'mph'),100);
 for(const value of [null,undefined,NaN,Infinity])assert.equal(displayedSpeed({value,unit:'km/h'},'km/h'),null);
 assert.equal(displayedSpeed({value:30,unit:'rpm'},'km/h'),null);
 const p=normalizePreferences({theme:'<script>',pinned:['rpm','rpm','unknown','speed']},channelDefinitions);assert.equal(p.theme,'midnight');assert.deepEqual(p.pinned,['rpm']);
});
test('dashboard preferences send no vehicle writes and E70 cluster capture remains read-only',async()=>{
 const uiErrors=[],virtualConsole=new VirtualConsole();virtualConsole.on('jsdomError',e=>uiErrors.push(e.message));
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true,virtualConsole});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 const ts=Date.now(),s={id:'123-4',mode:'simulator',started_at_ms:ts,updated_at_ms:ts,modules:[],samples:[{timestamp_ms:ts,readings:[{id:'speed',pid:13,unit:'km/h',value:80,timestamp_ms:ts}]}],traffic:[],notes:[],language_actions:[],vtg_actions:[],identities:[],module_details:[]};
 const snap={connection:'connected',session:s,supported_pids:[13],language_plan:null,vtg_plan:null},calls=[];
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);
  if(name==='x5_snapshot')return structuredClone(snap);
  if(name==='x5_ports')return [];
  if(name==='x5_cic_software') {
   s.cic_software={identity:{part_number:'9000001',coding_index:26},version:{label:'CIC HMI version',value:'SIM HMI',request:'21 81',response:'61 81 01'}};
   return structuredClone(snap);
  }
  if(name==='x5_inspect'){
   if(args.address===0x6B) {
    assert.equal(args.coding,true);
    s.identities.push({address:0x6B,profile:'HKL_70',part_number:'7317419',coding_index:19});
    s.module_details.push({address:0x6B,started_at_ms:ts,finished:false,stop_reason:'Block length mismatch',items:[
     {label:'Tailgate coding block 3010',value:'Remote tailgate closing: Disabled (TASTER_FBD)',request:'22 30 10',response:'62 30 10 00'},
    ]});
    throw Error('Partial capture');
   }
   assert.deepEqual(args,{address:96,coding:true});
   s.identities=[{address:96,profile:'KOMB70',part_number:'9231324',coding_index:3}];
   s.module_details=[{address:96,started_at_ms:ts,finished:true,items:[
    {label:'Coding index',value:'0x03',request:'1A 9B',response:'5A 9B 03'},
    {label:'Instrument-cluster coding block 3000',value:'Digital speed page: Disabled (BC_DIGITAL_V)',request:'22 30 00',response:'62 30 00 00 00'},
   ]}];
   return structuredClone(snap);
  }
  throw Error('Unexpected '+name);
 }}};
 const settle=async()=>{for(let i=0;i<8;i++)await new Promise(r=>setImmediate(r));};
 const app=await import('../x5-ui/app.mjs?personalization');await app.ready;
 document.querySelector('[data-page="live"]').click();await settle();
 assert.equal(document.querySelector('.speed-number').textContent,'80');
 const theme=document.querySelector('[aria-label="Application colour theme"]');theme.value='amber';theme.dispatchEvent(new window.Event('change'));assert.equal(document.documentElement.dataset.theme,'amber');
 const units=document.querySelector('[aria-label="Desktop speed unit"]');units.value='mph';units.dispatchEvent(new window.Event('change'));await settle();assert.equal(document.querySelector('.speed-unit').textContent,'mph');assert.equal(document.querySelector('.speed-number').textContent,'49.71');
 assert.equal(JSON.parse(window.localStorage.getItem('x5-workspace-v1')).speedUnit,'mph');
 assert.deepEqual(calls.filter(([n])=>!['x5_snapshot','x5_ports'].includes(n)),[]);
 document.querySelector('[data-page="customize"]').click();await settle();
 const read=[...document.querySelectorAll('button')].find(b=>b.textContent==='Read cluster identity + coding reference');read.click();await settle();
 assert.match(document.body.textContent,/KOMB70/);assert.match(document.body.textContent,/KMBI_E70.C03/);
 assert.match(document.body.textContent,/Digital speed page: Disabled/);
 assert.equal(calls.filter(([n])=>n==='x5_inspect').length,1);
 const clickLabel=label=>[...document.querySelectorAll('button')].find(b=>b.textContent===label).click();
 clickLabel('Read tailgate coding reference');await settle();
 assert.match(document.body.textContent,/HKL_70\.C13/);
 assert.match(document.body.textContent,/Remote tailgate closing: Disabled/);
 assert.match(document.body.textContent,/Block length mismatch/);
 clickLabel('Read CIC software reference');await settle();
 assert.match(document.body.textContent,/SIM HMI/);
 assert.equal(calls.filter(([n])=>n==='x5_cic_software').length,1);
 assert.ok(!calls.some(([n])=>n.includes('apply')));
 assert.equal([...document.querySelectorAll('button')].some(b=>/enable digital|apply coding/i.test(b.textContent)),false);
 assert.deepEqual(uiErrors,[]);
 dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
