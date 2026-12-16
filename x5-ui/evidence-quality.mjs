// SPDX-License-Identifier: GPL-3.0-or-later
import {channelDefinitions} from './model.mjs';

const units=new Map(channelDefinitions.map(([id,, unit])=>[id,unit]));
// Encoding bounds only. These ranges do not describe healthy operation.
const bounds={
 rpm:[0,16383.75],speed:[0,255],coolant:[-40,215],oil:[-40,215],iat:[-40,215],
 voltage:[0,65.535],dpf_pressure:[-100,199.997],dpf_soot:[0,1000.1],dpf_temperature:[-50,2000],
 dpf_distance:[0,4294967.295],dpf_elapsed:[0,1193046.5],egs_oil_temp:[-40,210],
};
const flags=new Set(['dpf_regen','dpf_requested','dpf_blocked']);

export function evidenceReading(readings,id,anchor,maxAge=30000,futureTolerance=0){
 const found=readings.filter(r=>r.id===id);
 if(found.length===0)return {value:null,quality:'missing'};
 if(found.length!==1)return {value:null,quality:'duplicate'};
 const r=found[0];
 const absent={timestamp_ms:r.timestamp_ms,value:null};
 if(r.value===null)return {...absent,quality:/unsupported|not supported|not advertised/i.test(r.reason||'')?'unsupported':'unavailable'};
 if(!Number.isFinite(r.value)||r.unit!==units.get(id)||!Number.isSafeInteger(r.timestamp_ms)||r.timestamp_ms<0||
    !Number.isFinite(anchor)||r.timestamp_ms>anchor+futureTolerance)return {...absent,quality:'invalid'};
 if(anchor-r.timestamp_ms>maxAge)return {...absent,quality:'stale'};
 const range=bounds[id];
 if(range&&(r.value<range[0]||r.value>range[1])||flags.has(id)&&![0,1].includes(r.value)||
    id==='egs_converter'&&![0,1,2].includes(r.value)||
    id==='egs_gear'&&(!Number.isInteger(r.value)||r.value<0||r.value>10||r.value===9)){
  return {...absent,quality:'implausible'};
 }
 return {value:r.value,timestamp_ms:r.timestamp_ms,quality:'recorded'};
}

export function sweeps(report){
 const counts=new Map();
 for(const sample of report.samples||[])counts.set(sample.timestamp_ms,(counts.get(sample.timestamp_ms)||0)+1);
 return (report.samples||[]).filter(s=>Number.isSafeInteger(s.timestamp_ms)&&s.timestamp_ms>0&&counts.get(s.timestamp_ms)===1)
  .sort((a,b)=>a.timestamp_ms-b.timestamp_ms);
}

export function median(values){
 if(!values.length)return null;
 const v=[...values].sort((a,b)=>a-b),m=Math.floor(v.length/2);
 return v.length%2?v[m]:(v[m-1]+v[m])/2;
}
