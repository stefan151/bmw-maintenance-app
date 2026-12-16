// SPDX-License-Identifier: GPL-3.0-or-later
const proposed = 'Optional preventive target from the project brief. Confirm applicability before enabling.';
export const components = [
 ['engine_oil','Engine oil and filter',7500,12],['air_filter','Engine air filter',15000,null],
 ['fuel_filter','Fuel filter',25000,null],['cabin_filter','Cabin filter',null,12],
 ['brake_fluid','Brake fluid',null,24],['coolant','Coolant',null,48],
 ['transmission_oil','Automatic transmission fluid and filter',90000,null],
 ['transfer_case','Transfer case fluid',70000,null],['front_differential','Front differential fluid',90000,null],
 ['rear_differential','Rear differential fluid',90000,null],['dpf_review','DPF diagnostic review',null,3],
 ['battery_check','Battery condition check',null,1],['timing_chain','Timing chain'],
 ['belts','Auxiliary drive belt and tensioners'],['ccv','Crankcase ventilation'],
 ['egr','EGR system'],['intake','Intake manifold'],['swirl_flaps','Swirl flaps'],
 ['glow_plugs','Glow plugs and controller'],['thermostat','Thermostat'],['turbo','Turbocharger'],
 ['engine_mounts','Engine mounts'],['gearbox_mounts','Transmission mounts'],['suspension','Suspension'],
 ['brakes','Brake pads and discs'],['tyres','Tyres'],['cooling','Cooling system'],
 ['dpf','DPF condition'],['battery','Battery replacement'],['egr_recall','EGR cooler recall verification'],
].map(([id,label,km=null,months=null])=>({id,label,km,months,source:km||months?proposed:'Condition and applicable inspection procedure'}));

const DAY = 86400000;
export function todayIso(now=new Date()){
 const n=new Date(now);
 return [String(n.getFullYear()).padStart(4,'0'),String(n.getMonth()+1).padStart(2,'0'),String(n.getDate()).padStart(2,'0')].join('-');
}

function dayTimestamp(value){
 if(typeof value!=='string'||!/^\d{4}-\d{2}-\d{2}$/.test(value))return null;
 const ms=Date.parse(value+'T00:00:00Z');
 return Number.isFinite(ms)&&new Date(ms).toISOString().slice(0,10)===value?ms:null;
}

export function addCalendarMonths(start, months){
 const ms=dayTimestamp(start);
 if(ms===null||!Number.isInteger(months)||months<1)return null;
 const d=new Date(ms);
 const month=new Date(Date.UTC(d.getUTCFullYear(),d.getUTCMonth()+months,1));
 const last=new Date(Date.UTC(month.getUTCFullYear(),month.getUTCMonth()+1,0)).getUTCDate();
 month.setUTCDate(Math.min(d.getUTCDate(),last));
 return month.toISOString().slice(0,10);
}

export function serviceSchedule(workspace, today=todayIso()){
 const currentDay=dayTimestamp(today);
 const current=workspace.odometer.find(r=>dayTimestamp(r.day)!==null&&r.day<=today);
 return components.map(component=>{
  const rule=workspace.rules[component.id];
  const records=workspace.services.filter(r=>r.component===component.id&&dayTimestamp(r.day)!==null&&r.day<=today);
  const last=records.reduce((best,r)=>!best||r.day>best.day?r:best,null);
  const conflicting=last&&records.some(r=>r.day===last.day&&r.km!==last.km);
  const dueDay=last&&rule?.months?addCalendarMonths(last.day,rule.months):null;
  const dueKm=last&&rule?.km&&!conflicting&&Number.isFinite(last.km)?last.km+rule.km:null;
  const days=dueDay===null||currentDay===null?null:(dayTimestamp(dueDay)-currentDay)/DAY;
  const km=dueKm===null||!Number.isFinite(current?.km)||current.day<last.day||current.km<last.km?null:dueKm-current.km;
  const state=days<0||km<0?'overdue':days===0||km===0?'due':
   rule?.km&&km===null||rule?.months&&days===null?'unknown':
   !rule?.km&&!rule?.months?'unscheduled':
   days!==null&&days<=30||km!==null&&km<=1000?'upcoming':'scheduled';
  return {...component,rule,last,dueDay,dueKm,days,remainingKm:km,state,conflicting};
 });
}

export function suggestedRule(component, usage){
 let {km,months}=component;
 if(component.id==='engine_oil'&&usage.use!=='city'&&!(usage.short_percent>=50))km=null;
 if(component.id==='battery_check'&&(!usage.winter||usage.use!=='city'&&!(usage.short_percent>=50)))months=null;
 return {km,months};
}

export function usageSummary(settings){
 return {
  annualKm:settings.annual_km??(Number.isFinite(settings.weekly_km)?Math.round(settings.weekly_km*52):null),
  annualSource:settings.annual_km!=null?'User estimate':Number.isFinite(settings.weekly_km)?'Weekly estimate × 52':'Unavailable',
  shortExposure:settings.use==='city'||settings.short_percent>=50,
 };
}
