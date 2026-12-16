import test from 'node:test';
import assert from 'node:assert/strict';
import {compareReports,formatValue,workshopReadiness} from '../x5-ui/model.mjs';
test('recorded coding data alone never authorizes a language write',()=>{
 const s={identities:[{address:0x63,profile:'CICR',coding_index:0x1A},{address:0x19,profile:'LMV_84'}],module_details:[]};
 let r=workshopReadiness(s);assert.equal(r.blocks,0);assert.match(r.englishReason,/missing/);assert.equal(r.englishWritable,false);assert.equal(r.vtgResetAvailable,false);
 s.module_details=[{address:0x63,items:[0,1,2,3,4].map(n=>({coding_block:true,request:`22 30 0${n}`,data:'00',error:null}))}];
 r=workshopReadiness(s);assert.equal(r.blocks,5);assert.equal(r.englishWritable,false);assert.match(r.englishReason,/one-byte/);
 s.module_details[0].items[4].error='Read failed';r=workshopReadiness(s);assert.equal(r.blocks,4);assert.match(r.englishReason,/incomplete/);
});
const session=(code='0042',mode='vehicle',vin='WBA12345678901234')=>({mode,vin,modules:[{address:18,name:'DDE',detected:true,faults:[{code,status_raw:32}]}],samples:[]});
test('missing readings are unavailable, including null and NaN',()=>{for(const v of [null,undefined,NaN,Infinity])assert.equal(formatValue(v),'—');assert.equal(formatValue(0),'0');});
test('comparison preserves exact fault codes and cannot infer repairs from failed reads',()=>{const a=session(),b=session('0043');let diff=compareReports(a,b);assert.deepEqual(diff.added,['DDE: 0043']);assert.deepEqual(diff.absent,['DDE: 0042']);b.modules[0].faults=null;diff=compareReports(a,b);assert.equal(diff.absent.length,0);assert.deepEqual(diff.incomplete,['DDE']);});
test('comparison rejects mismatched VINs and simulator provenance',()=>{assert.throws(()=>compareReports(session(),session('0042','simulator')),/Simulator/);assert.throws(()=>compareReports(session(),session('0042','vehicle',null)),/matching/);});
test('sensor deltas exclude unavailable values',()=>{const a=session(),b=session();a.samples=[{readings:[{id:'rpm',label:'RPM',unit:'rpm',value:700},{id:'oil',unit:'°C',value:null}]}];b.samples=[{readings:[{id:'rpm',label:'RPM',unit:'rpm',value:750},{id:'oil',unit:'°C',value:80}]}];assert.deepEqual(compareReports(a,b).readings,[{label:'RPM',unit:'rpm',before:700,after:750,delta:50}]);});
