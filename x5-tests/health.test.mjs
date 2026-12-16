// SPDX-License-Identifier: GPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {dpfAssessment} from '../x5-ui/health.mjs';
const now=1_000_000;
function report(values={}){
 const channels=[['dpf_soot','g',20],['dpf_pressure','kPa',1],['dpf_temperature','°C',250],['coolant','°C',85],['dpf_regen','',0],['dpf_requested','',0],['dpf_blocked','',0],['dpf_distance','km',500],['dpf_elapsed','h',10]];
 return {mode:'vehicle',modules:[{address:18,detected:true,faults:[]}],samples:[{timestamp_ms:now,readings:channels.map(([id,unit,value])=>({id,unit,value:Object.hasOwn(values,id)?values[id]:value,timestamp_ms:now}))}]};
}
test('DPF evidence never authorizes regeneration and zero is not unavailable',()=>{
 const a=dpfAssessment(report({dpf_soot:0,dpf_pressure:0}),{now});
 assert.equal(a.state,'observing');assert.equal(a.regeneration_authorized,false);
 assert.equal(a.facts.find(f=>f.id==='dpf_soot').value,0);assert.equal(a.missing.length,0);
});
test('requested active and blocked are separate observations',()=>{
 for(const [values,state] of [[{dpf_requested:1},'requested'],[{dpf_regen:1},'active'],[{dpf_blocked:1},'blocked'],[{dpf_regen:1,dpf_blocked:1},'blocked'],[{coolant:26},'warming_up']]){
  const a=dpfAssessment(report(values),{now});assert.equal(a.state,state);assert.equal(a.regeneration_authorized,false);
 }
});
test('missing stale future duplicate and wrong-unit readings cannot become a service permission',()=>{
 const s=report();s.samples[0].readings.forEach(r=>r.timestamp_ms=now-31000);
 let a=dpfAssessment(s,{now});assert.equal(a.state,'stale');assert.ok(a.facts.every(f=>f.value===null));
 const bad=report({dpf_regen:255,dpf_requested:null,dpf_blocked:NaN});
 bad.samples[0].readings.find(r=>r.id==='dpf_soot').unit='kg';
 bad.samples[0].readings.find(r=>r.id==='dpf_temperature').timestamp_ms=now+10000;
 bad.samples[0].readings.push({...bad.samples[0].readings.find(r=>r.id==='dpf_pressure')});
 a=dpfAssessment(bad,{now});assert.equal(a.regeneration_authorized,false);
 assert.equal(a.state,'incomplete');
 for(const id of ['dpf_soot','dpf_pressure','dpf_temperature','dpf_regen','dpf_requested','dpf_blocked'])assert.equal(a.facts.find(f=>f.id===id).value,null,id);
 assert.equal(dpfAssessment({mode:'vehicle',samples:[]},{now}).faults,null);
});
test('simulator and historical data cannot be recommendations for the current car',()=>{
 let s=report({dpf_regen:1});s.mode='simulator';assert.equal(dpfAssessment(s,{now}).state,'simulation');
 s.mode='vehicle';let a=dpfAssessment(s,{now:now+86400000,historical:true});assert.equal(a.state,'historical');assert.equal(a.regeneration_authorized,false);
 s.modules[0].faults=[{code:'49A6',status_raw:0}];a=dpfAssessment(s,{now});assert.deepEqual(a.faults,['49A6']);assert.equal(a.state,'active');
});
