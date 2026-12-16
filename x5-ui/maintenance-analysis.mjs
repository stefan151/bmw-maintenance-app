// SPDX-License-Identifier: GPL-3.0-or-later
import {dpfHistory,regenerationStats} from './dpf-history.mjs';
import {analyzeWarmup} from './warmup-analysis.mjs';
import {matchedTrends,powertrainSummary} from './powertrain-analysis.mjs';
import {median,evidenceReading,sweeps} from './evidence-quality.mjs';
import {usageSummary} from './maintenance-rules.mjs';

function battery(report){
 const buckets={running:[],stopped:[]};
 for(const s of sweeps(report)){
  const val=id=>evidenceReading(s.readings,id,s.timestamp_ms,6000).value;
  const rpm=val('rpm'),voltage=val('voltage'),speed=val('speed');
  if(voltage===null||rpm===null||rpm===0&&speed!==0)continue;
  buckets[rpm===0?'stopped':'running'].push(voltage);
 }
 const modeStats=Object.fromEntries(Object.entries(buckets).map(([key,values])=>[key,{
  count:values.length,median:median(values),range:values.length?[Math.min(...values),Math.max(...values)]:null
 }]));
 const registration=report.workshop?.battery?.registrations_km?.filter(n=>Number.isFinite(n)&&n>0)??[];
 return {...modeStats,registration,cbs:report.workshop?.cbs??null};
}

export function summarizeReport(report,{source='saved_report'}={}){
 const identities=(report.identities||[]).filter(x=>[0x12,0x18].includes(x.address))
  .map(x=>[x.address,x.profile,x.part_number,x.coding_index,x.diagnostic_index,x.variant].join(':')).sort();
 const dpf=dpfHistory(report),warm=analyzeWarmup(report),bins=powertrainSummary(report);
 const dde=report.modules?.find(m=>m.address===0x12&&m.detected);
 const transfer=report.vtg_status;
 return {id:report.id,time:report.started_at_ms,mode:report.mode,source,
  controllerKey:identities.length?identities.join('|'):null,
  dpf,warm,bins,battery:battery(report),
  engineFaultCount:Array.isArray(dde?.faults)?dde.faults.length:null,
  symptoms:(report.symptom_marks||[]).map(m=>({kind:m.kind,timestamp_ms:m.timestamp_ms})),
  transfer:transfer?.readings?.filter(r=>Number.isFinite(r.value)).map(r=>({label:r.label,value:r.value,unit:r.unit}))??[]};
}

function observation(state,title,evidence,why,alternatives,action,quality,rule){
 return {state,title,evidence,why,alternatives,action,quality,rule};
}

export function maintenanceAnalysis(profile,summaries){
 const data=summaries.filter(s=>s.mode===profile.provenance).sort((a,b)=>a.time-b.time);
 const dpf=regenerationStats(data.map(s=>s.dpf));
 const comparable=data.filter(s=>s.controllerKey&&s.source!=='manual_report');
 const trends=matchedTrends(comparable);
 const warm=data.filter(s=>s.warm.points.length).map(s=>({id:s.id,time:s.time,...s.warm}));
 const below=warm.filter(s=>s.state==='below_reference_after_drive').length;
 const drops=warm.filter(s=>s.state==='temperature_drop').length;
 const incomplete=warm.filter(s=>s.endedBelowReference&&s.operatingSeconds>0).length;
 const usage=usageSummary(profile.settings);
 const batteries=data.filter(s=>s.battery.running.count||s.battery.stopped.count||s.battery.registration.length||s.battery.cbs);
 const latest=data.at(-1);
 const shortElectricalExposure=usage.shortExposure&&(profile.settings.winter||profile.settings.parking_days>=14);
 const observations=[
  observation(dpf.shorter?'monitor':dpf.completed?'historical':'insufficient',
   dpf.shorter?'Recent observed regeneration intervals shortened':'DPF regeneration evidence',
   `${dpf.completed} completed, ${dpf.incomplete} incomplete, ${dpf.blocked} blocked observations`,
   'Frequent cycles can accompany changing usage or increased soot production.',
   'Driving pattern, pressure sensor and hose condition, EGR, coolant temperature or restriction.',
   'Compare matched pressure and review fresh DDE fault memory before drawing a conclusion.',
   'Saved observations only. Missing cycles are possible with a disconnected cable.',
   'BMW SI B18 03 10 and paired DDE success counters'),
  observation(below>=2||drops>=2?'inspection':warm.length?'historical':'insufficient',
   'Engine warm-up',`${below} sustained recordings below the reference and ${drops} with a sustained drop`,
   'Repeated incomplete warm-up can affect emissions operation.',
   'Ambient conditions, cabin heater, idling, different routes or a temperature sensor.',
   'Repeat a comparable normal drive with a passenger operating the recorder. If the pattern repeats, check the vehicle-specific cooling procedure.',
   '75 °C is a related BMW service prerequisite. Ambient and engine load are unavailable.',
   'BMW SI B18 03 10 and continuous motion evidence'),
  observation(usage.shortExposure||incomplete>=2?'monitor':'insufficient','Oil exposure',
   `${incomplete} captured runs ended below the temperature marker. Driving profile is entered by the user.`,
   'Short runs and repeated cold operation may increase exposure to oil degradation conditions.',
   'The cable covers selected recordings. Actual oil temperature and usage between recordings may be unknown.',
   'Review oil service history and the configured preventive interval. Use oil analysis if measured condition matters.',
   'Qualitative estimate. The app has no chemical oil measurement.',
   'User-set service interval and observed warm-up evidence'),
  observation(shortElectricalExposure?'monitor':batteries.length?'historical':'unsupported','Battery and electrical system',
   `${batteries.length} reports contain ECU supply voltage or replacement history`,
   'Short journeys, cold weather and long parking periods can leave the battery undercharged.',
   'Smart charging and electrical load change ECU supply voltage.',
   'Use a compatible charger according to vehicle and battery instructions, or request terminal voltage and battery load testing.',
   'ECU voltage and registration history are available when supported. State of charge, state of health, current and temperature are unavailable.',
   'Bosch electronic battery sensor reference and stored BMW workshop evidence'),
  observation(trends.some(t=>t.observedShift)?'monitor':trends.length?'no_abnormal':'insufficient','Powertrain trends',
   `${trends.length} comparable operating groups. ${latest?.engineFaultCount==null?'Latest DDE fault memory unavailable':latest.engineFaultCount+' faults recorded in the latest DDE report'}.`,
   'A repeatable deviation under similar conditions is a reason to collect more evidence.',
   'Unmeasured load, sensor bias, changing weather and sampling timing remain possible.',
   'Review the matching traces and preserve fault evidence. Avoid diagnosing a part from a single deviation.',
   'Matched speed, RPM and temperature bands. Gear and converter state used for EGS. Selective historical coverage.',
   'D73N57D0 and GSB233 read-only definitions'),
 ];
 return {dpf,warm,trends,batteries,observations,recent:data.slice(-8).reverse()};
}
