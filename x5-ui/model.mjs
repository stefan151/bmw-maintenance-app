// SPDX-License-Identifier: GPL-3.0-or-later
export const channelDefinitions = [
 ['rpm','Engine speed','rpm'],['speed','Vehicle speed (OBD)','km/h'],['coolant','Coolant temperature','°C'],['oil','Engine oil temperature','°C'],['voltage','ECU supply voltage','V'],
 ['map','Manifold absolute pressure','kPa'],['baro','Barometric pressure','kPa'],['boost','Boost (MAP − barometric)','kPa'],['rail','Common-rail pressure','kPa'],
 ['iat','Intake air temperature','°C'],['dpf_pressure','DPF differential pressure','kPa'],['dpf_soot','DPF soot mass (calculated)','g'],
 ['dpf_temperature','Exhaust temperature before DPF','°C'],['dpf_regen','DPF regeneration active',''],['dpf_requested','DPF regeneration requested',''],
 ['dpf_blocked','DPF regeneration blocked',''],['dpf_distance','Distance since successful regeneration','km'],['dpf_elapsed','Engine operation since successful regeneration','h'],
 ['dde_rail_actual','Rail pressure actual (DDE)','bar'],['dde_rail_target','Rail pressure target (DDE)','bar'],
 ['dde_charge_actual','Charge pressure actual (DDE)','hPa'],['dde_charge_target','Charge pressure target (DDE)','hPa'],
 ['dde_air_actual','Air mass actual (DDE)','mg/stroke'],['dde_air_target','Air mass target (DDE)','mg/stroke'],
 ['dde_egr_command','EGR command (DDE)','%'],['dde_egr_error','EGR reported control deviation','%'],
 ['egs_engine_rpm','Engine speed reported by EGS','rpm'],['egs_turbine_rpm','Transmission turbine speed','rpm'],
 ['egs_output_rpm','Transmission output speed','rpm'],['egs_oil_temp','Transmission oil temperature','°C'],
 ['egs_gear','Actual transmission gear',''],['egs_converter','Torque-converter clutch state',''],['egs_sampled_slip','Engine − turbine speed (sampled)','rpm']
];
export function formatValue(value) {return typeof value==='number'&&Number.isFinite(value)?new Intl.NumberFormat(undefined,{maximumFractionDigits:2}).format(value):'—';}
export function formatReading(r){
 if(r?.id==='egs_converter')return ({0:'Open',1:'Controlled slip',2:'Closed'})[r.value]||'—';
 if(r?.id==='egs_gear')return r.value===0?'Neutral':r.value===10?'Reverse':Number.isInteger(r.value)&&r.value>=1&&r.value<=8?String(r.value):'—';
 return ['dpf_regen','dpf_requested','dpf_blocked'].includes(r?.id)&&[0,1].includes(r?.value)?(r.value===1?'Yes':'No'):formatValue(r?.value);
}
export function chartPoints(samples,id){return samples.map(s=>{const r=s.readings.find(r=>r.id===id);return {t:r?.timestamp_ms||s.timestamp_ms,v:r?.value};}).filter((p,i,a)=>!i||p.t!==a[i-1].t||p.v!==a[i-1].v);}
export function latestReadings(s){return s?.samples?.at(-1)?.readings||[];}
export function faultRows(s){return (s?.modules||[]).flatMap(m=>(m.faults||[]).map(f=>({module:m,fault:f})));}
export function workshopReadiness(s){
 const cic=s?.identities?.find(i=>i.address===0x63&&i.profile==='CICR'),vtg=s?.identities?.find(i=>i.address===0x19&&i.profile==='LMV_84');
 const capture=s?.module_details?.find(c=>c.address===0x63),read=new Set((capture?.items||[]).filter(i=>i.coding_block&&!i.error&&i.data).map(i=>i.request));
 const blocks=[0,1,2,3,4].filter(n=>read.has(`22 30 0${n}`)).length;
 return {
  cic,vtg,blocks,
  englishReason:!cic?'Prepare identifies the live CIC before any language change.':cic.coding_index!==0x1A?'This CIC coding index does not match the implemented C1A language profile.':blocks<5?`Original CIC coding data is missing or incomplete (${blocks}/5 blocks). Prepare English reads the live blocks and saves the original backup first.`:'Five reference blocks are recorded. The guarded English service prepares a new live backup and a one-byte change for explicit review.',
  vtgReason:vtg?'Oil-service preparation verifies the exact LMV_84 identity and counter layouts, saves a pre-service record and requires explicit review. The fixed HO service reset includes one VTG restart; lifetime reset and clutch calibration are blocked.':'Read VTG status to match the live controller before preparing the oil service.',
  englishWritable:false,vtgResetAvailable:false,
 };
}
export function compareReports(a,b){
 if(a.mode!==b.mode)throw new Error('Simulator and vehicle sessions cannot be compared.');
 if(!a.vin||!b.vin||a.vin!==b.vin)throw new Error('Comparison requires matching, recorded VINs in both reports.');
 const added=[],absent=[],statusChanged=[],incomplete=[];
 for(const address of new Set([...a.modules,...b.modules].map(m=>m.address))){
  const old=a.modules.find(m=>m.address===address),now=b.modules.find(m=>m.address===address);
  if(!old?.detected||!now?.detected||!Array.isArray(old.faults)||!Array.isArray(now.faults)){incomplete.push(old?.name||now?.name);continue;}
  for(const f of now.faults){const prior=old.faults.find(p=>p.code===f.code);if(!prior)added.push(`${now.name}: ${f.code}`);else if(prior.status_raw!==f.status_raw)statusChanged.push(`${now.name}: ${f.code} · 0x${prior.status_raw.toString(16)} → 0x${f.status_raw.toString(16)}`);}
  for(const f of old.faults)if(!now.faults.some(p=>p.code===f.code))absent.push(`${old.name}: ${f.code}`);
 }
 const readings=[];for(const r of latestReadings(b)){const p=latestReadings(a).find(p=>p.id===r.id&&p.unit===r.unit);if(Number.isFinite(r.value)&&Number.isFinite(p?.value))readings.push({label:r.label,unit:r.unit,before:p.value,after:r.value,delta:r.value-p.value});}
 return {added,absent,statusChanged,incomplete,readings};
}
