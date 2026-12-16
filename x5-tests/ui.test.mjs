import test from 'node:test';
import assert from 'node:assert/strict';
import fs from 'node:fs';
import {JSDOM} from 'jsdom';
test('desktop workflow, hostile response text, missing readings and disconnect recovery',async()=>{
 const html=fs.readFileSync(new URL('../x5-ui/index.html',import.meta.url),'utf8');
 const dom=new JSDOM(html,{url:'http://localhost/',pretendToBeVisual:true});
 globalThis.window=dom.window;globalThis.document=dom.window.document;globalThis.requestAnimationFrame=()=>0;
 let calls=[],listeners={},failSample=false,delaySample=false,pendingReject=null;
 const s={schema:1,id:'123-1',started_at_ms:1700000000000,updated_at_ms:1700000000000,mode:'simulator',requested_vehicle:'E70 owner supplied',identification_note:'SIMULATED E90',vin:null,modules:[],samples:[],traffic:[],notes:[]};
 let snapshot={connection:'disconnected',session:s,supported_pids:[]};
 const clone=x=>structuredClone(x);
 window.__TAURI__={event:{listen:async(n,f)=>{listeners[n]=f;}},core:{invoke:async(name,args)=>{
  calls.push([name,args]);switch(name){case 'x5_snapshot':return clone(snapshot);case 'x5_ports':return [{name:'COM7',product:'USB serial',suspected_adapter:true}];
   case 'x5_connect':snapshot.connection='connected';s.mode=args.kind;s.vin=args.kind==='simulator'?'WBAVA31050NL12345':null;s.vin_suffix=args.kind==='vehicle'?'Z123456':null;s.modules=[];return clone(snapshot);
   case 'x5_scan':s.modules=[{address:18,name:'DME',description:'Engine',detected:true,identification:'<img src=x onerror=alert(1)>',checked_at_ms:s.started_at_ms,faults:[{code:'0042',status_raw:32,status:'Raw KWP status; unverified',description:'<script>globalThis.pwned=1</script>',description_source:'unverified community',raw_record:'00 42 20',freeze_note:'Unavailable',freeze_values:[],possible_causes:['Unknown'],inspection_steps:['Inspect documentation']}]}];return clone(snapshot);
   case 'x5_sample':if(delaySample)return new Promise((resolve,reject)=>{pendingReject=reject;});if(failSample){snapshot.connection='disconnected';throw new Error('Cable connection lost');}const sample={timestamp_ms:s.started_at_ms,readings:[{id:'rpm',label:'Engine speed',unit:'rpm',pid:12,value:750,timestamp_ms:s.started_at_ms},{id:'dpf_soot',label:'DPF soot',unit:'g',pid:null,value:null,reason:'Unverified',timestamp_ms:s.started_at_ms}]};s.samples.push(sample);return sample;
   case 'x5_save':return 'local session path';case 'x5_cancel':if(pendingReject){pendingReject(new Error('Measurements stopped'));pendingReject=null;}return;case 'x5_history':return [{id:s.id,started_at_ms:s.started_at_ms,mode:s.mode,vin:s.vin,modules:1,faults:1,samples:s.samples.length}];case 'x5_load':return clone(s);case 'x5_export':return null;default:throw Error('Unexpected native command '+name);
  }
 }}};
 const settle=async()=>{for(let i=0;i<8;i++)await new Promise(r=>setImmediate(r));};
 const clickText=async text=>{const b=[...document.querySelectorAll('button')].find(b=>b.textContent.trim()===text);assert.ok(b,`button exists: ${text}`);assert.equal(b.disabled,false,`button enabled: ${text}`);b.click();await settle();};
 const nav=async page=>{document.querySelector(`[data-page="${page}"]`).click();await settle();};
 const app=await import('../x5-ui/app.mjs');await app.ready;
 assert.equal(document.getElementById('scan').disabled,true);assert.match(document.body.textContent,/Awaiting identification/);
 await nav('connection');await clickText('Connect');assert.match(document.getElementById('mode-banner').textContent,/SIMULATOR/);assert.equal([...document.querySelectorAll('button')].find(b=>b.textContent==='Disconnect').disabled,false);
 document.getElementById('scan').click();await settle();assert.equal(document.querySelectorAll('#content img, #content script').length,0);assert.match(document.body.textContent,/<img src=x/);assert.match(document.body.textContent,/0042/);assert.equal(globalThis.pwned,undefined);
 await nav('live');await clickText('Read once');assert.equal([...document.querySelectorAll('button')].find(b=>b.textContent==='Start recording').disabled,false);assert.match(document.body.textContent,/750/);const soot=[...document.querySelectorAll('.sensor')].find(c=>c.textContent.includes('DPF soot'));assert.match(soot.textContent,/—/);assert.doesNotMatch(soot.textContent,/0 g/);
 delaySample=true;const savesBefore=calls.filter(([n])=>n==='x5_save').length;await clickText('Start recording');document.getElementById('cancel').click();await settle();assert.ok(calls.filter(([n])=>n==='x5_save').length>savesBefore,'stopping an in-flight sample persists earlier readings');delaySample=false;
 await nav('history');assert.match(document.body.textContent,/SIMULATOR/);await clickText('Open');assert.match(document.getElementById('mode-banner').textContent,/Saved report/);assert.equal(document.getElementById('scan').disabled,true);
 await clickText('Return to current session');await nav('live');failSample=true;await clickText('Start recording');await settle();assert.match(document.getElementById('notification').textContent,/Cable connection lost/);assert.match(document.getElementById('connection-badge').textContent,/Disconnected/);
 await nav('connection');document.getElementById('mode').value='vehicle';document.getElementById('mode').dispatchEvent(new window.Event('change'));await settle();await clickText('Connect');assert.equal(document.getElementById('connection-badge').textContent,'Serial port open');assert.match(document.getElementById('mode-banner').textContent,/VEHICLE CONNECTION/);await nav('overview');assert.match(document.body.textContent,/Partial VIN: Z123456 \(last 7 only\)/);assert.equal(s.vin,null);
 assert.ok(calls.every(([name])=>/^x5_/.test(name)));assert.ok(!calls.some(([name])=>/clear|security|raw|service|probe/.test(name)));
 dom.window.close();delete globalThis.window;delete globalThis.document;delete globalThis.requestAnimationFrame;
});
