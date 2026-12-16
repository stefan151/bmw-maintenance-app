// SPDX-License-Identifier: GPL-3.0-or-later
import {components,serviceSchedule,suggestedRule,todayIso,usageSummary} from './maintenance-rules.mjs';
import {maintenanceAnalysis,summarizeReport} from './maintenance-analysis.mjs';
import {scenarios,simulatedReports} from './maintenance-simulator.mjs';
import {formatValue} from './model.mjs';

const statuses={overdue:'Overdue',due:'Due',unknown:'Missing service evidence',upcoming:'Upcoming',scheduled:'Scheduled',unscheduled:'No interval set'};
const urgency=['overdue','due','upcoming','unknown','scheduled','unscheduled'];
const assessment={monitor:'Monitor',inspection:'Inspection recommended',historical:'Historical data',
 insufficient:'Insufficient data',unsupported:'Unsupported',no_abnormal:'No abnormal trend observed',
 attention:'Attention required',simulator:'Simulator data'};
const DAY=86400000;
const fmt=(n,u='')=>Number.isFinite(n)?formatValue(n)+(u?' '+u:''):'Unavailable';
const stamp=n=>Number.isFinite(n)?new Date(n).toLocaleString():'Unavailable';

function el(tag,text,cls){
 const item=document.createElement(tag);
 if(text!==undefined)item.textContent=text;
 if(cls)item.className=cls;
 return item;
}
function card(title,description){
 const item=el('article',undefined,'card space');
 item.append(el('h2',title));
 if(description)item.append(el('p',description,'sub'));
 return item;
}
function row(parent,label,value){
 const item=el('div',undefined,'status-row');
 item.append(el('span',label),el('strong',value));
 parent.append(item);
}
function select(options,value,label){
 const input=el('select');
 input.setAttribute('aria-label',label);
 for(const [key,description] of options){
  const option=el('option',description);option.value=key;input.append(option);
 }
 input.value=value;
 return input;
}
function button(label,action){
 const item=el('button',label,'button');
 item.type='button';
 item.addEventListener('click',action);
 return item;
}
function formField(form,label,name,{type='text',value='',max,required=false,options}={}){
 const wrap=el('label',label,'maintenance-field');
 const control=options?select(options,value,label):el('input');
 if(!options){
  control.type=type;
  if(type==='checkbox')control.checked=!!value;else control.value=value??'';
  if(type==='number'){control.min='0';control.step='any';if(max!==undefined)control.max=String(max);}
  if(type==='text'&&max!==undefined)control.maxLength=max;
  if(type==='date')control.max=todayIso();
 }
 control.name=name;control.required=required;
 wrap.append(control);form.append(wrap);
 return control;
}
function formSubmit(parent,label,onSave){
 const form=el('form',undefined,'maintenance-form');
 parent.append(form);
 form.addEventListener('submit',e=>{e.preventDefault();onSave(new window.FormData(form));});
 return {form,finish:()=>{const submit=el('button',label,'button primary');submit.type='submit';form.append(submit);}};
}
const number=(d,key)=>d.get(key)===''||d.get(key)===null?null:Number(d.get(key));
const plain=(d,key)=>String(d.get(key)||'');
const componentOptions=components.map(c=>[c.id,c.label]);

