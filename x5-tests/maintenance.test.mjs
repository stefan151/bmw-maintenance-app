// SPDX-License-Identifier: GPL-3.0-or-later
import assert from 'node:assert/strict';
import test from 'node:test';
import {addCalendarMonths,serviceSchedule,suggestedRule,components,usageSummary} from '../x5-ui/maintenance-rules.mjs';
import {dpfHistory,regenerationStats} from '../x5-ui/dpf-history.mjs';
import {analyzeWarmup} from '../x5-ui/warmup-analysis.mjs';
import {maintenanceAnalysis,summarizeReport} from '../x5-ui/maintenance-analysis.mjs';
import {matchedTrends,powertrainSummary} from '../x5-ui/powertrain-analysis.mjs';
import {dpfAssessment} from '../x5-ui/health.mjs';
import {scenarios,simulatedReports} from '../x5-ui/maintenance-simulator.mjs';

const now=Date.UTC(2026,5,15);
const fixture=(scenario)=>simulatedReports(scenario,now);
const profile={provenance:'simulator',settings:{use:'city'}};
const schedule=(history,odometer,rule,day='2024-02-29')=>serviceSchedule({
 services:history?[{component:'engine_oil',...history}]:[],odometer:odometer?[odometer]:[],rules:rule?{engine_oil:rule}:{}
},day).find(r=>r.id==='engine_oil');

