// SPDX-License-Identifier: GPL-3.0-or-later
import {evidenceReading,sweeps} from './evidence-quality.mjs';

// Service-context marker only. This is not a thermostat target.
export const serviceReference=75;

export function analyzeWarmup(report){
 const points=sweeps(report).flatMap(sample=>{
  const v=id=>evidenceReading(sample.readings,id,sample.timestamp_ms,7000).value;
  const temp=v('coolant'),rpm=v('rpm'),speed=v('speed');
  return temp===null||rpm===null||speed===null?[]:[{t:sample.timestamp_ms,temp,rpm,speed,iat:v('iat'),oil:v('oil')}];
 });
 const first=points.findIndex(p=>p.rpm>0);
 if(first<0)return {state:'insufficient',points:[],operatingSeconds:0,drivingSeconds:0};
 // Treat multiple starts, connection gaps and overlapping samples as separate
 // observations. The summary below covers the first continuous segment only.
 const run=[points[first]];
 for(let i=first+1;i<points.length;i++){
  if(points[i].rpm<=0||points[i].t-run.at(-1).t>15000)break;
  run.push(points[i]);
 }
 let drivingSeconds=0,sustainedDrop=false,peak=null,steady=[];
 for(let i=1;i<run.length;i++){
  const p=run[i],prev=run[i-1];
  if(p.speed>1&&prev.speed>1)drivingSeconds+=(p.t-prev.t)/1000;
  if(p.speed>=45&&Math.abs(p.speed-prev.speed)<=8&&p.temp>=55){
   steady.push(p);
   while(p.t-steady[0].t>180000)steady.shift();
   if(p.t-steady[0].t>=90000&&steady[0].temp-p.temp>=8)sustainedDrop=true;
  }else steady=[];
 }
 peak=Math.max(...run.map(p=>p.temp));
 const initial=run[0];
 const reached=run.find(p=>p.temp>serviceReference);
 const operatingSeconds=(run.at(-1).t-initial.t)/1000;
 const state=initial.temp>serviceReference?'warm_start':sustainedDrop?'temperature_drop':
  reached?'reference_reached':drivingSeconds>=900?'below_reference_after_drive':'insufficient';
 return {state,points:run,initial:initial.temp,intakeAtStart:initial.iat,peak,
  final:run.at(-1).temp,operatingSeconds,drivingSeconds,
  timeToReference:reached?(reached.t-initial.t)/1000:null,
  endedBelowReference:run.at(-1).temp<=serviceReference,
  oilTempObserved:run.some(p=>Number.isFinite(p.oil))};
}