function plot(parent,title,series,{unit='',timeAxis=true}={}){
 const filtered=series.map(s=>({...s,points:s.points.filter(p=>Number.isFinite(p.t)&&Number.isFinite(p.value))})).filter(s=>s.points.length);
 if(!filtered.length){parent.append(el('p','No comparable readings for this chart.','sub'));return;}
 const canvas=el('canvas',undefined,'maintenance-chart');
 canvas.width=800;canvas.height=220;
 canvas.setAttribute('role','img');canvas.setAttribute('aria-label',title);
 parent.append(el('h3',title),canvas,el('p',filtered.map(s=>s.label).join(' · '),'sub'));
 if(!window.CanvasRenderingContext2D)return;
 const ctx=canvas.getContext('2d');
 if(!ctx)return;
 const points=filtered.flatMap(s=>s.points);
 const minx=Math.min(...points.map(p=>p.t)),maxx=Math.max(minx+1,...points.map(p=>p.t));
 const miny=Math.min(...points.map(p=>p.value)),maxy=Math.max(miny+1,...points.map(p=>p.value));
 const px=n=>46+(n-minx)/(maxx-minx)*726,py=n=>176-(n-miny)/(maxy-miny)*151;
 const colors=['#3db9df','#e3af58','#72ca91','#d088d2'];
 ctx.font='12px Segoe UI';
 ctx.fillStyle='#8196a6';
 ctx.fillText(fmt(maxy,unit),4,24);ctx.fillText(fmt(miny,unit),4,178);
 ctx.fillText(timeAxis?new Date(minx).toLocaleDateString():fmt(minx,'min'),46,201);
 ctx.fillText(timeAxis?new Date(maxx).toLocaleDateString():fmt(maxx,'min'),685,201);
 filtered.forEach((s,i)=>{
  ctx.beginPath();ctx.strokeStyle=colors[i%colors.length];ctx.lineWidth=2;
  s.points.forEach((p,n)=>n?ctx.lineTo(px(p.t),py(p.value)):ctx.moveTo(px(p.t),py(p.value)));
  ctx.stroke();
  for(const p of s.points){ctx.beginPath();ctx.arc(px(p.t),py(p.value),2.5,0,Math.PI*2);ctx.fillStyle=ctx.strokeStyle;ctx.fill();}
 });
}

