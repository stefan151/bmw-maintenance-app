// SPDX-License-Identifier: GPL-3.0-or-later
import {evidenceReading} from './evidence-quality.mjs';

// Describes recorded evidence. It never authorizes/request regeneration.
const definitions=[
 ['dpf_soot','Calculated soot mass','g'],['dpf_pressure','Differential pressure','kPa'],
 ['dpf_temperature','Exhaust temperature before DPF','°C'],['coolant','Coolant temperature','°C'],
 ['dpf_regen','Regeneration active',''],['dpf_requested','Regeneration requested',''],
 ['dpf_blocked','Regeneration blocked',''],['dpf_distance','Since successful regeneration','km'],
 ['dpf_elapsed','Engine operation since successful regeneration','h']
];
export function dpfAssessment(s,{now=Date.now(),historical=false,connected=true}={}){
 const readings=s?.samples?.at(-1)?.readings||[];
 const anchor=historical?s?.samples?.at(-1)?.timestamp_ms:now;
 const facts=definitions.map(([id,label,unit])=>{
  const item=evidenceReading(readings,id,anchor,30000,5000);
  return {id,label,unit,...item,reason:item.quality==='recorded'?'Recorded measurement':item.quality};
 });
 const get=id=>facts.find(f=>f.id===id)?.value;
 const dde=s?.modules?.find(m=>m.address===0x12&&m.detected);
 const faults=Array.isArray(dde?.faults)?dde.faults.map(f=>f.code):null;
 const result={state:'unavailable',title:'Record the DPF measurements first',tone:'warn',facts,faults,
  message:'A fault scan plus current soot, pressure, temperature and DDE status provides useful evidence. No universal soot/pressure threshold or permission to regenerate is inferred.',
  missing:facts.filter(f=>f.value===null).map(f=>f.label),regeneration_authorized:false};
 if(s?.mode==='simulator')return {...result,state:'simulation',title:'Simulator · DPF training data',tone:'blue',message:'All displayed measurements are synthetic. These values cannot establish the condition of your car or justify regeneration.'};
 if(historical)return {...result,state:'historical',title:'Recorded DPF evidence · not current conditions',tone:'blue',message:'These are the values recorded in this session. Reconnect and obtain a fresh scan/read before making a service decision.'};
 if(!connected)return {...result,state:'disconnected',title:'Vehicle connection ended',message:'These are readings from the last connection. Reconnect for current DPF evidence.'};
 if(!facts.some(f=>f.id.startsWith('dpf')&&f.value!==null)){
  if(facts.some(f=>f.quality==='implausible'))return {...result,state:'invalid',title:'DPF measurements outside supported encoding'};
  if(facts.filter(f=>f.id.startsWith('dpf')).every(f=>f.quality==='unsupported'))return {...result,state:'unsupported',title:'DPF measurements unsupported'};
  if(readings.some(r=>r.id?.startsWith('dpf')&&Number.isFinite(r.value)&&Number.isFinite(r.timestamp_ms)&&now-r.timestamp_ms>30000))
   return {...result,state:'stale',title:'DPF readings are more than 30 seconds old',message:'The recorded numbers are retained in the charts and reports. Obtain a fresh measurement sweep before assessing the current controller state.'};
  return result;
 }
 if(get('dpf_blocked')===1&&get('dpf_regen')===1)return {...result,state:'blocked',quality:'contradictory',title:'Conflicting DDE regeneration flags',message:'The same acquisition reports active and blocked. Repeat the read and review DDE faults before interpreting the state.'};
 if(get('dpf_blocked')===1)return {...result,state:'blocked',title:'DDE reports regeneration blocked',message:'Retain the raw report and inspect engine faults and sensor plausibility before requesting a service. Do not bypass the block. A blocked flag alone does not identify the cause.'};
 if(get('dpf_regen')===1)return {...result,state:'active',title:'DDE reports regeneration active',tone:'blue',message:'Observe the temperature, soot trend and completion evidence. Another service request is not needed to start a regeneration already reported active.'};
 if(get('coolant')!==null&&get('coolant')<75)return {...result,state:'warming_up',title:'Engine is below the BMW guidance temperature',message:'Related BMW diesel service guidance uses coolant above 75 °C as one prerequisite. Warm-up alone does not establish that regeneration is needed or permissible.'};
 if(get('dpf_requested')===1)return {...result,state:'requested',title:'DDE reports regeneration requested',tone:'blue',message:'Requested is different from active. Check the blocked flag, temperatures and DDE faults; the engine controller still decides when its conditions are met.'};
 if(['dpf_regen','dpf_requested','dpf_blocked'].some(id=>get(id)===null))return {...result,state:'incomplete',title:'Regeneration status is incomplete',message:'Some measurements are available, but one or more DDE status flags are missing, invalid or stale. Unknown status cannot be treated as inactive or unblocked.'};
 return {...result,state:'observing',title:'No active regeneration reported',tone:'blue',message:'A healthy car does not regenerate continuously. Distance or soot mass alone does not establish a need to force it. Use trends and the matching BMW test plan when a fault needs diagnosis.'};
}
export const regenerationGuide=[
 'Regeneration burns trapped soot using a hot exhaust; it does not remove accumulated ash or repair a faulty sensor, thermostat or engine.',
 'Begin with a fresh DDE fault scan and current soot, differential pressure, coolant/exhaust temperature, active/blocked status and last-regeneration readings.',
 'For a healthy vehicle, a fully warmed engine and roughly 20–30 minutes of steady legal road driving can let the DDE complete its normal automatic cycle. BMW guidance describes speeds above about 60 km/h where road conditions permit. A drive does not guarantee or force a cycle.',
 'If the DPF is reported heavily blocked, the car is in limp mode, oil is above maximum, temperatures are abnormal, or relevant faults persist, investigate before attempting a regeneration. Do not repeatedly clear faults or reset filter counters to make a request pass.',
 'A diagnostic service request uses the matching BMW test plan and its prerequisites; it is not a stationary free-revving exercise. This application currently monitors DPF state and sends no regeneration request.',
 'The exhaust becomes very hot. Keep clear of dry vegetation and combustibles; never attempt an improvised stationary regeneration in a garage. Record afterwards whether soot/pressure trends and the regeneration counters support completion.'
];
export const regenerationSources=[
 'BMW SI B18 03 10: https://static.nhtsa.gov/odi/tsbs/2017/MC-10146535-9999.pdf — related BMW diesel guidance, not a complete procedure for every N57 variant.',
 'HELLA exhaust aftertreatment: https://www.hella.com/techworld/us/technical/exhaust-technology/exhaust-gas-aftertreatment-design-diagnostics/ — soot oxidation, temperature control and ash accumulation.'
];