test('calendar arithmetic clamps end of month, including leap years',()=>{
 assert.equal(addCalendarMonths('2024-01-31',1),'2024-02-29');
 assert.equal(addCalendarMonths('2024-02-29',12),'2025-02-28');
 assert.equal(addCalendarMonths('2023-02-29',12),null);
});
test('either service limit is enough, including exact boundaries and unknown mileage',()=>{
 const last={day:'2024-01-31',km:2500};
 assert.equal(schedule(last,{day:'2024-02-28',km:10000},{months:2,km:7500}).state,'due');
 assert.equal(schedule(last,null,{months:1,km:7500}).state,'due');
 assert.equal(schedule(last,{day:'2024-02-29',km:10001},{months:1,km:7500}).state,'overdue');
 assert.equal(schedule(last,{day:'2024-02-29',km:5000},{months:1,km:2500}).state,'due');
 assert.equal(schedule(last,null,{months:2,km:7500}).state,'unknown');
 assert.equal(schedule(null,null,{months:2}).state,'unknown');
 assert.equal(schedule(last,null,null).state,'unscheduled');
 assert.equal(schedule({...last,day:'2024-03-01'},null,{months:1}).last,null);
});
test('profile adjustments affect proposals and annual mileage retains estimation provenance',()=>{
 const oil=components.find(r=>r.id==='engine_oil');
 assert.equal(suggestedRule(oil,{use:'city'}).km,7500);
 assert.equal(suggestedRule(oil,{use:'highway',short_percent:10}).km,null);
 assert.deepEqual(usageSummary({weekly_km:100,use:'city'}),{annualKm:5200,annualSource:'Weekly estimate × 52',shortExposure:true});
});
test('DPF completion requires the active transition and both near-zero success counters',()=>{
 const report=fixture('highway')[0];
 assert.equal(dpfHistory(report).events[0].status,'completed');
 assert.equal(dpfHistory(report).events[0].startObserved,true);
 const startedActive={...report,samples:report.samples.slice(17)};
 assert.equal(dpfHistory(startedActive).events[0].status,'completed');
 assert.equal(dpfHistory(startedActive).events[0].durationSeconds,null);
 for(const sample of report.samples)sample.readings.find(r=>r.id==='dpf_elapsed').value=9;
 assert.equal(dpfHistory(report).events[0].status,'incomplete');
});
test('gaps, stale readings, duplicate acquisitions and rollover cannot fabricate a DPF completion',()=>{
 const report=fixture('highway')[0];
 assert.equal(dpfHistory({...report,samples:[...report.samples.slice(0,19),...report.samples.slice(25)]}).events[0].status,'incomplete');
 assert.equal(dpfHistory({...report,samples:report.samples.flatMap(s=>[s,s])}).events.length,0);
 const cached=structuredClone(report);
 for(const sample of cached.samples)sample.readings.find(r=>r.id==='dpf_regen').timestamp_ms=cached.samples[0].timestamp_ms;
 assert.equal(dpfHistory(cached).events.length,0);
 const rollover=structuredClone(report);
 rollover.samples.slice(0,22).forEach(s=>{s.readings.find(r=>r.id==='dpf_distance').value=4294967;});
 assert.equal(dpfHistory(rollover).events[0].status,'incomplete');
});
test('recording ends remain incomplete and repeated post-cycle blocks are only suspected',()=>{
 assert.equal(dpfHistory(fixture('disconnect')[0]).events[0].status,'incomplete');
 assert.equal(dpfHistory(fixture('blocked')[0]).events[0].status,'suspected_interrupted');
 const stats=regenerationStats(fixture('frequency').map(dpfHistory));
 assert.equal(stats.completed,6);
 assert.equal(stats.shorter,true);
});
test('warm-up distinguishes a short run, road-speed temperature drop and already warm start',()=>{
 assert.equal(analyzeWarmup(fixture('highway')[0]).state,'reference_reached');
 const city=fixture('city')[0];
 assert.equal(analyzeWarmup(city).state,'insufficient');
 assert.equal(analyzeWarmup(city).intakeAtStart,15);
 assert.equal(analyzeWarmup(fixture('cooling')[0]).state,'temperature_drop');
 const warmed=fixture('highway')[0];
 assert.equal(analyzeWarmup({...warmed,samples:warmed.samples.slice(40)}).state,'warm_start');
 const idling=fixture('city')[0];
 idling.samples.forEach(s=>{s.readings.find(r=>r.id==='speed').value=0;});
 assert.equal(analyzeWarmup(idling).drivingSeconds,0);
});
test('powertrain uses stable operating context and keeps signed values',()=>{
 const reports=fixture('egr');
 assert.ok(powertrainSummary(reports[0]).some(x=>x.id==='egr'));
 const data=reports.map(r=>summarizeReport(r));
 assert.ok(matchedTrends(data).some(r=>r.id==='egr'));
 assert.ok(data[0].bins.some(b=>b.id==='rail'&&b.median<0));
 const transient=reports[0];
 transient.samples.forEach((s,i)=>{s.readings.find(r=>r.id==='speed').value=i%2?45:65;});
 assert.equal(powertrainSummary(transient).length,0);
 assert.equal(matchedTrends(data.slice(0,1)).length,0);
});
test('vehicle summaries never consume simulator data and all scenarios run through production rules',()=>{
 for(const [scenario] of scenarios){
  const summaries=fixture(scenario).map(r=>summarizeReport(r,{source:'simulator'}));
  const sim=maintenanceAnalysis(profile,summaries);
  assert.equal(sim.recent.length,summaries.length,scenario);
  const actual=maintenanceAnalysis({...profile,provenance:'vehicle'},summaries);
  assert.equal(actual.recent.length,0,scenario);
  assert.equal(actual.dpf.completed,0);
 }
});
test('current DPF evidence flags impossible and contradictory responses, and disconnect is historical context',()=>{
 const report=fixture('missing')[0];
 const s=report.samples[15];
 const asVehicle={...report,mode:'vehicle',samples:[s]};
 assert.equal(dpfAssessment(asVehicle,{now:s.timestamp_ms}).quality,'contradictory');
 assert.equal(dpfAssessment(asVehicle,{now:s.timestamp_ms,connected:false}).state,'disconnected');
 s.readings.find(r=>r.id==='dpf_pressure').value=-1;
 assert.equal(dpfAssessment(asVehicle,{now:s.timestamp_ms}).facts.find(x=>x.id==='dpf_pressure').value,-1);
 s.readings.find(r=>r.id==='dpf_pressure').value=-999;
 assert.equal(dpfAssessment(asVehicle,{now:s.timestamp_ms}).facts.find(x=>x.id==='dpf_pressure').quality,'implausible');
});
