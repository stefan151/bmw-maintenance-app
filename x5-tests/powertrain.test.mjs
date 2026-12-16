import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM} from 'jsdom';
import {channelDefinitions,formatReading} from '../x5-ui/model.mjs';
import {presetChannels,traceChannels,markerContext} from '../x5-ui/powertrain.mjs';

test('recording profiles and paired traces preserve channel units and unavailable states',()=>{
 const ids=p=>presetChannels(p,channelDefinitions).map(c=>c[0]);
 assert.equal(ids('standard').length,18);assert.equal(ids('engine').length,26);assert.equal(ids('cold_drivetrain').length,18);
 assert.ok(!ids('cold_drivetrain').includes('dpf_pressure'));assert.ok(ids('cold_drivetrain').includes('egs_sampled_slip'));
 assert.deepEqual(traceChannels('dde_rail_target'),['dde_rail_actual','dde_rail_target']);
 assert.deepEqual(traceChannels('rail'),['rail']);
 assert.equal(formatReading({id:'egs_converter',value:1}),'Controlled slip');assert.equal(formatReading({id:'egs_converter',value:null}),'—');
 assert.equal(formatReading({id:'egs_gear',value:0}),'Neutral');assert.equal(formatReading({id:'egs_gear',value:10}),'Reverse');assert.equal(formatReading({id:'egs_gear',value:255}),'—');
});
test('symptom context uses nearby observations and never carries stale values forward',()=>{
 const r=(id,timestamp_ms,value)=>({id,timestamp_ms,value});
 const s={samples:[{readings:[r('coolant',1000,26),r('egs_oil_temp',1000,30)]},{readings:[r('coolant',9500,65),r('egs_oil_temp',9500,null)]}]};
 const context=markerContext(s,{timestamp_ms:10000});assert.deepEqual(context,[r('coolant',9500,65)]);
 assert.deepEqual(markerContext(s,{timestamp_ms:30000}),[]);
 const historical=presetChannels('standard',channelDefinitions,s,true);assert.deepEqual(historical.map(r=>r[0]),['coolant','egs_oil_temp']);
});
test('desktop records the selected powertrain profile, local markers and read-only adaptations',async()=>{
 const dom=new JSDOM(fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8'),{url:'http://localhost/',pretendToBeVisual:true});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 let pending=null,calls=[];const at=Date.now();
 const s={schema:2,id:'123-1',started_at_ms:at,updated_at_ms:at,mode:'simulator',modules:[{address:18,name:'DDE',detected:true,faults:[]},{address:24,name:'EGS',detected:true,faults:[]}],samples:[],symptom_marks:[],notes:[]};
 const snapshot={connection:'connected',session:s,supported_pids:[]},clone=v=>structuredClone(v);
 window.__TAURI__={event:{listen:async()=>{}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);switch(name){
   case 'x5_snapshot':return clone(snapshot);case 'x5_ports':return [];case 'x5_save':return 'saved';case 'x5_cancel':pending?.();return;
   case 'x5_sample':{
    const sample={timestamp_ms:Date.now(),readings:[{id:'egs_gear',label:'Gear',unit:'',value:5,timestamp_ms:Date.now(),reason:'Synthetic',pid:null},{id:'dde_rail_actual',label:'Actual rail',unit:'bar',value:350,timestamp_ms:Date.now(),reason:'Synthetic',pid:null}]};s.samples.push(sample);
    if(s.samples.length>1)await new Promise(r=>{pending=r;});return clone(sample);
   }
   case 'x5_mark_symptom':s.symptom_marks.push({timestamp_ms:Date.now(),kind:args.kind});return clone(snapshot);
   case 'x5_transmission_adaptations':s.transmission_adaptations={at_ms:Date.now(),raw:'62 41 3A test',readings:[{id:'egs_fill_pressure_a',label:'Clutch A learned correction',unit:'mbar',value:-1}]};return clone(snapshot);
   default:throw Error('Unexpected native command '+name);
  }
 }}};
 const settle=async()=>{for(let i=0;i<10;i++)await new Promise(r=>setImmediate(r));};
 const find=text=>[...document.querySelectorAll('button')].find(b=>b.textContent===text);
 const click=async text=>{const b=find(text);assert.ok(b,text);assert.ok(!b.disabled,`${text} enabled`);b.click();await settle();};
 try{
  const app=await import('../x5-ui/app.mjs');await app.ready;document.querySelector('[data-page="live"]').click();await settle();
  const select=document.querySelector('[data-recording-preset]');select.value='cold_drivetrain';select.dispatchEvent(new window.Event('change'));await settle();
  await click('Read once');assert.deepEqual(calls.find(([n])=>n==='x5_sample')[1],{preset:'cold_drivetrain'});
  assert.match(document.body.textContent,/actual hydraulic line pressure is unavailable/i);assert.match(document.body.textContent,/Actual transmission gear/);
  await click('Read gearbox adaptations');assert.match(document.body.textContent,/Clutch A learned correction/);assert.match(document.body.textContent,/-1 mbar/);
  await click('Start recording');assert.equal(document.querySelector('[data-recording-preset]').disabled,true);assert.equal(find('Read gearbox adaptations').disabled,true);
  await click('Mark jerking');assert.ok(calls.some(([n,a])=>n==='x5_mark_symptom'&&a.kind==='jerk'));assert.equal(s.symptom_marks.length,1);
  await click('Stop recording');await settle();assert.ok(!find('Start recording').disabled);assert.equal(find('Mark jerking').disabled,true);
  assert.ok(!calls.some(([n])=>/apply|prepare|reset|flash|clear/.test(n)));
 }finally{pending?.();dom.window.dispatchEvent(new window.Event('beforeunload'));dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;}
});
