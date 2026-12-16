// SPDX-License-Identifier: GPL-3.0-or-later
import {evidenceReading,median,sweeps} from './evidence-quality.mjs';

const measurements=[
 {id:'rail',label:'Rail actual − target',a:'dde_rail_actual',b:'dde_rail_target',unit:'bar',targetStep:100},
 {id:'charge',label:'Charge actual − target',a:'dde_charge_actual',b:'dde_charge_target',unit:'hPa',targetStep:100},
 {id:'air',label:'Air mass actual − target',a:'dde_air_actual',b:'dde_air_target',unit:'mg/stroke',targetStep:50},
 {id:'egr',label:'EGR reported deviation',a:'dde_egr_error',b:'dde_egr_command',unit:'%',targetStep:10,statusOnly:true},
 {id:'dpf',label:'DPF differential pressure',a:'dpf_pressure',unit:'kPa',regenOff:true},
 {id:'slip',label:'Sampled engine − turbine speed',a:'egs_sampled_slip',unit:'rpm',gearbox:true},
 {id:'gearbox_temp',label:'Transmission oil temperature',a:'egs_oil_temp',unit:'°C',gearbox:true},
];

export function powertrainSummary(report){
 const bins=new Map();
 const seen=new Set();
 let prev=null;
 for(const s of sweeps(report)){
  const get=(id,age=7500)=>evidenceReading(s.readings,id,s.timestamp_ms,age);
  const rpm=get('rpm').value,speed=get('speed').value,coolant=get('coolant').value;
  const context={rpm,speed,coolant,t:s.timestamp_ms};
  const stable=prev&&[rpm,speed,coolant,prev.rpm,prev.speed].every(Number.isFinite)&&
   rpm>=650&&speed>=15&&s.timestamp_ms-prev.t<=12000&&Math.abs(rpm-prev.rpm)<=150&&Math.abs(speed-prev.speed)<=4;
  prev=context;
  if(!stable)continue;
  const regen=get('dpf_regen',15000).value;
  if(regen===1)continue;
  for(const item of measurements){
   if((item.regenOff||!item.gearbox)&&regen!==0)continue;
   const a=get(item.a, item.regenOff?12000:7500),b=item.b?get(item.b):null;
   if(a.value===null||b&&(b.value===null||Math.abs(a.timestamp_ms-b.timestamp_ms)>1500))continue;
   const gear=get('egs_gear').value,converter=get('egs_converter').value,oil=get('egs_oil_temp').value;
   if(item.gearbox&&(gear===null||gear<1||gear>8||converter===null||oil===null))continue;
   const key=[item.id,Math.floor(rpm/200),Math.floor(speed/10),Math.floor(coolant/10),
    b?Math.floor(b.value/item.targetStep):'-',item.gearbox?gear:'-',item.gearbox?converter:'-',
    item.id==='slip'?Math.floor(oil/10):'-'].join('/');
   const stamp=item.id+'/'+a.timestamp_ms;
   if(seen.has(stamp))continue;
   seen.add(stamp);
   const value=b&&!item.statusOnly?a.value-b.value:a.value;
   const group=bins.get(key)||{id:item.id,unit:item.unit,label:item.label,
    context:{rpmBand:Math.floor(rpm/200)*200,speedBand:Math.floor(speed/10)*10,
     coolantBand:Math.floor(coolant/10)*10,targetBand:b?Math.floor(b.value/item.targetStep)*item.targetStep:null,
     gear:item.gearbox?gear:null,converter:item.gearbox?converter:null,
     oilTempBand:item.id==='slip'?Math.floor(oil/10)*10:null},values:[],firstAt:a.timestamp_ms,lastAt:a.timestamp_ms};
   group.values.push(value);
   group.lastAt=a.timestamp_ms;
   bins.set(key,group);
  }
 }
 return [...bins].flatMap(([key,{values,...bin}])=>{
  if(values.length<3)return [];
  const center=median(values);
  return [{...bin,key,count:values.length,median:center,spread:median(values.map(x=>Math.abs(x-center)))}];
 });
}

export function matchedTrends(summaries){
 const bins=new Map();
 for(const summary of summaries){
  for(const entry of summary.bins){
   const key=summary.controllerKey+'|'+entry.key;
   const list=bins.get(key)||[];
   list.push({...entry,session:summary.id,time:summary.time});
   bins.set(key,list);
  }
 }
 return [...bins.values()].flatMap(list=>{
  if(list.length<2)return [];
  list.sort((a,b)=>a.time-b.time);
  const last=list.at(-1);
  const base=list.length>=4?list.slice(0,-2):list.slice(0,-1);
  const baseline=median(base.map(x=>x.median));
  const recent=list.slice(-2);
  const noise=median(base.map(x=>Math.abs(x.median-baseline)+x.spread));
  const sameDirection=recent.every(x=>x.median>baseline)||recent.every(x=>x.median<baseline);
  // A zero estimated spread is not evidence of a perfectly repeatable sensor.
  const observedShift=list.length>=4&&noise>0&&sameDirection&&recent.every(x=>Math.abs(x.median-baseline)>3*noise);
  return [{...last,baseline,observedShift,sessionCount:list.length,
    series:list.map(x=>({t:x.time,value:x.median,session:x.session}))}];
 }).sort((a,b)=>Number(b.observedShift)-Number(a.observedShift)||b.sessionCount-a.sessionCount);
}
