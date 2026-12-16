// SPDX-License-Identifier: GPL-3.0-or-later
import {evidenceReading,median,sweeps} from './evidence-quality.mjs';
const MAX_GAP=30000;
const WAIT_COUNTERS=90000;

function frames(report){
 const seen=new Set();
 return sweeps(report).flatMap(s=>{
  const get=id=>evidenceReading(s.readings,id,s.timestamp_ms,20000);
  const active=get('dpf_regen');
  if(active.value===null)return [];
  if(seen.has(active.timestamp_ms))return [];
  seen.add(active.timestamp_ms);
  const v=id=>{
   const a=get(id);
   return Math.abs(a.timestamp_ms-active.timestamp_ms)<=3500?a.value:null;
  };
  const blocked=v('dpf_blocked');
  return [{t:active.timestamp_ms,active:active.value,blocked,
   contradictory:active.value===1&&blocked===1,
   distance:v('dpf_distance'),elapsed:v('dpf_elapsed'),soot:v('dpf_soot'),
   pressure:v('dpf_pressure'),exhaust:v('dpf_temperature'),coolant:v('coolant'),rpm:v('rpm'),speed:v('speed')}];
 }).sort((a,b)=>a.t-b.t);
}

// A single counter jump or soot decrease is inadequate. Both counters must
// fall towards zero, within an observed contiguous active-to-inactive cycle.
function resetSupportsCompletion(before,after){
 if([before.distance,before.elapsed,after.distance,after.elapsed].some(x=>x===null))return false;
 return before.distance>=5&&before.elapsed>=0.15&&before.distance<10000&&before.elapsed<1000&&
  after.distance<=3&&after.elapsed<=0.08&&
  before.distance-after.distance>=4&&before.elapsed-after.elapsed>=0.12;
}

export function dpfHistory(report){
 const points=frames(report);
 const events=[];
 let prior=null,cycle=null;
 const close=(status,reason)=>{
  if(!cycle)return;
  const {pre,post,...evidence}=cycle;
  const comparablePressure=post&&[pre,post].every(p=>p.active===0&&p.speed>=15&&
   [p.pressure,p.rpm,p.speed,p.coolant].every(Number.isFinite))&&
   Math.abs(pre.rpm-post.rpm)<=100&&Math.abs(pre.speed-post.speed)<=5&&Math.abs(pre.coolant-post.coolant)<=5;
  events.push({...evidence,session:report.id,mode:report.mode,status,reason,
   durationSeconds:evidence.startObserved&&evidence.end!==null?(evidence.end-evidence.start)/1000:null,
   distanceKm:status==='completed'?pre.distance:null,engineHours:status==='completed'?pre.elapsed:null,
   sootBefore:pre.soot,sootAfter:post?.soot??null,
   pressureBefore:comparablePressure?pre.pressure:null,pressureAfter:comparablePressure?post.pressure:null});
  cycle=null;
 };
 for(const point of points){
  const continuous=prior&&point.t-prior.t<=MAX_GAP&&!prior.contradictory;
  if(cycle&&(!continuous||point.contradictory))close('incomplete','Gap or contradictory status interrupted observation');
  if(point.contradictory){prior=point;continue;}
  if(point.active===1){
   if(cycle?.end!==null&&cycle?.end!==undefined)close('incomplete','Another active period appeared before completion was established');
   if(!cycle){
    const startObserved=!!continuous&&prior.active===0;
    cycle={start:point.t,startObserved,end:null,pre:startObserved?prior:point,
     post:null,maxExhaust:null,coolantAtStart:point.coolant,blockedAfter:0};
   }
   if(point.exhaust!==null)cycle.maxExhaust=cycle.maxExhaust===null?point.exhaust:Math.max(cycle.maxExhaust,point.exhaust);
  }else if(cycle){
   if(point.rpm===0){close('incomplete','Engine shutdown ended observation before completion was verified');prior=point;continue;}
   cycle.end??=point.t;
   cycle.post=point;
   if(resetSupportsCompletion(cycle.pre,point)){
    close('completed','Both DDE since-success counters dropped near zero after active became inactive');
   }else{
    if(point.blocked===1)cycle.blockedAfter++;
    if(point.t-cycle.end>=WAIT_COUNTERS){
     close(cycle.blockedAfter>=2?'suspected_interrupted':'incomplete',
      cycle.blockedAfter>=2?'Repeated blocked status followed the active period without a verified counter change':'Completion counters did not establish success');
    }
   }
  }
  prior=point;
 }
 if(cycle)close('incomplete',cycle.end===null?'Recording ended before an inactive state was observed':'Recording ended before completion could be verified');
 return {events, acquisitions:points.length, blocked:points.filter(p=>p.blocked===1&&!p.contradictory).length,
  contradictory:points.filter(p=>p.contradictory).length,
  soot:points.filter(p=>p.soot!==null).map(p=>({t:p.t,value:p.soot}))};
}

export function regenerationStats(histories){
 const events=histories.flatMap(h=>h.events).sort((a,b)=>(a.end??a.start)-(b.end??b.start));
 const completed=events.filter(e=>e.status==='completed');
 const intervals=completed.map(e=>e.distanceKm).filter(Number.isFinite);
 const baseline=intervals.slice(0,-2);
 const recent=intervals.slice(-2);
 const priorMedian=median(baseline);
 const recentMedian=median(recent);
 const shorter=baseline.length>=3&&recent.length===2&&priorMedian>0&&recent.every(n=>n<priorMedian*.75);
 return {events,completed:completed.length,suspected:events.filter(e=>e.status==='suspected_interrupted').length,
  incomplete:events.filter(e=>e.status==='incomplete').length,last:completed.at(-1)?.end??null,
  medianKm:median(intervals),averageKm:intervals.length?intervals.reduce((a,b)=>a+b,0)/intervals.length:null,
  medianHours:median(completed.map(e=>e.engineHours).filter(Number.isFinite)),
  priorMedian,recentMedian,shorter,blocked:histories.reduce((n,h)=>n+h.blocked,0),
  contradictory:histories.reduce((n,h)=>n+h.contradictory,0)};
}