export function createMaintenanceView(api,notify){
 const root=el('div');
 const store=request=>api('x5_maintenance',{request});
 let profiles=[],workspace=null,summaries=[],history=[],busy=false,error='',started=false;
 let tab='schedule',range=90,filter='',demo='',evidenceNote='';
 let currentProfile=null;
 function act(f){
  if(busy)return;
  busy=true;error='';evidenceNote='';render();
  Promise.resolve().then(f).catch(e=>{error=e?.message||String(e);notify(error,true);}).finally(()=>{busy=false;render();});
 }
 async function list(id=currentProfile){
  profiles=await store({action:'list'});
  currentProfile=profiles.some(p=>p.id===id)?id:profiles[0]?.id??null;
  workspace=currentProfile?await store({action:'workspace',profile:currentProfile}):null;
 }
 async function update(action,data){
  await store({action,profile:currentProfile,...data});
  await list();
 }
 async function refreshHistory(){
  history=await api('x5_history');
 }
 async function loadEvidence(){
  const cutoff=Date.now()-range*DAY;
  const selected=workspace.reports.filter(r=>r.started_at_ms>=cutoff).slice(0,14);
  const finished=[];
  let skipped=0,limited=0;
  for(const link of selected){
   try{
    const report=await api('x5_load',{id:link.session_id});
    if(report.mode!==workspace.profile.provenance){skipped++;continue;}
    let cursor=0, archived=[],more=false;
    for(let page=0;page<4;page++){
     const r=await store({action:'recordings',profile:currentProfile,session:report.id,after:cursor});
     archived.push(...r.samples);more=r.truncated;
     if(!more||!Number.isFinite(r.cursor)||r.cursor<=cursor)break;
     cursor=r.cursor;
    }
    if(more)limited++;
    const unique=new Map(archived.map(s=>[s.timestamp_ms,s]));
    for(const sweep of report.samples||[])if(!unique.has(sweep.timestamp_ms))unique.set(sweep.timestamp_ms,sweep);
    const summary=summarizeReport({...report,samples:[...unique.values()]},
     {source:link.attribution==='manual'?'manual_report':archived.length?'archive':'saved_report'});
    const compact={dpf:summary.dpf.events.slice(-100),warm:{state:summary.warm.state,initial:summary.warm.initial??null,peak:summary.warm.peak??null},
     source:summary.source,timestamp_ms:summary.time};
    await store({action:'evidence',profile:currentProfile,session:report.id,summary:compact});
    finished.push(summary);
   }catch{skipped++;}
  }
  summaries=finished;
  evidenceNote=`${finished.length} saved ${finished.length===1?'report':'reports'} analysed.${skipped?' '+skipped+' reports could not be checked.':''}${limited?' '+limited+' long archives were capped.':''}`;
 }
 function profileForm(parent,existing=null){
  const section=card(existing?'Edit vehicle profile':'Create a vehicle profile',
   'Driving patterns and odometer entries are entered manually. Diagnostic recordings cover only the time the cable was connected.');
  const {form,finish}=formSubmit(section,existing?'Save profile':'Create profile',d=>act(async()=>{
   const fields=['model_year','city_percent','short_percent','trip_km','trip_minutes','weekly_km','annual_km','long_trips_month','cold_starts_week','parking_days'];
   const settings={name:plain(d,'name'),use:plain(d,'use'),winter:d.has('winter'),...Object.fromEntries(fields.map(k=>[k,number(d,k)]))};
   const result=await store({action:'profile',id:existing?.id,provenance:existing?.provenance??plain(d,'provenance'),settings});
   summaries=[];demo='';await list(result.id);
  }));
  const s=existing?.settings??{};
  formField(form,'Vehicle name','name',{value:s.name,max:64,required:true});
  if(!existing)formField(form,'Profile type','provenance',{value:'vehicle',options:[['vehicle','Vehicle'],['simulator','Simulator']]});
  formField(form,'Driving profile','use',{value:s.use??'city',options:[['city','Predominantly city'],['mixed','Mixed'],['highway','Predominantly highway'],['custom','Custom']]});
  for(const [key,label,max] of [
   ['model_year','Model year',2100],['city_percent','City driving (%)',100],['short_percent','Short trips (%)',100],
   ['trip_km','Typical distance (km)',2000],['trip_minutes','Typical duration (minutes)',1440],['weekly_km','Weekly mileage (km)',10000],
   ['annual_km','Annual estimate (km)',500000],['long_trips_month','Longer trips per month',100],['cold_starts_week','Cold starts per week',100],
   ['parking_days','Typical extended parking (days)',365]
  ])formField(form,label,key,{type:'number',value:s[key],max});
  formField(form,'Winter use','winter',{type:'checkbox',value:s.winter});
  finish();parent.append(section);
 }
 function config(parent){
  profileForm(parent,workspace.profile);
  const odometer=card('Odometer history','Enter the dashboard reading and the date you observed it.');
  const o=formSubmit(odometer,'Save odometer',d=>act(()=>update('odometer',{day:plain(d,'day'),km:number(d,'km')})));
  formField(o.form,'Observation date','day',{type:'date',value:todayIso(),required:true});
  formField(o.form,'Odometer (km)','km',{type:'number',required:true,max:3000000});o.finish();
  for(const r of workspace.odometer.slice(0,8))row(odometer,r.day,fmt(r.km,'km'));
  parent.append(odometer);
  const links=card('Saved diagnostic reports',
   'Associate a saved session with this profile before analysing it. Simulator sessions stay in simulator profiles.');
  links.append(button('Load saved report list',()=>act(refreshHistory)));
  const choices=history.filter(r=>r.mode===workspace.profile.provenance&&!workspace.reports.some(x=>x.session_id===r.id))
   .map(r=>[r.id,`${stamp(r.started_at_ms)} · ${r.mode} · ${r.samples} samples`]);
  if(choices.length){
   const f=formSubmit(links,'Associate report',d=>act(()=>update('attach',{session:plain(d,'session'),manual:d.has('manual')})));
   formField(f.form,'Saved report','session',{options:choices,value:choices[0][0]});
   formField(f.form,'I confirm attribution if this report has no full VIN','manual',{type:'checkbox'});f.finish();
  }
  for(const r of workspace.reports.slice(0,12))row(links,stamp(r.started_at_ms),r.attribution==='manual'?'Manually attributed':r.attribution==='vin'?'Full VIN matched':'Simulator');
  parent.append(links);
 }
 function schedule(parent){
  const scheduleCard=card('Maintenance schedule',
   'Enable distance or calendar intervals in the rule editor. The first limit reached determines when a service is due. BMW CBS evidence is shown separately.');
  const componentFilter=select([['','All components'],...componentOptions],filter,'Filter maintenance components');
  componentFilter.addEventListener('change',()=>{filter=componentFilter.value;render();});
  scheduleCard.append(componentFilter);
  const rows=serviceSchedule(workspace).filter(c=>!filter||c.id===filter)
   .sort((a,b)=>urgency.indexOf(a.state)-urgency.indexOf(b.state));
  for(const c of rows){
   const detail=el('details');
   detail.append(el('summary',`${c.label} · ${statuses[c.state]}`));
   row(detail,'Last recorded service',c.last?`${c.last.day} · ${fmt(c.last.km,'km')}`:'Unavailable');
   row(detail,'Due date',c.dueDay??'Unavailable');row(detail,'Due odometer',fmt(c.dueKm,'km'));
   row(detail,'Remaining',`${fmt(c.days,'days')} · ${fmt(c.remainingKm,'km')}`);
   detail.append(el('p',c.conflicting?'Same-day records disagree on mileage. Check the service evidence.':c.source,'sub'));
   const proposed=suggestedRule(c,workspace.profile.settings);
   if(proposed.km||proposed.months)detail.append(el('p',`Proposed interval for this profile: ${fmt(proposed.km,'km')} / ${fmt(proposed.months,'months')}. Review before saving.`,'sub'));
   const f=formSubmit(detail,'Save interval',d=>act(()=>update('rule',{component:c.id,km:number(d,'km'),months:number(d,'months')})));
   formField(f.form,'Interval (km)','km',{type:'number',value:c.rule?.km,max:3000000});
   formField(f.form,'Interval (calendar months)','months',{type:'number',value:c.rule?.months,max:240});
   if(proposed.km||proposed.months)f.form.append(button('Fill proposed interval',()=>{
    f.form.elements.km.value=proposed.km??'';f.form.elements.months.value=proposed.months??'';
   }));
   f.finish();scheduleCard.append(detail);
  }
  parent.append(scheduleCard);
 }
 function services(parent){
  const section=card('Service history','Log completed work, including the odometer and any details you need later.');
  const f=formSubmit(section,'Record completed service',d=>act(()=>update('service',{
   component:plain(d,'component'),day:plain(d,'day'),km:number(d,'km'),cost:number(d,'cost'),
   ...Object.fromEntries(['currency','parts','fluid','notes','invoice'].map(k=>[k,plain(d,k)]))
  })));
  formField(f.form,'Component','component',{options:componentOptions,value:filter||componentOptions[0][0]});
  formField(f.form,'Completion date','day',{type:'date',value:todayIso(),required:true});
  formField(f.form,'Odometer (km)','km',{type:'number',max:3000000});
  formField(f.form,'Cost','cost',{type:'number',max:1000000});
  for(const [key,label,max] of [['currency','Currency',8],['parts','Parts',240],['fluid','Fluid specification',160],['notes','Notes',750],['invoice','Invoice reference',160]])formField(f.form,label,key,{max});
  f.finish();
  const serviceFilter=select([['','All components'],...componentOptions],filter,'Filter service history');
  serviceFilter.addEventListener('change',()=>{filter=serviceFilter.value;render();});
  section.append(serviceFilter);
  const logged=workspace.services.filter(r=>!filter||r.component===filter);
  if(!logged.length)section.append(el('p','No completed services recorded for this selection.','sub'));
  for(const r of logged){
   const d=el('details');d.append(el('summary',`${r.day} · ${components.find(c=>c.id===r.component)?.label||r.component}`));
   row(d,'Odometer',fmt(r.km,'km'));row(d,'Cost',fmt(r.cost,r.currency));
   for(const [field,label] of [['parts','Parts'],['fluid','Fluid'],['invoice','Invoice reference'],['notes','Notes']])if(r[field])row(d,label,r[field]);
   section.append(d);
  }
  parent.append(section);
 }
 function diagnostic(parent){
  const toolbar=card('Diagnostic evidence','Review saved measurements and their limits. This view does not start ECU operations.');
  const period=select([7,30,90,365].map(n=>[n,n+' days']),String(range),'Evidence date range');
  period.addEventListener('change',()=>{range=Number(period.value);summaries=[];render();});
  const demoControl=select([['','Saved vehicle or simulator reports'],...scenarios],demo,'Synthetic scenario');
  demoControl.addEventListener('change',()=>{demo=demoControl.value;render();});
  toolbar.append(period,demoControl,button('Analyse saved reports',()=>act(loadEvidence)));
  if(evidenceNote)toolbar.append(el('p',evidenceNote,'sub'));
  if(demo)toolbar.append(el('p','Simulator data. Scenario results are synthetic and separate from saved vehicle evidence.','warning-strip'));
  parent.append(toolbar);
  const result=demo?maintenanceAnalysis({provenance:'simulator',settings:{use:demo==='city'?'city':'custom'}},
   simulatedReports(demo).map(s=>summarizeReport(s,{source:'simulator'}))):maintenanceAnalysis(workspace.profile,summaries);
  if(!demo&&!summaries.length)parent.append(card('No evidence analysed','Associate saved reports under Configuration, then choose Analyse saved reports.'));
  for(const a of result.observations){
   const section=card(a.title,`${demo||workspace.profile.provenance==='simulator'?'Simulator data · ':''}${assessment[a.state]} · ${a.evidence}`);
   const detail=el('details');detail.append(el('summary','Evidence and next action'));
   for(const [k,label] of [['why','Why it matters'],['alternatives','Other explanations'],['action','Next action'],['quality','Data quality'],['rule','Source']])row(detail,label,a[k]);
   section.append(detail);parent.append(section);
  }
  const dpf=result.dpf;
  const d=card('DPF regeneration history',
   demo||workspace.profile.provenance==='simulator'?'Simulator data. Counts and charts use synthetic readings.':
    'The event list covers observed periods. Missing cycles and interrupted recordings are tracked separately.');
  row(d,'Last confirmed completion',stamp(dpf.last));row(d,'Median and average interval',`${fmt(dpf.medianKm,'km')} / ${fmt(dpf.averageKm,'km')}`);
  row(d,'Median engine operating hours',fmt(dpf.medianHours,'h'));
  row(d,'Completed / suspected interrupted / incomplete',`${dpf.completed} / ${dpf.suspected} / ${dpf.incomplete}`);
  row(d,'Contradictory controller acquisitions',String(dpf.contradictory));
  plot(d,'Distance at observed completions',[{label:'Observed interval',points:dpf.events.filter(e=>e.status==='completed').map(e=>({t:e.end,value:e.distanceKm}))}],{unit:'km'});
  const sootSeries=(demo?simulatedReports(demo).map(s=>summarizeReport(s)):summaries).slice(-4)
   .map(s=>({label:stamp(s.time),points:s.dpf.soot}));
  plot(d,'Calculated soot mass',sootSeries,{unit:'g'});
  for(const e of dpf.events.slice(-12).reverse()){
   const info=el('details');info.append(el('summary',`${stamp(e.start)} · ${e.status.replaceAll('_',' ')}`));
   for(const [k,label] of [['reason','Evidence'],['durationSeconds','Observed duration (s)'],['sootBefore','Soot before (g)'],['sootAfter','Soot after (g)'],['pressureBefore','Matched pressure before (kPa)'],['pressureAfter','Matched pressure after (kPa)'],['maxExhaust','Maximum captured exhaust temperature (°C)'],['coolantAtStart','Coolant at first observation (°C)']])
    row(info,label,typeof e[k]==='string'?e[k]:fmt(e[k]));
   d.append(info);
  }
  parent.append(d);
  const warm=card('Engine warm-up','Coolant traces begin at the first continuous engine-on observation. The 75 °C marker is related BMW regeneration guidance.');
  plot(warm,'Coolant versus elapsed engine-on time',result.warm.slice(-4).map(w=>({label:stamp(w.time),
   points:w.points.map(p=>({t:(p.t-w.points[0].t)/60000,value:p.temp}))})),{unit:'°C',timeAxis:false});
  for(const w of result.warm.slice(-10).reverse())row(warm,stamp(w.time),
   `${fmt(w.initial,'°C')} → ${fmt(w.final,'°C')} · ${fmt(w.drivingSeconds/60,'min moving')} · ${w.state.replaceAll('_',' ')}`);
  parent.append(warm);
  const battery=card('Battery, CBS and drivetrain evidence','ECU voltage is labelled by observed engine state. The dashboard keeps BMW CBS evidence separate from the preventive schedule.');
  for(const b of result.batteries.slice(-5).reverse()){
   const detail=el('details');detail.append(el('summary',stamp(b.time)+' · Electrical evidence'));
   const readings=b.battery;
   row(detail,'Engine running median',fmt(readings.running.median,'V'));row(detail,'Engine stopped median',fmt(readings.stopped.median,'V'));
   if(readings.registration.length)row(detail,'Recorded registration odometers',readings.registration.map(n=>fmt(n,'km')).join(' · '));
   if(readings.cbs)row(detail,'Raw CBS date fields',`${readings.cbs.display_day} / ${readings.cbs.display_month} / ${readings.cbs.display_year}`);
   battery.append(detail);
  }
  for(const r of result.recent.find(s=>s.transfer.length)?.transfer.slice(0,19)||[])row(battery,r.label,fmt(r.value,r.unit));
  if(!result.batteries.length)battery.append(el('p','No electrical observations in the selected recordings.','sub'));
  parent.append(battery);
  const trends=card('Matched powertrain trends','Only values in similar measured operating bands are compared. Open a group to see its conditions and evidence.');
  if(!result.trends.length)trends.append(el('p','Insufficient comparable data. Record steady operation on two or more sessions with matching controller identities.','sub'));
  for(const group of result.trends.slice(0,18)){
   const detail=el('details');
   const c=group.context;
   detail.append(el('summary',`${group.label} · ${group.observedShift?'Monitor':'Recorded comparison'} · ${group.sessionCount} sessions`));
   row(detail,'Operating bands',`${c.rpmBand}+ rpm · ${c.speedBand}+ km/h · ${c.coolantBand}+ °C${c.gear!==null?' · Gear '+c.gear+' · converter state '+c.converter:''}`);
   row(detail,'Baseline → latest',`${fmt(group.baseline,group.unit)} → ${fmt(group.median,group.unit)}`);
   plot(detail,group.label,[{label:'Session median',points:group.series}],{unit:group.unit});
   trends.append(detail);
  }
  parent.append(trends);
 }
 function render(){
  root.replaceChildren();
  if(error)root.append(el('p',error,'warning-strip'));
  if(busy){root.append(card('Loading maintenance data'));return;}
  const top=card('Vehicle profile','Your maintenance workspace is local to this computer.');
  if(profiles.length){
   const picker=select(profiles.map(p=>[p.id,`${p.name}${p.provenance==='simulator'?' · Simulator':''}`]),currentProfile,'Vehicle profile');
   picker.addEventListener('change',()=>act(async()=>{summaries=[];demo='';await list(picker.value);}));
   top.append(picker);
  }
  top.append(button('Import maintenance backup',()=>act(async()=>{
   const restored=await store({action:'import'});
   if(restored){summaries=[];demo='';await list(restored.id);}
  })));
  root.append(top);
  if(!workspace){profileForm(root);return;}
  const s=workspace.profile.settings,usage=usageSummary(s),odometer=workspace.odometer[0];
  row(top,'Current odometer (user entry)',odometer?`${fmt(odometer.km,'km')} · ${odometer.day}`:'Unavailable');
  row(top,'Vehicle age (from model year)',s.model_year?fmt(new Date().getFullYear()-s.model_year,'years'):'Unavailable');
  row(top,'Driving profile (user entry)',s.use);
  row(top,'Typical trip and short-trip share',`${fmt(s.trip_km,'km')} · ${fmt(s.short_percent,'%')}`);
  row(top,'Estimated annual mileage',`${fmt(usage.annualKm,'km')} · ${usage.annualSource}`);
  const planned=serviceSchedule(workspace);
  const due=planned.filter(r=>r.state==='due'||r.state==='overdue');
  const upcoming=planned.filter(r=>r.state==='upcoming');
  row(top,'Due or overdue',due.length?due.map(r=>r.label).join(' · '):'No due items established');
  row(top,'Upcoming',upcoming.length?upcoming.map(r=>r.label).join(' · '):'No upcoming items established');
  const checked=workspace.reports.filter(r=>r.analysis_version===1).length;
  row(top,'Evidence',evidenceNote||(checked?`${checked} reports have stored summaries. Reanalyse to refresh the charts.`:
   'Saved recordings have not been reviewed in this workspace view.'));
  if(workspace.profile.provenance==='simulator')top.append(el('p','Simulator profile. Data shown here is separate from vehicle history.','warning-strip'));
  top.append(button('Save JSON backup',()=>act(()=>store({action:'export_json',profile:currentProfile}))),
   button('Export services CSV',()=>act(()=>store({action:'export_csv',profile:currentProfile}))));
  const navigation=el('div',undefined,'actions space');
  for(const [key,label] of [['schedule','Schedule'],['services','Service history'],['diagnostics','Diagnostic evidence'],['config','Configuration'],['new','New vehicle']]){
   const link=button(label,()=>{tab=key;render();});link.setAttribute('aria-pressed',String(tab===key));navigation.append(link);
  }
  root.append(navigation);
  ({schedule,services,diagnostics:diagnostic,config,new:p=>profileForm(p)})[tab](root);
 }
 return function mount(container){
  container.append(root);
  if(!started){started=true;act(()=>list());}
 };
}
