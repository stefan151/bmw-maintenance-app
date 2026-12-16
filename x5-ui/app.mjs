// SPDX-License-Identifier: GPL-3.0-or-later
import {channelDefinitions,formatValue,formatReading,chartPoints,latestReadings,faultRows,compareReports,workshopReadiness} from './model.mjs';
import {createMaintenanceView} from './maintenance-view.mjs';
import {dpfAssessment,regenerationGuide,regenerationSources} from './health.mjs';
import {recordingPresets,presetChannels,traceChannels,markerContext,powertrainGuidance} from './powertrain.mjs';
import {personalizationOptions,optionSource,libraryResearch,normalizePreferences,displayedSpeed} from './customization.mjs';
function loadPreferences(){try{return normalizePreferences(JSON.parse(window.localStorage.getItem('x5-workspace-v1')),channelDefinitions);}catch{return normalizePreferences(null,channelDefinitions);}}
function savePreferences(){preferences=normalizePreferences(preferences,channelDefinitions);document.documentElement.dataset.theme=preferences.theme;try{window.localStorage.setItem('x5-workspace-v1',JSON.stringify(preferences));}catch{notify('Appearance changes apply now, but Windows app storage could not retain these preferences.',true);}}
function appearanceControls(parent){
 const details=node('details','capture-field');details.append(node('summary','','Dashboard appearance and units'));
 const theme=node('select');theme.setAttribute('aria-label','Application colour theme');
 for(const [value,label] of [['midnight','Midnight blue'],['graphite','Graphite'],['amber','Warm amber']]){const o=node('option','',label);o.value=value;theme.append(o);}theme.value=preferences.theme;
 theme.addEventListener('change',()=>{preferences.theme=theme.value;savePreferences();});
 const units=node('select');units.setAttribute('aria-label','Desktop speed unit');for(const value of ['km/h','mph']){const o=node('option','',value);o.value=value;units.append(o);}units.value=preferences.speedUnit;
 units.addEventListener('change',()=>{preferences.speedUnit=units.value;savePreferences();render();});
 append(details,node('label','','Windows application theme'),theme,node('label','','Desktop speed display'),units,node('p','sub','These preferences customise this Windows application. Factory CIC appearance and the instrument cluster require their own supported vehicle features.'));
 const list=node('div','pin-options');list.append(node('p','sub','Choose up to six dashboard measurements.'));
 for(const [id,label] of channelDefinitions.filter(c=>c[0]!=='speed')){const box=node('input','history-check');box.type='checkbox';box.checked=preferences.pinned.includes(id);box.setAttribute('aria-label',`Pin ${label}`);box.addEventListener('change',()=>{if(box.checked&&preferences.pinned.length===6){box.checked=false;notify('Choose at most six pinned measurements.',true);return;}preferences.pinned=box.checked?[...preferences.pinned,id]:preferences.pinned.filter(v=>v!==id);savePreferences();render();});append(list,append(node('label'),box,document.createTextNode(' '+label)));}
 details.append(list);parent.append(details);
}
function desktopDashboard(parent,s){
 const panel=card('Desktop live dashboard','ECU measurements in this Windows app · vehicle instrument-cluster coding is separate.');panel.classList.add('dashboard');
 const layout=node('div','dashboard-layout'),hero=node('div','speed-hero'),speed=latestReadings(s).find(r=>r.id==='speed');
 const value=displayedSpeed(speed,preferences.speedUnit);append(hero,node('span','eyebrow','VEHICLE SPEED · OBD'),node('div','speed-number',formatValue(value)),node('div','speed-unit',preferences.speedUnit));
 const age=node('div','sensor-note');hero.append(age);layout.append(hero);
 const pins=node('div','dashboard-pins');for(const id of preferences.pinned){const definition=channelDefinitions.find(c=>c[0]===id),r=latestReadings(s).find(r=>r.id===id),p=stat(definition[1],formatReading(r),r?`Recorded ${time(r.timestamp_ms)}`:'Read a supported measurement',definition[2]);p.classList.add('dashboard-pin');pins.append(p);}layout.append(pins);panel.append(layout);appearanceControls(panel);parent.append(panel);
 const tick=()=>{const elapsed=Number.isFinite(speed?.timestamp_ms)?Math.max(0,Math.floor((Date.now()-speed.timestamp_ms)/1000)):null;hero.classList.toggle('stale',value===null||!viewed&&(elapsed===null||elapsed>30)||!connected());age.textContent=value===null?'Unavailable · requires an advertised, successful OBD speed read':viewed?`Saved measurement · ${time(speed.timestamp_ms)}`:`Recorded ${time(speed.timestamp_ms)} · ${elapsed===null?'unknown age':elapsed+' s ago'}`;};
 tick();return tick;
}
function dpfPanel(parent,s){
 const panel=card('DPF status and next checks','Read-only evidence · this panel never authorises or requests a regeneration.');panel.classList.add('space');const body=node('div');panel.append(body);
 const guide=node('details','capture-field');guide.append(node('summary','','What regeneration does and how to approach it'));const steps=node('ol','steps');for(const text of regenerationGuide)steps.append(node('li','',text));guide.append(steps);for(const text of regenerationSources)guide.append(node('p','sub',text));panel.append(guide);parent.append(panel);let signature='';
 const update=()=>{const a=dpfAssessment(s,{historical:!!viewed,connected:connected()});const next=JSON.stringify(a);if(signature===next)return;signature=next;body.replaceChildren();sectionHead(body,a.title,badge(a.state.toUpperCase(),a.tone));body.append(node('p','sub',a.message));const values=node('div','dpf-facts');for(const f of a.facts){const row=node('div','status-row');append(row,node('span','',f.label),node('span','',f.value===null?'Unavailable':`${formatReading(f)}${f.unit?' '+f.unit:''}`));values.append(row);}body.append(values);body.append(node('p','sub',a.faults===null?'DDE fault memory is unavailable in this report.':a.faults.length?`Recorded DDE codes: ${a.faults.join(', ')}. Raw status interpretation remains separate; a stored code alone does not establish that it is currently active or blocking regeneration.`:'The recorded DDE fault read returned no codes. Fuel reserve, oil level and other service prerequisites still require checking.'));};
 update();return update;
}
function upgradeEvidence(parent, session) {
 const grid = node('div', 'grid equal space');
 const tailgate = card('Close the tailgate from the key', 'Read the remote-closing setting from a matched E70 tailgate module.');
 const identity = session?.identities?.find(item => item.address === 0x6B);
 const capture = session?.module_details?.find(item => item.address === 0x6B);
 kv(tailgate, 'Module', identity ? `${identity.profile || 'Unmapped'} · part ${identity.part_number} · coding ${hex(identity.coding_index)}` : 'Awaiting live identification');
 const definition = identity?.profile === 'HKL_70' && Number.isInteger(identity.coding_index) && identity.coding_index >= 0 && identity.coding_index <= 255
   ? `HKL_70.C${identity.coding_index.toString(16).padStart(2, '0').toUpperCase()}` : 'HKL_70.Cxx · exact index from the vehicle';
 kv(tailgate, 'Coding definition', definition);
 const readTailgate = button('Read tailgate coding reference', () => operation(async () => {
   try {
     current = await api('x5_inspect', {address: 0x6B, coding: true});
     notify('Tailgate settings read and saved.');
   } catch (error) { await refreshCurrent(); throw error; }
 }), 'button');
 readTailgate.dataset.inspectAddress = 0x6B;
 tailgate.append(readTailgate);
 if (capture) {
   tailgate.append(node('p', 'sub', `${capture.finished ? 'Read sequence complete' : 'Partial capture'} · ${time(capture.started_at_ms)}`));
   if (capture.stop_reason) tailgate.append(node('p', 'warning-text', capture.stop_reason));
   for (const item of capture.items) appendReadEvidence(tailgate, item);
 }
 tailgate.append(node('p', 'sub', 'This quick reference reads C03 and matched C13 modules. Prepare remote tailgate closing above uses the matched C13 profile and saves the complete original coding before review.'));
 const cic = card('Factory iDrive and maps', 'Software identification, factory shortcuts and navigation update eligibility.');
 const software = session?.cic_software;
 const readSoftware = button('Read CIC software reference', () => operation(async () => {
   try {
     current = await api('x5_cic_software');
     notify('CIC software reference saved for review.');
   } catch (error) { await refreshCurrent(); throw error; }
 }), 'button');
 readSoftware.dataset.inspectAddress = 0x63;
 cic.append(readSoftware);
 if (software) {
   kv(cic, 'Head unit', `${software.identity.part_number} · coding ${hex(software.identity.coding_index)}`);
   appendReadEvidence(cic, software.version);
 }
 const setup = node('details', 'capture-field');
 setup.append(node('summary', '', 'Set up factory iDrive without hardware changes'));
 setup.append(node('p', 'sub', 'Highlight an often-used destination, contact or source and hold a numbered preset button to save a shortcut. On supported screens, press OPTION and select Split screen. Move the controller right to choose the secondary view.'));
 setup.append(node('p', 'sub', 'A new launcher or wallpaper requires a verified CIC software path. Read the version to identify the installed software.'));
 const maps = node('details', 'capture-field');
 maps.append(node('summary', '', 'Check map update eligibility'));
 maps.append(node('p', 'sub', 'Check the installed map family in iDrive. Ask BMW which releases your activation covers and confirm street and address coverage in your region before buying an update.'));
 maps.append(node('p', 'sub', 'BMW installs matching map media through iDrive with the applicable FSC activation. This software reference cannot establish purchase or subscription eligibility.'));
 append(cic, setup, maps);
 exportsBar(cic);
 append(grid, tailgate, cic);
 parent.append(grid);
}
function appendReadEvidence(parent, item) {
 const details = node('details', 'capture-field');
 const setting = !item.error && /^(Digital speed page|Remote tailgate closing): (Enabled|Disabled) \(/.test(item.value || '');
 append(details, node('summary', '', setting ? item.value : `${item.label} · ${item.error ? 'Unavailable' : 'Read'}`),
   node('p', 'sub', item.error || item.value), node('pre', '', `TX ${item.request}\nRX ${item.response || 'No response'}`));
 parent.append(details);
}
function prepareComfortCoding(feature,direction='enable',backupId=null,draft=null){
 return operation(async()=>{
  try{
   const request={feature,direction,backupId};
   if(draft)request.draft=draft;
   current=await api('x5_prepare_coding',request);
   if(draft)factoryEvidence=reportKey();
   notify('Complete original coding and checksum saved. Review the selected change before writing.');
  }catch(error){await refreshCurrent();throw error;}
 });
}
function comfortCodingControls(parent,s){
 const area=card('Code factory comfort features','Matched E70 modules · original coding saved automatically · explicit write confirmation');
 const features=[
  ['digital_speed','Digital speed in the BC display','Adds the numeric speed page selected with the BC button on the indicator stalk.','digital speed'],
  ['digital_speed_correction','Digital speed correction','Enables the cluster’s factory correction for its digital speed page.','digital speed correction'],
  ['empty_bc_page','Empty board-computer page','Adds a blank page to the board-computer display cycle.','empty BC page'],
  ['remote_tailgate_closing','Close the tailgate from the key','Enables the two remote-closing flags in the matched C13 powered-tailgate module. Keep the tailgate closed and its movement area clear while coding.','remote tailgate closing'],
  ['cic_service_history','iDrive service-history menu','Shows the factory menu where supported by the matched CIC. Existing service records stay as recorded.','iDrive service history'],
 ];
 const grid=node('div','grid equal');
 for(const [feature,label,description,action] of features){const box=card(label,description),b=button('Prepare '+action,()=>prepareComfortCoding(feature),'button primary');b.dataset.codingAction='prepare';box.append(b);grid.append(box);}area.append(grid);
 append(area,node('p','warning-text','Use ignition on, engine off, vehicle stationary and stable external battery support. Preparation reads every declared coding block. The cluster and tailgate use a module restart. CIC uses master copy and reference CRC. The app verifies all declared blocks after finalization.'));
 const find=button('Find original comfort-coding backups',()=>operation(async()=>{comfortBackups=await api('x5_coding_backups');notify(comfortBackups.length?'Matching coding backups loaded.':'No original comfort backup found. Preparation creates one automatically.');}),'button small');find.dataset.idleControl='coding-backup';area.append(find);
 const imp=button('Import comfort-coding backup',()=>operation(async()=>{const id=await api('x5_import_coding_backup');if(id){comfortBackups=await api('x5_coding_backups');notify('Coding backup and adjacent checksum validated.');}}),'button small');imp.dataset.idleControl='coding-backup';area.append(imp);
 if(comfortBackups.length){const select=node('select');select.setAttribute('aria-label','Original comfort coding backup');for(const b of comfortBackups){const opt=node('option','',`${b.label} · ${time(b.timestamp_ms)} · ${b.mode.toUpperCase()} · ${b.id}`);opt.value=b.id;select.append(opt);}area.append(select);
  const restore=button('Prepare original comfort-coding restore',()=>{const saved=comfortBackups.find(b=>b.id===select.value);if(saved)return prepareComfortCoding(saved.feature,'restore_original',saved.id);},'button');restore.dataset.codingAction='prepare';area.append(restore);
  const exp=button('Export selected comfort backup',()=>operation(async()=>{const path=await api('x5_export_coding_backup',{id:select.value});if(path)notify('Backup JSON and SHA-256 copied. Keep both files together.');}),'button small');exp.dataset.idleControl='coding-backup';area.append(exp);
 }
 appendCodingReview(area);
 for(const a of (s?.coding_actions||[]).slice(-4).reverse()){const entry=node('div','capture-field');sectionHead(entry,features.find(f=>f[0]===a.feature)?.[1]||'Comfort coding',badge(a.status,['verified_after_restart','save_acknowledged_read_back'].includes(a.status)?'good':'warn'));append(entry,node('p','sub',a.message),node('p','sub',`Original backup ${a.backup_id} · ${time(a.timestamp_ms)}`));for(const step of a.steps||[])entry.append(node('p','sub',`${step.name}: ${step.status}${step.response?' · RX '+step.response:''}`));area.append(entry);}
 parent.append(area);
}
function appendCodingReview(parent,fromFactory=false){
 const p=!viewed?current?.coding_plan:null;
 if(p){const review=card(p.summary,`${p.mode.toUpperCase()} · ${p.definition} · ECU ${hex(p.target)} · block ${p.block.toString(16).toUpperCase()}`);review.classList.add('space');
  kv(review,'Backup saved',p.backup_path);kv(review,'Measured ECU supply',`${p.ecu_supply_v.toFixed(2)} V`);kv(review,'Change',`${p.changes.length} byte${p.changes.length===1?'':'s'} including any required checksum`);
  const details=node('details','capture-field');append(details,node('summary','','Review exact byte changes and backup checksum'),node('pre','',p.changes.map(c=>`Byte ${c.offset}: ${hex(c.before)} → ${hex(c.after)} · ${c.purpose}`).join('\n')),node('pre','',`SHA-256 ${p.backup_sha256}`));review.append(details);
  const exp=button('Export this original coding backup',()=>operation(async()=>{const path=await api('x5_export_coding_backup',{id:p.backup_id});if(path)notify('Original coding backup and checksum copied.');}),'button small');exp.dataset.idleControl='coding-backup';review.append(exp);
  const check=node('input','history-check');check.type='checkbox';check.setAttribute('aria-label','Comfort coding parked power and backup conditions');
  const safety=' I have checked the saved backup, switched the engine off, kept the car stationary, and connected stable external power.';
  append(review,append(node('label','check-line'),check,document.createTextNode(safety+(p.feature==='remote_tailgate_closing'?' The tailgate is closed and its movement area is clear.':''))));
  const input=node('input');input.autocomplete='off';input.setAttribute('aria-label','Comfort coding confirmation');
  const apply=button('Apply reviewed comfort coding',()=>operation(async()=>{
   $('progress').hidden=false;$('progress-bar').removeAttribute('value');$('progress-text').textContent='Checking, applying and verifying comfort coding…';
   try{
    current=await api('x5_apply_coding',{id:p.id,confirmation:input.value,conditionsConfirmed:check.checked});
    const outcome=current.session.coding_actions.at(-1).message;
    if(fromFactory){
     for(const [key,item] of stagedSettings)if(item.definition===p.definition)stagedSettings.delete(key);
     factoryDraft=null;
     try{await loadFactory(true);}catch{notify(`${outcome} Refresh the catalogue to see the new coding.`);return;}
    }
    notify(outcome);
   }catch(error){await refreshCurrent();throw error;}
   finally{$('progress').hidden=true;$('progress-bar').value=0;}
  }),'button primary');apply.dataset.codingApply='true';
  const gate=()=>{apply.disabled=busy||monitor||!connected()||!!viewed||!check.checked||input.value!==p.confirmation||Date.now()>p.expires_at_ms;};input.addEventListener('input',gate);check.addEventListener('change',gate);
  const discard=button('Discard comfort-coding plan',async()=>{await api('x5_cancel');await refreshCurrent();render();},'button');discard.dataset.codingAction='discard';
  append(review,node('label','',`Type ${p.confirmation}`),input,append(node('div','actions space'),apply,discard),node('p','sub','The backup preserves module coding data. It is not a firmware image or recovery for a non-communicating module. No automatic retry or rollback is performed.'));
  parent.append(review);gate();liveContextTimer=window.setInterval(gate,1000);
 }
}
function customizationsPage(){
 const root=$('content'),s=report(),intro=card('E70 personalisation','Factory comfort features for your matched modules.');
 intro.append(node('p','sub','Prepare a feature to read its current coding and save the original. Every write needs a separate review and confirmation.'));root.append(intro);
 comfortCodingControls(root,s);
 upgradeEvidence(root, s);
 const cluster=s?.identities?.find(i=>i.address===0x60),capture=s?.module_details?.find(c=>c.address===0x60),evidence=card('Read the actual E70 instrument cluster','This read is also included in a full scan when the matched KOMB70 / coding-index 03 profile responds.');
 kv(evidence,'Cluster profile',cluster?`${cluster.profile||'Unmapped'} · coding ${hex(cluster.coding_index)} · part ${cluster.part_number}`:'Awaiting live identification');
 kv(evidence,'Reference definition',libraryResearch.clusterDefinition);
 kv(evidence,'Supported coding definition','KMBI_E70.C03 · exact live identity and index required');
 const read=button('Read cluster identity + coding reference',()=>operation(async()=>{try{current=await api('x5_inspect',{address:0x60,coding:true});notify('Digital speed setting read and saved.');}catch(e){await refreshCurrent();throw e;}}),'button');read.dataset.inspectAddress=0x60;evidence.append(read);
 if(capture){evidence.append(node('p','sub',`Recorded ${time(capture.started_at_ms)} · ${capture.finished?'Read sequence complete':'Incomplete'}`));if(capture.stop_reason)evidence.append(node('div','warning-strip',capture.stop_reason));for(const item of capture.items)appendReadEvidence(evidence,item);}
 evidence.append(node('p','warning-text','This quick reference reads the first block. Prepare digital speed above creates the complete 14-block backup required by the guarded coding workflow. Odometer edits and gauge tests remain unavailable.'));exportsBar(evidence);root.append(evidence);
 const grid=node('div','grid equal space');for(const option of personalizationOptions){const c=card(option.label,option.description);kv(c,'Module',option.module);c.append(badge(option.status,'warn'));c.append(node('p','sub',option.detail));grid.append(c);}root.append(grid);const app=card('Customise your desktop dashboard','Appearance, units and pinned channels are available now and saved locally.');app.classList.add('space');appearanceControls(app);root.append(app);root.append(node('p','sub space',optionSource));
}
function vtgControls(parent,s){
 const run=name=>operation(async()=>{try{current=await api(name);notify(name==='x5_vtg_status'?'VTG counters and terminal voltages recorded.':'Pre-service counter record saved. Review the exact oil-service operation before applying.');}catch(e){await refreshCurrent();throw e;}});
 const controls=node('div','actions space');
 for(const [label,name] of [['Read oil/service counters','x5_vtg_status'],['Prepare transfer-case oil service','x5_prepare_vtg_oil']]){
  const b=button(label,()=>run(name),'button small');b.dataset.vtgAction='prepare';controls.append(b);
 }
 append(parent,controls,node('p','warning-text','Use this service only after replacing the transfer-case oil. It resets the HO service gear/clutch/oil integrators and performs one required VTG restart. It does not reset lifetime wear, calibrate the clutch or service either differential. The command definition is verified; real-car completion testing is pending.'));
 const capture=s?.vtg_status;
 if(capture){const d=node('details','capture-field');d.append(node('summary','',`Oil/service and lifetime counters · ${time(capture.timestamp_ms)}`));for(const r of capture.readings)kv(d,r.label,`${formatValue(r.value)} ${r.unit}`);d.append(node('p','sub',capture.source));parent.append(d);}
 const p=!viewed&&current?.vtg_plan;if(!p)return;
 const review=card('Review transfer-case oil service',p.summary);review.classList.add('space');
 kv(review,'ECU supply at preparation',`${p.ecu_supply_v.toFixed(2)} V`);
 kv(review,'Lifetime wear','Recorded before; must remain unchanged after the service');
 append(review,node('p','sub',`Pre-service record: ${p.record_path}`),node('p','sub',`SHA-256 ${p.record_sha256}`),node('p','warning-text','This is a record of the counters, not a software backup. A wear-counter reset cannot be undone automatically. Interrupted or uncertain steps stop without another reset or an automatic rollback.'));
 const check=node('input');check.type='checkbox';check.className='history-check';const label=node('label');append(label,check,document.createTextNode(' Transfer-case oil has been replaced. Ignition on, engine off, vehicle parked and stable external power connected. I reviewed this service.'));
 const input=node('input');input.autocomplete='off';input.setAttribute('aria-label','VTG oil service confirmation');
 const apply=button('Apply reviewed VTG oil service',()=>operation(async()=>{$('progress').hidden=false;$('progress-text').textContent='Checking and applying reviewed VTG oil service…';$('progress-bar').removeAttribute('value');try{current=await api('x5_apply_vtg_oil',{id:p.id,confirmation:input.value,oilChangedAndPowerConfirmed:check.checked});notify('VTG service and restart acknowledged. Oil/service counters read back as zero and lifetime counters are unchanged.');}catch(e){await refreshCurrent();throw e;}finally{$('progress').hidden=true;$('progress-bar').value=0;}}),'button primary');
 apply.dataset.vtgApply='true';apply.disabled=true;
 const gate=()=>{apply.disabled=busy||monitor||!connected()||!!viewed||!check.checked||input.value!==p.confirmation||Date.now()>p.expires_at_ms;};input.addEventListener('input',gate);check.addEventListener('change',gate);
 append(review,label,node('label','',`Type ${p.confirmation}`),input,append(node('div','actions space'),apply,button('Discard service plan',async()=>{await api('x5_cancel');await refreshCurrent();render();},'button')));parent.append(review);
}
async function prepareLanguage(direction,backupId=null){await operation(async()=>{try{current=await api('x5_prepare_language',{direction,backupId});notify('Live coding snapshot and checksum saved. German settings are protected. Review the working-data change and both permanent-save steps before applying.');}catch(e){await refreshCurrent();throw e;}});}
function languageControls(parent){
 const group=node('div','actions space');
 const enable=button('Prepare English (UK)',()=>prepareLanguage('enable_english',selectedBackup||null),'button small');enable.dataset.languageAction='prepare';group.append(enable);
 const find=button('Find original German backups',()=>operation(async()=>{originalBackups=await api('x5_language_backups');selectedBackup=originalBackups[0]?.id||'';notify(originalBackups.length?'Checksum-valid original German backups loaded.':'No matching original German backup found. Enable English preparation saves one before any write.');}),'button small');find.dataset.idleControl='backup';group.append(find);
 const importBackup=button('Import original backup copy',()=>operation(async()=>{const id=await api('x5_import_language_backup');if(id){originalBackups=await api('x5_language_backups');selectedBackup=id;notify('Original coding backup and checksum validated and imported. Import does not change the car.');}}),'button small');importBackup.dataset.idleControl='backup';group.append(importBackup);
 parent.append(group);parent.append(node('p','warning-text','CIC.C1A English service: preserves German slot 1 and master, replaces the French menu entry, then saves coding to master storage and its reference CRC. The earlier preview could revert after shutdown. This workflow is derived from the supplied CICR definition and tested in simulation; confirm the result after normal vehicle shutdown/startup. Requires engine off, vehicle stationary, stable external power and explicit review.'));
 parent.append(node('p','sub','Coding backups preserve the captured original bytes. They are not firmware or system images and cannot recover a non-communicating head unit after a failed flash. Firmware flashing remains unavailable.'));
 if(originalBackups?.length){
  const label=node('label','','Original German coding backup'),select=node('select');select.setAttribute('aria-label','Original German coding backup');
  for(const b of originalBackups){const option=node('option','',`${time(b.created_at_ms)} · ${b.mode.toUpperCase()} · ${b.id}`);option.value=b.id;select.append(option);}
  select.value=selectedBackup;select.addEventListener('change',()=>{selectedBackup=select.value;render();});select.dataset.idleControl='backup-select';append(parent,label,select);
  const selected=originalBackups.find(b=>b.id===selectedBackup);if(selected){parent.append(node('p','sub',`${selected.label}. File: ${selected.path}`));const details=node('details','capture-field');append(details,node('summary','','Backup checksum'),node('pre','',`SHA-256 ${selected.sha256}`));parent.append(details);}
  const restore=button('Prepare restore original German coding',()=>prepareLanguage('restore_original',selectedBackup),'button small');restore.dataset.languageAction='prepare';parent.append(restore);
  const finish=button('Prepare save existing English',()=>prepareLanguage('finalize_english',selectedBackup),'button small');finish.dataset.languageAction='prepare';parent.append(finish);
  const inspect=button('Check current coding against original (read-only)',()=>operation(async()=>{try{current=await api('x5_check_language',{id:selectedBackup});notify(current.session.language_checks.at(-1).message);}catch(e){await refreshCurrent();throw e;}}),'button small');inspect.dataset.inspectAddress=0x63;parent.append(inspect);
  const exportBackup=button('Export original backup copy',()=>operation(async()=>{const path=await api('x5_export_language_backup',{id:selectedBackup});if(path)notify(`Original coding backup copied to ${path}. Keep this JSON and its adjacent .sha256 file together on another drive.`);}),'button small');exportBackup.dataset.idleControl='backup';parent.append(exportBackup);
 }
 const p=!viewed&&current?.language_plan;if(!p)return;
 const box=card('Review language change',p.summary);box.classList.add('space');
 kv(box,'Change',`Block 3000 · offset ${hex(p.offset)} · ${hex(p.before)} → ${hex(p.after)} · ${p.changed_bytes} byte`);
 kv(box,'Save sequence',p.working_write_required===false?'No working-block rewrite → copy coding to master → save reference CRC → read-back':'Write reviewed working block → read-back → copy coding to master → save reference CRC → read-back');
 box.append(node('p','warning-text','Saving affects the coding storage domain. The backend rechecks identity, vehicle state and all five captured blocks before each save. Interrupted or uncertain steps stop without automatic retry or rollback. The backup is coding data, not a direct master-memory or firmware image.'));
 kv(box,'ECU supply at preparation',`${p.ecu_supply_v.toFixed(2)} V`);
 kv(box,'Protected settings','German menu slot 1 and master unchanged');
 if(p.restore_source_id)kv(box,'Restore from original',p.restore_source_id);
 box.append(node('p','sub',`Before-change coding snapshot: ${p.backup_path||'Not saved — applying is blocked'}`));box.append(node('p','sub',p.source));
 const check=node('input');check.type='checkbox';check.className='history-check';const checkLabel=node('label');append(checkLabel,check,document.createTextNode(' Vehicle parked, engine off, stable external power connected. I reviewed this exact change.'));
 const label=node('label','',`Type ${p.confirmation}`),input=node('input');input.setAttribute('aria-label','Language operation confirmation');input.autocomplete='off';
 const apply=button('Apply reviewed language change',()=>operation(async()=>{$('progress').hidden=false;$('progress-text').textContent='Checking and saving reviewed CIC coding…';$('progress-bar').removeAttribute('value');try{current=await api('x5_apply_language',{id:p.id,confirmation:input.value,stablePowerConfirmed:check.checked});notify('CIC save sequence acknowledged and captured coding verified. Persistence after shutdown is not yet verified: confirm after a normal locked shutdown/startup, then use the read-only comparison.');}catch(e){await refreshCurrent();throw e;}finally{$('progress').hidden=true;$('progress-bar').value=0;}}),'button primary');
 apply.dataset.languageApply='true';apply.disabled=true;
 const gate=()=>{apply.disabled=busy||!check.checked||input.value!==p.confirmation||!p.backup_path||Date.now()>p.expires_at_ms;};input.addEventListener('input',gate);check.addEventListener('change',gate);
 const discard=button('Discard plan',async()=>{await api('x5_cancel');await refreshCurrent();render();},'button');discard.dataset.languageAction='discard';
 append(box,checkLabel,label,input,append(node('div','actions space'),apply,discard));parent.append(box);
}
function workshopBatteryAndCbs(parent,s){
 const capture=s?.workshop;
 const service=card('DDE battery & maintenance','Matched N57 power-management history and Condition Based Service (CBS) evidence. The vehicle baseline includes these reads.');
 service.classList.add('space');
 const refresh=async(command)=>operation(async()=>{
  try{current=await api(command);notify(command==='x5_workshop_read'?'Workshop evidence saved.':'Before-registration evidence saved. Review the replacement and power conditions.');}
  catch(error){await refreshCurrent();throw error;}
 });
 const read=button('Read battery and CBS evidence',()=>refresh('x5_workshop_read'),'button primary');
 read.dataset.inspectAddress='workshop';
 const prepare=button('Prepare battery registration',()=>refresh('x5_prepare_battery'),'button');
 prepare.dataset.batteryPrepare='true';
 append(service,append(node('div','actions'),read,prepare),node('p','sub',
  'Register only after installing a new battery of the same capacity and chemistry. The service records the replacement in the DDE. Use the parked simulator for practice.'));
 const evidence=node('div','grid equal space');
 const history=card('Battery replacement history',capture?`Recorded ${time(capture.at_ms)}`:'Awaiting a workshop read');
 if(capture?.battery){
  const h=capture.battery;
  kv(history,'DDE odometer',`${h.odometer_km.toLocaleString()} km`);
  h.registrations_km.forEach((km,i)=>kv(history,i===0?'Most recent replacement':`Earlier slot ${i+1}`,km?`${km.toLocaleString()} km`:'0 reported'));
  const raw=node('details','capture-field');append(raw,node('summary','','Raw DDE response'),node('pre','',h.raw));history.append(raw);
 }else if(capture?.battery_error){history.append(node('p','warning-text',capture.battery_error));}
 const cbs=card('CBS pre-reset evidence','Read-only data for the engine-oil service workflow.');
 if(capture?.cbs){
  const c=capture.cbs;
  kv(cbs,'Display date fields',`${c.display_day} / ${c.display_month} / ${c.display_year}`);
  kv(cbs,'Absolute day counter',String(c.absolute_day_counter));
  kv(cbs,'Clock status (raw)',hex(c.clock_status_raw));
  kv(cbs,'NVRAM invalidity (raw)',hex(c.nvram_invalid_raw));
  kv(cbs,'Oil service availability (raw)',hex(c.oil_availability_raw));
  const raw=node('details','capture-field');append(raw,node('summary','','Raw DDE response'),node('pre','',c.raw));cbs.append(raw);
 }else if(capture?.cbs_error){cbs.append(node('p','warning-text',capture.cbs_error));}
 append(evidence,history,cbs);service.append(evidence);
 const p=!viewed?current?.battery_plan:null;
 if(p){
  const review=card('Review same-spec battery registration',s.mode.toUpperCase());
  review.classList.add('space');
  kv(review,'DDE odometer',`${p.before.odometer_km.toLocaleString()} km`);
  kv(review,'Measured ECU supply',`${p.ecu_supply_v.toFixed(2)} V`);
  kv(review,'Before-registration evidence',p.evidence_path);
  const check=node('input');check.type='checkbox';check.setAttribute('aria-label','Same-spec replacement and parked power conditions');
  const input=node('input');input.autocomplete='off';input.setAttribute('aria-label','Battery registration confirmation');
  const apply=button('Register reviewed battery replacement',()=>operation(async()=>{
   try{current=await api('x5_apply_battery',{id:p.id,confirmation:input.value,replacementConfirmed:check.checked});
    const action=current.session.battery_actions.at(-1);notify(action.message,action.status!=='verified_history');
   }catch(error){await refreshCurrent();throw error;}
  }),'button primary');
  apply.dataset.batteryApply='true';
  const ready=()=>{apply.disabled=busy||monitor||!connected()||!!viewed||!check.checked||input.value!==p.confirmation||Date.now()>p.expires_at_ms;};
  input.addEventListener('input',ready);check.addEventListener('change',ready);
  const attest=s.mode==='simulator'?' I am practicing on the parked simulator.':' I installed a new battery of the same capacity and chemistry. The vehicle is stationary with the engine off and stable external power connected.';
  const discard=button('Discard battery review',async()=>{await api('x5_cancel');await refreshCurrent();render();});
  append(review,append(node('label','check-line'),check,document.createTextNode(attest)),
   node('label','',`Type ${p.confirmation}`),input,append(node('div','actions space'),apply,discard));
  service.append(review);ready();liveContextTimer=window.setInterval(ready,1000);
 }
 for(const action of s?.battery_actions||[]){
  const record=card('Recorded battery service',`${time(action.at_ms)} · ${action.status}`);
  record.classList.add('space');record.append(node('p','sub',action.message));
  kv(record,'Latest entry before',`${action.before.registrations_km[0].toLocaleString()} km`);
  if(action.after)kv(record,'Latest entry after',`${action.after.registrations_km[0].toLocaleString()} km`);
  if(action.acknowledgement)kv(record,'ECU reply',action.acknowledgement);
  kv(record,'Before evidence',action.evidence_path);service.append(record);
 }
 parent.append(service);
}
function workshop(){
 const root=$('content'),s=report(),ready=workshopReadiness(s);
 const intro=card('Coding & service evidence','Read and save matched module evidence. Each vehicle service has a separate review and confirmation.');
 exportsBar(intro);root.append(intro);
 const grid=node('div','grid equal');
 for(const [address,title,goal] of [[0x63,'CIC / iDrive','Requested change: English display language'],[0x19,'VTG / transfer case','Requested service: transfer-case oil change']]){
  const m=s?.modules?.find(m=>m.address===address),capture=s?.module_details?.find(c=>c.address===address),c=card(title,goal);
  sectionHead(c,'Identification',badge(m?.detected?'Responded':'Awaiting response',m?.detected?'ok':'warn'));
  c.append(node('p','ident',m?.identification||'Connect, then select a read below. The module must return a valid identification before other fields are requested.'));
  const collect=coding=>operation(async()=>{try{current=await api('x5_inspect',{address,coding});const latest=current.session.module_details.find(c=>c.address===address),failed=latest.items.filter(i=>i.error).length;notify(failed?`Capture saved with ${failed} unavailable field(s).`:'Read capture saved. Review and export the recorded fields.',failed>0);}catch(e){await refreshCurrent();throw e;}});
  const controls=node('div','actions space');
  for(const [text,coding] of [['Read module details',false],...(address===0x63?[['Read details + coding blocks',true]]:[])]){
   const b=button(text,()=>collect(coding),'button small');b.dataset.inspectAddress=address;b.disabled=busy||monitor||!connected()||!!viewed;controls.append(b);
  }
  c.append(controls);
  if(address===0x63)languageControls(c);
  if(address===0x19)vtgControls(c,s);
  if(capture){
   c.append(node('p','sub',`Captured ${time(capture.started_at_ms)} · ${capture.finished?'Sequence finished — check each field':'Incomplete'}`));
   if(capture.stop_reason)c.append(node('div','warning-strip',capture.stop_reason));
   for(const item of capture.items){const d=node('details','capture-field');append(d,node('summary','',`${item.label} · ${item.error?'Unavailable':'Read'}`),node('p','sub',item.error||item.value||'Unavailable'),node('pre','',`TX ${item.request}\nRX ${item.response||'No response'}`));c.append(d);}
  }
  const identity=s?.identities?.find(i=>i.address===address);if(identity)kv(c,'Matched profile / coding index',`${identity.profile||'Unmapped'} / ${hex(identity.coding_index)}`);
  const status=address===0x63?ready.englishReason:ready.vtgReason;
  c.append(node('div','warning-strip space',status));grid.append(c);
 }
 root.append(grid);
 workshopBatteryAndCbs(root,s);
 for(const a of s?.vtg_actions||[]){const c=card('Recorded transfer-case oil service',`${time(a.timestamp_ms)} · ${a.status}`);c.classList.add('space');append(c,node('p','sub',a.message),node('p','sub',`Pre-service record: ${a.record_path} · SHA-256 ${a.record_sha256}`));for(const step of a.steps)c.append(node('p','sub',`${step.name} · ${step.status} · ${time(step.timestamp_ms)} · RX ${step.response||'No acknowledgement recorded'}`));root.append(c);}
 for(const check of s?.language_checks||[]){const c=card('Recorded read-only coding comparison',`${time(check.timestamp_ms)} · ${check.state}`);c.classList.add('space');append(c,node('p','sub',check.message),node('p','sub',`Original backup ${check.backup_id} · SHA-256 ${check.backup_sha256}`));for(const d of check.differences||[])c.append(node('pre','',`Block ${hex(d.block)} · offset ${hex(d.offset)} · ${d.original===null?'missing':hex(d.original)} → ${d.observed===null?'missing':hex(d.observed)}`));root.append(c);}
 for(const a of s?.language_actions||[]){const c=card('Recorded language operation',`${time(a.timestamp_ms)} · ${a.status}`);c.classList.add('space');append(c,node('p','sub',a.message),node('p','sub',`Before-change coding snapshot: ${a.backup_path}`));if(a.status==='verified_read_back')c.append(node('p','warning-text','Immediate read-back only. This older record does not verify a master/CRC save or survival after shutdown.'));if(a.restore_source_id)c.append(node('p','sub',`Original German reference: ${a.restore_source_id}`));for(const step of a.steps||[])c.append(node('p','sub',`${step.name} · ${step.status} · ${time(step.timestamp_ms)} · RX ${step.response||'No acknowledgement recorded'}`));root.append(c);}
}
const $=id=>document.getElementById(id);
const node=(tag,cls,text)=>{const n=document.createElement(tag);if(cls)n.className=cls;if(text!==undefined)n.textContent=text;return n;};
const append=(parent,...children)=>{for(const c of children.flat())if(c)parent.append(c);return parent;};
const button=(text,action,cls='button')=>{const n=node('button',cls,text);n.addEventListener('click',()=>Promise.resolve().then(action).catch(notifyError));return n;};
const badge=(text,cls='')=>node('span',`badge ${cls}`,text);
const time=ms=>ms?new Date(ms).toLocaleString():'Not recorded';
const hex=n=>`0x${n.toString(16).toUpperCase().padStart(2,'0')}`;
let page='overview',current=null,viewed=null,busy=false,monitor=false,timer=null,chartChannel='rpm',history=[],compareIds=new Set(),comparison=null,comfortBackups=[];
let recordingPreset='standard',markPending=false;
let selectedMode='simulator',selectedPort='',ports=[],portError='',chartObserver;
let originalBackups=null,selectedBackup='';
let preferences=loadPreferences(),liveContextTimer=null;
let factoryData=null, factoryDefinition=null, factoryQuery='', factoryExpert=false, factoryPage=0;
let factoryEvidence=null, factoryDraft=null;
let selectedModule=null;
const stagedSettings=new Map();
const report=()=>viewed||current?.session;
const connected=()=>current?.connection==='connected';
const api=(name,args={})=>{if(!window.__TAURI__?.core?.invoke)return Promise.reject(new Error('Desktop backend unavailable. Open the installed Windows application to use diagnostics.'));return window.__TAURI__.core.invoke(name,args);};
function notify(message,error=false){const n=$('notification');n.textContent=String(message);n.className=`notification${error?' error':''}`;n.hidden=false;}
function notifyError(e){notify(e?.message||String(e),true);}
function setBusy(value){busy=value;$('cancel').hidden=!value;updateControls();}
function updateControls(){
 $('scan').disabled=busy||!connected()||!!viewed||monitor;
 $('save').disabled=busy||!current?.session||!!viewed;
 document.querySelectorAll('[data-idle-control]').forEach(n=>n.disabled=busy);
 document.querySelectorAll('[data-recording-preset]').forEach(n=>n.disabled=busy||monitor||!!viewed);
 document.querySelectorAll('[data-powertrain-read]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed);
 document.querySelectorAll('[data-symptom-mark]').forEach(n=>n.disabled=markPending||!monitor||!connected()||!!viewed||!current?.session?.samples?.length);
 document.querySelectorAll('[data-library-export]').forEach(n=>n.disabled=busy||!factoryData?.sha256);
 document.querySelectorAll('[data-inspect-address]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed);
 document.querySelectorAll('[data-language-action]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed);
 document.querySelectorAll('[data-vtg-action]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed);
 document.querySelectorAll('[data-coding-action]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed);
 document.querySelectorAll('[data-battery-prepare]').forEach(n=>n.disabled=busy||monitor||!connected()||!!viewed||!!current?.session?.battery_actions?.length);
 document.querySelectorAll('[data-idle-control="coding-backup"]').forEach(n=>n.disabled=busy||monitor);
 if(busy||monitor||!connected()||!!viewed)document.querySelectorAll('[data-coding-apply]').forEach(n=>n.disabled=true);
 if(busy||monitor||!connected()||!!viewed)document.querySelectorAll('[data-vtg-apply]').forEach(n=>n.disabled=true);
 if(busy||monitor||!connected()||!!viewed)document.querySelectorAll('[data-language-apply]').forEach(n=>n.disabled=true);
 if(busy||monitor||!connected()||!!viewed)document.querySelectorAll('[data-battery-apply]').forEach(n=>n.disabled=true);
 $('connection-badge').textContent=connected()?(current.session.mode==='simulator'?'Simulator connected':(current.session.vin||current.session.modules.some(m=>m.detected)?'Vehicle responding':'Serial port open')):'Disconnected';
 $('connection-badge').className=`badge ${connected()?(current.session.mode==='simulator'?'warn':'ok'):''}`;
 const s=report(),banner=$('mode-banner');banner.replaceChildren();banner.hidden=true;banner.className='banner';
 if(viewed){banner.hidden=false;banner.classList.add('history');append(banner,node('span','',`Saved report · ${time(s.started_at_ms)} · ${s.mode.toUpperCase()} · `),button('Return to current session',()=>{viewed=null;render();},'button link'));}
 else if(connected()&&s?.mode==='simulator'){banner.hidden=false;banner.textContent=`SIMULATOR · ${s.identification_note||'All responses and coding bytes are simulated.'} No real vehicle communication.`;}
 else if(connected()&&s?.mode==='vehicle'){banner.hidden=false;banner.classList.add('vehicle');banner.textContent='VEHICLE CONNECTION · USB serial / D-CAN. Responses come from the cable; no simulator fallback. Vehicle identity and each measurement still require valid ECU evidence.';}
 $('footer-status').textContent=s?`${monitor?'RECORDING · ':''}${s.mode.toUpperCase()} · Last recorded ${time(s.updated_at_ms)} · Local data only`:'No vehicle connection · All data stays on this computer';
}
async function operation(action){if(busy)throw new Error('An operation is already running.');setBusy(true);try{return await action();}finally{setBusy(false);render();}}
async function refreshCurrent(){try{current=await api('x5_snapshot');}catch(e){if(!String(e).includes('in progress'))notifyError(e);}updateControls();}
async function refreshPorts(){try{ports=await api('x5_ports');portError='';if(!selectedPort&&ports.length)selectedPort=ports[0].name;}catch(e){ports=[];portError=String(e);}if(page==='connection')render();}
function empty(title,description){return append(node('div','empty'),node('span','empty-symbol','◈'),node('strong','',title),node('div','',description));}
function card(title,subtitle){const c=node('article','card');if(title)c.append(node('h2','',title));if(subtitle)c.append(node('p','sub',subtitle));return c;}
function sectionHead(parent,title,right){const h=node('div','section-head');append(h,node('h2','',title),right);parent.append(h);return h;}
function kv(parent,key,value){parent.append(append(node('div','status-row'),node('span','',key),node('span','',value)));}
const reportKey=()=>`${report()?.id||''}:${report()?.updated_at_ms||0}`;
const factoryRequest=request=>api('x5_factory_library',{request:{...request,report_id:viewed?.id||null}});
function resetFactoryDraft(){
 stagedSettings.clear();
 factoryDraft=null;
}
async function loadFactory(keepStaged=false){
 if(factoryEvidence!==reportKey()){
  factoryDraft=null;
  if(!keepStaged)stagedSettings.clear();
 }
 factoryData=await factoryRequest({
  action:'browse',definition:factoryDefinition,query:factoryQuery,expert:factoryExpert,page:factoryPage
 });
 factoryEvidence=reportKey();
 if(!factoryDefinition && factoryData.definitions?.length){
  factoryDefinition=(factoryData.definitions.find(d=>d.matched)||factoryData.definitions[0]).name;
  factoryData=await factoryRequest({
   action:'browse',definition:factoryDefinition,query:factoryQuery,expert:factoryExpert,page:factoryPage
  });
 }
}
async function changeFactoryLibrary(action){
 await stopMonitor();
 await operation(async()=>{
  const result=await factoryRequest({action});
  if(!result)return;
  if(action==='export'){notify(`Library exported to ${result.path}`);return;}
  resetFactoryDraft();
  factoryDefinition=null;
  factoryQuery='';
  factoryPage=0;
  await loadFactory();
  notify(`Imported ${factoryData.module_count} E70 coding definitions.`);
 });
}
async function importDiagnosticDefinitions(){
 await stopMonitor();
 await operation(async()=>{
  const result=await api('x5_import_diagnostic_definitions');
  if(!result)return;
  const detail=(result.unavailable||[]).join(' · ');
  notify(`${result.compiled.length} diagnostic definitions imported.${detail?' '+detail:''}`,!!detail);
 });
}
async function readBaseline(){
 await operation(async()=>{
  $('progress').hidden=false;
  $('progress-text').textContent='Reading vehicle configuration…';
  $('progress-bar').value=0;
  try{
   current=await api('x5_baseline');
   await loadFactory();
   notify('Vehicle configuration saved. Open a matched definition to see its captured blocks.');
  }catch(error){
   await refreshCurrent();
   throw error;
  }finally{$('progress').hidden=true;}
 });
}
const reviewedDrafts=new Map([
 ['CIC.C1A/SERVICE_HISTORY','cic_service_history'],
 ['KMBI_E70.C03/BC_DIGITAL_V','digital_speed'],
 ['KMBI_E70.C03/BC_DIGITAL_V_KORREKTUR','digital_speed_correction'],
 ['KMBI_E70.C03/BC_LEERZEILE','empty_bc_page'],
 ['HKL_70.C13/SCH_FBD+TASTER_FBD','remote_tailgate_closing'],
]);
function reviewedDraftButton(draft){
 const selection=draft.selections||[];
 if(draft.report_id!==current?.session?.id||viewed||draft.missing_coding_blocks.length||draft.changes.length!==1||
    !draft.snapshot_sha256||!selection.every(s=>s.parameter==='aktiv'))return null;
 const names=selection.map(s=>s.function).sort().join('+');
 const feature=reviewedDrafts.get(`${draft.definition}/${names}`);
 if(!feature)return null;
 const evidence={report_id:draft.report_id,definition_sha256:draft.definition_sha256,
  snapshot_sha256:draft.snapshot_sha256,after_sha256:draft.changes[0].after_sha256};
 const prepare=button(`Prepare ${draft.definition} change`,()=>prepareComfortCoding(feature,'enable',null,evidence),'button primary');
 prepare.dataset.codingAction='prepare';
 return prepare;
}
function factoryLibrary(){
 const root=$('content');
 const intro=card('Vehicle configuration and factory settings',
  'Capture your vehicle once. Browse and stage factory options. Supported changes open a separate live review.');
 const actions=node('div','actions');
 for(const [label, action] of [
  ['Import library JSON','import'],['Compile from factory files','compile'],['Export library','export']
 ]){
  const control=button(label,()=>changeFactoryLibrary(action),'button small');
  control.dataset.idleControl='library';
  if(action==='export')control.dataset.libraryExport='true';
  actions.append(control);
 }
 const baseline=button('Read my vehicle configuration',readBaseline,'button primary');
 baseline.dataset.inspectAddress='baseline';
 actions.append(baseline);
 const diagnosticImport=button('Import diagnostic definitions',importDiagnosticDefinitions,'button small');
 diagnosticImport.dataset.idleControl='library';
 actions.append(diagnosticImport);
 intro.append(actions);
 root.append(intro);
 appendCodingReview(root,true);
 if(!factoryData?.sha256){
  root.append(append(card(),empty('No E70 library loaded',
   'Import the personal library JSON or compile your local E70 DATEN folder to get started.')));
  return;
 }
 const catalogue=card('Factory coding catalogue',
  `${factoryData.module_count} definitions · ${factoryData.function_count} functions · ${factoryData.report_mode||'no report'}`);
 catalogue.classList.add('space');
 if(factoryEvidence!==reportKey()){
  catalogue.append(node('p','warning-text','The diagnostic session has changed. Refresh the catalogue to use the latest evidence.'));
  catalogue.append(button('Refresh evidence',()=>operation(loadFactory)));
  root.append(catalogue);
  return;
 }
 const filters=node('div','actions');
 const definitions=node('select');
 definitions.setAttribute('aria-label','Coding definition');
 for(const definition of factoryData.definitions){
  const option=node('option','',`${definition.name}${definition.matched?' · matched to report':''}`);
  option.value=definition.name;
  definitions.append(option);
 }
 definitions.value=factoryDefinition||'';
 definitions.addEventListener('change',()=>{
  factoryDefinition=definitions.value;
  factoryPage=0;
  operation(loadFactory).catch(notifyError);
 });
 const search=node('input');
 search.type='search';
 search.placeholder='Search factory settings';
 search.setAttribute('aria-label','Search factory settings');
 search.maxLength=160;
 search.value=factoryQuery;
 const submit=()=>{
  factoryQuery=search.value.trim();
  factoryPage=0;
  return operation(loadFactory);
 };
 search.addEventListener('keydown',event=>{if(event.key==='Enter')submit().catch(notifyError);});
 const expert=button(factoryExpert?'Show guided settings':'Show expert settings',()=>{
  factoryExpert=!factoryExpert;
  factoryPage=0;
  return operation(loadFactory);
 });
 append(filters,definitions,search,button('Search',submit),expert);
 catalogue.append(filters);
 if(factoryData.summary){
  const s=factoryData.summary;
  catalogue.append(node('p','sub',s.address===null
   ? `${s.definition} · reference only · vehicle match unavailable`
   : `${s.definition} · ECU ${hex(s.address)} · ${s.captured_blocks} of ${s.expected_blocks} coding blocks captured`));
  if(s.address!==null&&s.missing_blocks.length)
   catalogue.append(node('p','sub',`Missing blocks: ${s.missing_blocks.join(' · ')}`));
 }
 for(const field of factoryData.fields||[]){
  const row=card(field.label||field.name,field.detail);
  row.classList.add('space');
  kv(row,'Factory setting',`${field.name} · block ${field.block} · byte ${field.offset}`);
  kv(row,'Observed value',field.current??'Unavailable');
  if(field.draftable&&field.options.length){
   const key=`${factoryDefinition}/${field.name}`;
   const options=node('select');
   options.setAttribute('aria-label',`Staged value for ${field.name}`);
   options.append(node('option','','Keep observed value'));
   options.options[0].value='';
   for(const value of new Set(field.options)){
    const option=node('option','',value);
    option.value=value;
    options.append(option);
   }
   options.value=stagedSettings.get(key)?.value||'';
   options.addEventListener('change',()=>{
    if(options.value)stagedSettings.set(key,{definition:factoryDefinition, name:field.name, value:options.value});
    else stagedSettings.delete(key);
    factoryDraft=null;
    render();
   });
   row.append(options);
  }else if(field.options.length){
   row.append(node('p','sub',`Factory values: ${field.options.join(' · ')}`));
  }
  catalogue.append(row);
 }
 if(!factoryData.total)catalogue.append(node('p','sub','No settings match this view. Try Expert view or a different search.'));
 const paging=node('div','actions space');
 if(factoryPage>0)paging.append(button('Previous page',()=>{factoryPage--;return operation(loadFactory);}));
 if((factoryPage+1)*24<factoryData.total)paging.append(button('Next page',()=>{factoryPage++;return operation(loadFactory);}));
 catalogue.append(paging);
 if(stagedSettings.size){
  const stage=card('Staged coding draft',`${stagedSettings.size} selection(s). Drafts use saved evidence and do not send commands to the vehicle.`);
  stage.classList.add('space');
  for(const item of stagedSettings.values())kv(stage,`${item.definition} · ${item.name}`,item.value);
  stage.append(button('Preview changes',()=>operation(async()=>{
   const edits=Object.create(null);
   for(const {definition,name,value} of stagedSettings.values())(edits[definition]??=[]).push(`${name}=${value}`);
   factoryDraft=await factoryRequest({action:'draft',library_sha256:factoryData.sha256,edits});
  }),'button primary'));
  stage.append(button('Discard staged choices',()=>{resetFactoryDraft();render();}));
  for(const draft of factoryDraft?.drafts||[]){
   stage.append(node('h3','',draft.definition));
   if(!draft.changes.length)stage.append(node('p','sub','The selected values already match the capture.'));
   if(draft.missing_coding_blocks.length)
    stage.append(node('p','sub',`Incomplete baseline: ${draft.missing_coding_blocks.join(' · ')}`));
   for(const change of draft.changes){
    const evidence=node('details','capture-field');
    append(evidence,node('summary','',`Block ${change.block} · ${change.changed_offsets.length} byte(s) changed`),
     node('p','sub',`Before: ${change.before}`),node('p','sub',`Proposed: ${change.after}`));
    stage.append(evidence);
   }
   const prepare=reviewedDraftButton(draft);
   if(prepare)stage.append(prepare);
   else if(draft.changes.length)stage.append(node('p','sub','Preview only. A live review requires a supported selection and a complete current capture.'));
  }
  root.append(stage);
 }
 root.append(catalogue);
}
function stat(label,value,note,unit=''){const c=card();append(c,node('span','stat-icon','↗'),node('div','stat-label',label),append(node('div','stat-value'),node('span','',value),unit?node('span','unit',unit):null),node('div','stat-note',note));return c;}
function exportsBar(parent){const bar=node('div','export-box');bar.append(node('span','','EXPORT REPORT'));for(const f of ['json','csv','txt'])bar.append(button(f==='txt'?'Printable text':f.toUpperCase(),()=>exportReport(f),'button small'));if(report()?.archived_samples)bar.append(button('Full recording CSV',()=>exportReport('recording_csv'),'button small'));parent.append(bar);}
async function exportReport(format){await operation(async()=>{const path=await api('x5_export',{format,id:viewed?.id||null});if(path)notify(`Report exported to ${path}`);});}
function getCounts(){const s=report(),modules=s?.modules||[],read=modules.filter(m=>Array.isArray(m.faults));return {modules:modules.filter(m=>m.detected).length,faults:read.length?faultRows(s).length:'—',read:read.length};}
function drawVehicle(parent){
 const ns='http://www.w3.org/2000/svg',svg=document.createElementNS(ns,'svg');svg.setAttribute('viewBox','0 0 270 100');svg.setAttribute('fill','none');svg.setAttribute('stroke','currentColor');svg.setAttribute('stroke-width','2');
 const path=document.createElementNS(ns,'path');path.setAttribute('d','M21 66 L29 42 L67 33 L91 14 L178 14 L203 32 L238 38 L250 60 L247 79 L224 79 M190 79 L84 79 M50 79 L24 79 Z M77 34 L98 21 L138 21 L138 34 Z M145 21 L175 21 L192 34 L145 34 Z M30 48 L57 48 M226 48 L244 52 M101 45 L114 45 M158 45 L171 45');svg.append(path);
 for(const cx of [67,207]){const c=document.createElementNS(ns,'circle');c.setAttribute('cx',cx);c.setAttribute('cy','76');c.setAttribute('r','16');svg.append(c);const inner=c.cloneNode();inner.setAttribute('r','8');svg.append(inner);}
 append(parent,append(node('div','vehicle-art'),svg));
}
function overview(){const root=$('content'),s=report(),counts=getCounts(),top=node('div','grid two');
 const hero=card();hero.classList.add('hero');append(hero,node('span','eyebrow','VEHICLE WORKSPACE · OWNER SUPPLIED'),node('h2','','BMW X5 xDrive30d'),node('div','target','E70 LCI · Model year 2012'));drawVehicle(hero);
 const specs=node('div','vehicle-specs');for(const [k,v] of [['ENGINE',s?.identities?.some(i=>i.profile==='D73N57D0')?'N57 family ECU identified':'3.0 diesel · N57 unconfirmed'],['INTERFACE','USB K+DCAN'],['ARCHITECTURE','Windows x64']])append(specs,append(node('div'),node('small','',k),node('b','',v)));hero.append(specs);
 append(hero,append(node('div','vin-row'),node('span','','ECU-REPORTED VIN'),node('b','',s?.vin||(s?.vin_suffix?`Partial VIN: ${s.vin_suffix} (last 7 only)`:'Awaiting identification'))));
 hero.append(node('p','sub',`ECU chassis: ${s?.detected_chassis||'Unavailable'} · Engine ECU: ${s?.engine_identification||'Unavailable'}`));
 hero.append(node('p','warning-text',s?.identification_note||'Vehicle details above are your selected target. A VIN and valid ECU responses are required to identify the connected car.'));
 const connection=card();sectionHead(connection,'Connection',badge(connected()?'Active':'Offline',connected()?'ok':''));kv(connection,'Source',connected()?(current.session.mode==='simulator'?'Upstream vehicle simulator':'USB serial · D-CAN'):'No adapter connected');kv(connection,'Vehicle operations','Reads + reviewed CIC language service');kv(connection,'Automatic retries','None · controlled manual retry');connection.append(node('div','divider'));connection.append(button(connected()?'Manage connection':'Set up connection',()=>navigate('connection'),'button primary'));connection.append(node('p','sub space','Use the simulator to explore the full workflow without your vehicle.'));
 append(top,hero,connection);root.append(top);
 const stats=node('div','grid stats');append(stats,stat('Responding modules',String(counts.modules),'Successful identification responses'),stat('Recorded faults',String(counts.faults),`${counts.read} module fault memories read`),stat('Recorded samples',String(s?.samples?.length||0),'Timestamped measurement sweeps'),stat('Available live channels',String(latestReadings(s).filter(r=>Number.isFinite(r.value)).length),'Only supported, decoded replies'));root.append(stats);
 const lower=node('div','grid two'),faultCard=card();sectionHead(faultCard,'Fault memory',button('View all modules ↗',()=>navigate('modules'),'button link'));
 if(!counts.read)faultCard.append(empty('No fault scan recorded','Connect an adapter or simulator, then scan the vehicle.'));
 else faultCard.append(faultTable(faultRows(s).slice(0,4)));exportsBar(faultCard);
 const readiness=card('Measurement readiness','Verified standard OBD-II requests, enabled per ECU support bitmap.');for(const id of ['rpm','coolant','voltage','dpf_pressure']){const d=channelDefinitions.find(d=>d[0]===id),r=latestReadings(s).find(r=>r.id===id);kv(readiness,d[1],Number.isFinite(r?.value)?`${formatValue(r.value)} ${d[2]}`:'Unavailable');}readiness.append(node('div','warning-strip','The supplied N57 definition enables fixed DPF reads only for the matched DDE identity. DPF acquisition is limited to one sweep per ten seconds; rejected channels stay unavailable until a scan or reconnect.'));
 append(lower,faultCard,readiness);root.append(lower);
}
function faultTable(rows){if(!rows.length)return empty('No faults in the successful reads','Unanswered or failed module reads remain unknown.');const wrap=node('div','table-wrap'),table=node('table'),head=node('tr');for(const t of ['CODE / ECU','DESCRIPTION & EVIDENCE','STATUS'])head.append(node('th','',t));append(table,append(node('thead'),head));const body=node('tbody');
 for(const {module:m,fault:f} of rows){const row=node('tr');append(row,append(node('td'),node('div','code',f.code),node('small','',`${m.name} · ${hex(m.address)}`)));
 const description=node('td');append(description,node('div','',f.description),node('small','',f.description_source));const details=node('details');details.append(node('summary','','Raw evidence & freeze frame'));const content=node('div','detail');append(content,node('b','','ORIGINAL FAULT RECORD'),node('pre','',f.raw_record),node('p','',f.freeze_note));if(f.freeze_raw)content.append(node('pre','',f.freeze_raw));for(const item of f.freeze_values||[])content.append(node('p','',`${item.label}: ${item.value}`));append(details,content);description.append(details);row.append(description);append(row,append(node('td'),badge(hex(f.status_raw),'warn'),node('small','',f.status)));body.append(row);}
 append(table,body);wrap.append(table);return wrap;
}
const factoryAddresses=new Set([0,18,24,25,41,64,96,99,107,114]);
function modules(){const s=report(),root=$('content');const grid=node('div','module-grid');for(const m of s?.modules||[]){const c=card();c.classList.add('module-card');append(c,append(node('div','module-top'),node('span','module-name',m.name),badge(m.detected?'Responded':'Not detected',m.detected?'ok':'')),node('p','sub',`${m.description} · ${hex(m.address)}`),node('div','ident',m.identification||'No valid identification returned'));if(m.error)c.append(node('p','sensor-note',m.error));append(c,append(node('div','fault-count'),node('span','',`Checked ${time(m.checked_at_ms)}`),node('span','',Array.isArray(m.faults)?`${m.faults.length} faults`:'Fault count unknown')));if(m.detected)c.append(button('Open module',()=>{selectedModule=m.address;navigate('module');},'button small'));grid.append(c);}if(!s?.modules?.length)root.append(append(card(),empty('No modules scanned','Only modules with a valid identification response will be marked as detected.')));else root.append(grid);
 root.append(node('div','warning-strip','The standard scan checks ten fixed addresses. The vehicle baseline checks seven more candidates. A valid response establishes module presence.'));
 const faults=card();faults.classList.add('space');sectionHead(faults,'Recorded diagnostic faults',badge(`${faultRows(s).length} records`));faults.append(faultTable(faultRows(s)));exportsBar(faults);root.append(faults);
 const raw=card();raw.classList.add('space');const details=node('details');details.append(node('summary','','Communication evidence · last 50 exchanges'));for(const e of (s?.traffic||[]).slice(-50))details.append(node('pre','',`${time(e.timestamp_ms)} · ECU ${hex(e.target)}\n${e.request?'TX '+e.request:'INTERIM · receive only; no retransmission'}\n${e.response?'RX '+e.response:'ERROR '+e.error}`));raw.append(details);root.append(raw);
}
const measuredLabels={
 STAT_GETRIEBEOELTEMPERATUR_WERT:'Transmission fluid temperature',
 STAT_ISTGANG_WERT:'Actual gear',
 STAT_EINGANGSDREHZAHL_WERT:'Input speed',
 STAT_LADEDRUCK_IST_WERT:'Actual boost pressure',
 STAT_LADEDRUCK_SOLL_WERT:'Requested boost pressure',
 STAT_RAILDRUCK_IST_WERT:'Actual rail pressure',
 STAT_RAILDRUCK_SOLL_WERT:'Requested rail pressure',
 STAT_RAD_GESCHW_VL_WERT:'Front left wheel speed',
 STAT_RAD_GESCHW_VR_WERT:'Front right wheel speed',
 STAT_RAD_GESCHW_HL_WERT:'Rear left wheel speed',
 STAT_RAD_GESCHW_HR_WERT:'Rear right wheel speed',
 STAT_RAD_GESCHW_REF_WERT:'Reference wheel speed',
 STAT_MOST_DEVICE_COUNT:'Network devices',
 STAT_MOM_AVL_FTAX_WERT:'Transfer case torque',
 ANZ_CBS:'Service items',
};
function faultClearControls(parent,m,s){
 const clear=card('Clear selected module faults','Use after the repair. The app saves the original fault memory and reads it again after clearing.');
 clear.classList.add('space');
 if(factoryAddresses.has(m.address)&&!viewed){
  const prepare=button('Prepare fault clear',()=>operation(async()=>{
   try{
    current=await api('x5_prepare_fault_clear',{address:m.address});
    notify('Before-clear report saved. Review the selected module and fault codes.');
   }catch(error){await refreshCurrent();throw error;}
  }));
  prepare.dataset.inspectAddress=String(m.address);
  clear.append(prepare);
 }
 const plan=!viewed&&current?.clear_plan?.address===m.address?current.clear_plan:null;
 if(plan){
  kv(clear,'Selected codes',plan.fault_codes.join(' · '));
  kv(clear,'Supply voltage',`${plan.ecu_supply_v.toFixed(2)} V`);
  kv(clear,'Saved before-clear report',plan.report_path);
  const check=node('input','history-check');
  check.type='checkbox';
  const input=node('input');
  input.type='text';
  input.placeholder=plan.confirmation;
  input.setAttribute('aria-label','Fault clear confirmation');
  const apply=button('Clear fault memory',()=>operation(async()=>{
   try{
    current=await api('x5_apply_fault_clear',{id:plan.id,confirmation:input.value,conditionsConfirmed:check.checked});
    const outcome=current.session.fault_clear_actions?.at(-1)?.status;
    notify(outcome==='cleared'?'The module acknowledged the clear and reported no faults on reread.':
     'The module acknowledged the clear. Faults are still reported.',outcome!=='cleared');
   }catch(error){await refreshCurrent();throw error;}
  }),'button danger');
  apply.disabled=true;
  const enable=()=>{apply.disabled=busy||monitor||!connected()||!check.checked||input.value!==plan.confirmation;};
  input.addEventListener('input',enable);
  check.addEventListener('change',enable);
  append(clear,append(node('label'),check,node('span','','The repair is complete, the vehicle is parked with the engine off, and stable external battery support is connected.')),input,apply);
 }
 for(const a of s.fault_clear_actions?.filter(a=>a.address===m.address)||[]){
  kv(clear,time(a.at_ms),{cleared:'Clear verified',faults_reported:'Faults reported after clear',
   uncertain:'Outcome uncertain',intent_saved:'Clear intent saved'}[a.status]||a.status);
  if(a.detail)clear.append(node('p','sub',a.detail));
 }
 parent.append(clear);
}
function modulePage(){
 const root=$('content'),s=report(),m=s?.modules?.find(module=>module.address===selectedModule);
 if(!m){root.append(append(card(),empty('Select a module','Open a responding controller in the ECU scanner.')));return;}
 const info=card(m.name,`${m.description} · ${hex(m.address)}`);
 append(info,node('p','ident',m.identification),button('Back to scanner',()=>navigate('modules'),'button small'));
 if(factoryAddresses.has(m.address)){
  const read=button('Read factory diagnostics',()=>operation(async()=>{
   try{
    current=await api('x5_read_module_diagnostics',{address:m.address});
    const capture=current.session.factory_reads?.find(c=>c.address===m.address);
    const failures=capture?.observations.filter(o=>o.error).length||0;
    notify(failures?`Module evidence saved. ${failures} result(s) unavailable.`:'Module diagnostics saved.',failures>0);
   }catch(error){await refreshCurrent();throw error;}
  }),'button primary');
  read.dataset.inspectAddress=String(m.address);
  info.append(read);
 }
 const identity=s.identities?.find(i=>i.address===m.address);
 const family={CAS:'CAS3',KOMB70:'KMBI_E70',CICR:'CIC',HKL_70:'HKL_70',D73N57D0:'DDE731',FRM_70:'FRM3_E7X',JBBF70:'JBBFE3R'}[identity?.profile];
 if([0,64,96,99,107,114].includes(m.address)){
  const codingRead=button('Read coding reference',()=>operation(async()=>{
   try{
    current=await api('x5_inspect',{address:m.address,coding:true});
    notify('Module coding reference saved.');
   }catch(error){await refreshCurrent();throw error;}
  }),'button small');
  codingRead.dataset.inspectAddress=String(m.address);
  info.append(codingRead);
 }
 if(family)info.append(button('Browse module coding',()=>{
  factoryDefinition=`${family}.C${identity.coding_index.toString(16).toUpperCase().padStart(2,'0')}`;
  factoryPage=0;
  factoryQuery='';
  navigate('factory');
 },'button small'));
 root.append(info);
 const faults=card('Recorded faults',Array.isArray(m.faults)?'Fault memory from the diagnostic scan.':'Fault memory unavailable for this controller.');
 faults.classList.add('space');
 if(Array.isArray(m.faults))faults.append(faultTable(m.faults.map(fault=>({module:m,fault}))));
 root.append(faults);
 if(factoryAddresses.has(m.address)||s.fault_clear_actions?.some(a=>a.address===m.address))faultClearControls(root,m,s);
 const capture=s.factory_reads?.find(c=>c.address===m.address);
 const diagnostics=card('Factory diagnostic evidence',capture
  ? `${capture.profile} · ${time(capture.at_ms)} · ${capture.complete?'Read finished':'Partial capture'}`
  : 'Import your ECU folder under Factory coding library. Read this module to save supported measurements and fault details.');
 diagnostics.classList.add('space');
 for(const o of capture?.observations||[]){
  const block=card(o.label,o.error||time(o.timestamp_ms));
  block.classList.add('space');
  for(const row of o.results){
   for(const [key,label] of Object.entries(measuredLabels)){
    if(row[key]===undefined)continue;
    const unit=row[key.replace(/_WERT$/,'_EINH')]||row.STAT_RAD_GESCHW_EINH||'';
    kv(block,label,`${row[key]}${typeof unit==='string'&&unit?' '+unit:''}`);
   }
  }
  const evidence=node('details','capture-field');
  append(evidence,node('summary','','Factory result and raw response'),
   node('p','sub',`${o.job} · TX ${o.request} · RX ${o.response||'Unavailable'}`));
  for(const row of o.results)for(const [key,value] of Object.entries(row))kv(evidence,key,String(value));
  block.append(evidence);
  diagnostics.append(block);
 }
 root.append(diagnostics);
 const coding=s.module_details?.find(c=>c.address===m.address);
 if(coding){
  const details=card('Coding and identification capture',coding.note);
  details.classList.add('space');
  for(const item of coding.items)appendReadEvidence(details,item);
  root.append(details);
 }
 exportsBar(info);
}
function powertrainPanel(parent,s){
 const panel=card('Powertrain investigation','Record cold and warm operation for comparison. These measurements provide evidence, not a complete mechanical health assessment.');
 const guidance=node('details');guidance.append(node('summary','','How to investigate light-throttle jerking'));const steps=node('ol','steps');for(const text of powertrainGuidance)steps.append(node('li','',text));guidance.append(steps);panel.append(guidance);
 panel.append(node('p','sub','Injector smooth-running corrections are not enabled: test validity and firing-order mapping need further verification. No cylinder-health conclusion is inferred.'));
 const learned=card('Gearbox learned filling-pressure corrections','Stored clutch adaptations A–E · actual hydraulic line pressure is unavailable. These values have no universal pass/fail limit.');
 if(!viewed){const read=button('Read gearbox adaptations',async()=>operation(async()=>{current=await api('x5_transmission_adaptations');notify('Learned gearbox corrections saved locally. No adaptations were reset.');}));read.dataset.powertrainRead='adaptations';read.disabled=busy||monitor||!connected();learned.append(read);}
 const a=s?.transmission_adaptations;if(a){learned.append(node('p','sub',`Captured ${time(a.at_ms)} · ${s.mode==='simulator'?'SIMULATED values':'recorded ECU evidence'}`));for(const r of a.readings)kv(learned,r.label,`${formatReading(r)} ${r.unit}`);const raw=node('details');append(raw,node('summary','','Response evidence'),node('pre','raw',a.raw));learned.append(raw);}else learned.append(node('p','sub','No adaptation capture in this session. Stop recording before reading these stored values.'));
 panel.append(learned);
 const events=card('Symptom markers','User observations with nearby recorded context (within six seconds). Markers do not identify a cause.');
 if(!viewed){const controls=node('div','actions');for(const [kind,label] of [['jerk','Mark jerking'],['smooth','Mark smooth']]){const b=button(label,()=>markSymptom(kind));b.dataset.symptomMark=kind;b.disabled=markPending||!monitor||!connected()||!s?.samples?.length;controls.append(b);}events.append(controls);}
 for(const mark of (s?.symptom_marks||[]).slice(-12).reverse()){
  const row=node('p','sub',`${time(mark.timestamp_ms)} · ${mark.kind==='jerk'?'Jerking':'Smooth'} · `),context=markerContext(s,mark);
  row.append(document.createTextNode(context.length?context.map(r=>`${r.label}: ${formatReading(r)}${r.unit?' '+r.unit:''}`).join(' · '):'No nearby supported context recorded'));events.append(row);
 }
 if(!s?.symptom_marks?.length)events.append(node('p','sub','No symptom markers recorded. A passenger can mark events while recording.'));
 panel.append(events);parent.append(panel);
}
function live(){
 const root=$('content'),s=report(),preset=recordingPresets.find(p=>p.id===recordingPreset);
 const selection=card('Recording profile',viewed?'Viewing saved measurements. Recorded values retain their original timestamps and provenance.':preset.note);
 const profile=node('select');profile.setAttribute('aria-label','Recording profile');profile.dataset.recordingPreset='true';for(const p of recordingPresets){const option=node('option','',p.label);option.value=p.id;profile.append(option);}profile.value=recordingPreset;profile.disabled=busy||monitor||!!viewed;profile.addEventListener('change',()=>{recordingPreset=profile.value;render();});selection.append(profile);root.append(selection);
 const definitions=presetChannels(recordingPreset,channelDefinitions,s,!!viewed);if(!definitions.some(([id])=>id===chartChannel))chartChannel=definitions[0]?.[0]||'rpm';
 const dashboardTick=desktopDashboard(root,s),dpfTick=recordingPreset==='cold_drivetrain'&&!viewed?()=>{}:dpfPanel(root,s),chart=card();chart.classList.add('space');const head=node('div','chart-head'),heading=node('div');
 append(heading,node('h2','','Live measurement trace'),node('p','sub','Actual (blue) and target (amber) share a chart where available · symptom markers in red · gaps stay visible'));
 const select=node('select');select.setAttribute('aria-label','Chart measurement');for(const [id,label,unit] of definitions){const opt=node('option','',`${label}${unit?' · '+unit:''}`);opt.value=id;select.append(opt);}select.value=chartChannel;select.addEventListener('change',()=>{chartChannel=select.value;drawChart();});append(head,heading,select);chart.append(head);
 const canvas=node('canvas');canvas.id='trace';canvas.setAttribute('aria-label','Live measurement chart with timestamp and unit axes');canvas.setAttribute('role','img');chart.append(canvas);
 append(chart,append(node('div','legend'),node('span','',s?.mode==='simulator'?'SIMULATED · not vehicle data':'OBD-II + exact-profile manufacturer reads · unsupported values stay unavailable'),node('span','',monitor?'RECORDING · paced sequential requests; ≥ 2 s between sweeps':'Recording stopped')));
 const tools=node('div','export-box');tools.append(node('span','','Recorded data is retained when monitoring stops.'));
 if(!viewed){const monitorButton=button(monitor?'Stop recording':'Start recording',toggleMonitor,monitor?'button danger':'button primary');monitorButton.disabled=(!monitor&&busy)||!connected()||(!monitor&&!s?.modules?.some(m=>m.address===18&&m.detected));tools.append(monitorButton);if(!monitor){const once=button('Read once',readOnce);once.disabled=busy||!connected();tools.append(once);}}
 chart.append(tools);root.append(chart);
 const sensors=node('div','sensor-grid'),values=latestReadings(s);for(const [id,label,unit] of definitions){const r=values.find(r=>r.id===id),available=Number.isFinite(r?.value),c=card();c.classList.add('sensor');if(!available)c.classList.add('unavailable');append(c,node('div','stat-label',label),append(node('div','sensor-value'),node('span','',formatReading(r)),unit?node('small','',unit):null),node('div','sensor-note',`${r?.reason||(available?`PID ${r.pid===null?'derived':hex(r.pid)}`:id.startsWith('dpf')?'Requires the matched N57 identity and a valid response':'Requires the supported ECU identity and a valid measurement')}${r?.timestamp_ms?' · '+time(r.timestamp_ms):''}`));sensors.append(c);}root.append(sensors);powertrainPanel(root,s);requestAnimationFrame(drawChart);
 liveContextTimer=window.setInterval(()=>{dashboardTick();dpfTick();},1000);
 chartObserver?.disconnect();if(window.ResizeObserver){chartObserver=new ResizeObserver(drawChart);chartObserver.observe(chart);}
}
function drawChart(){const canvas=$('trace');if(!canvas)return;const ctx=canvas.getContext('2d');if(!ctx)return;const width=canvas.clientWidth||700,height=250,ratio=window.devicePixelRatio||1;canvas.width=width*ratio;canvas.height=height*ratio;ctx.scale(ratio,ratio);ctx.clearRect(0,0,width,height);
 const samples=(report()?.samples||[]).slice(-180),definition=channelDefinitions.find(d=>d[0]===chartChannel),traces=traceChannels(chartChannel).map(id=>chartPoints(samples,id)),points=traces.flat(),values=points.filter(p=>Number.isFinite(p.v));ctx.font='10px Segoe UI';ctx.fillStyle='#8295ae';
 if(!values.length){ctx.textAlign='center';ctx.fillText('No supported samples recorded for this channel',width/2,125);return;}let low=Math.min(...values.map(p=>p.v)),high=Math.max(...values.map(p=>p.v));const span=Math.max(high-low,Math.abs(high)*.03,1);low-=span*.15;high+=span*.15;const left=64,right=width-20,top=20,bottom=214;const start=Math.min(...points.map(p=>p.t)),end=Math.max(...points.map(p=>p.t),start+1000),x=t=>left+(t-start)/(end-start)*(right-left),y=v=>bottom-(v-low)/(high-low)*(bottom-top);
 ctx.textAlign='right';for(let i=0;i<5;i++){const v=low+(high-low)*i/4,yy=y(v);ctx.strokeStyle='#263449';ctx.beginPath();ctx.moveTo(left,yy);ctx.lineTo(right,yy);ctx.stroke();ctx.fillText(formatValue(v),left-9,yy+3);}ctx.textAlign='left';ctx.fillText(definition?.[2]||'value',left,10);ctx.textAlign='center';for(let i=0;i<4;i++){const t=start+(end-start)*i/3;ctx.fillText(new Date(t).toLocaleTimeString(),x(t),239);}
 for(const [index,trace] of traces.entries()){const color=index?'#efb75d':'#60adff';ctx.strokeStyle=color;ctx.lineWidth=2;ctx.beginPath();let pen=false,last=0;for(const p of trace){if(!Number.isFinite(p.v)){pen=false;continue;}if(pen&&p.t-last<15000)ctx.lineTo(x(p.t),y(p.v));else ctx.moveTo(x(p.t),y(p.v));pen=true;last=p.t;}ctx.stroke();const finite=trace.filter(p=>Number.isFinite(p.v));if(finite.length===1){ctx.beginPath();ctx.arc(x(finite[0].t),y(finite[0].v),3,0,Math.PI*2);ctx.fillStyle=color;ctx.fill();}}
 for(const mark of report()?.symptom_marks||[]){if(mark.timestamp_ms<start||mark.timestamp_ms>end)continue;ctx.strokeStyle=mark.kind==='jerk'?'#f08080':'#72ccab';ctx.lineWidth=1;ctx.beginPath();ctx.moveTo(x(mark.timestamp_ms),top);ctx.lineTo(x(mark.timestamp_ms),bottom);ctx.stroke();ctx.fillStyle=ctx.strokeStyle;ctx.fillText(mark.kind==='jerk'?'Jerk':'Smooth',x(mark.timestamp_ms),17);}
}
async function readOnce(){await operation(async()=>{await api('x5_sample',recordingPreset==='standard'?{}:{preset:recordingPreset});await refreshCurrent();render();});}
async function markSymptom(kind){
 if(markPending||!monitor||!connected()||viewed)return;markPending=true;updateControls();
 try{current=await api('x5_mark_symptom',{kind});notify('Symptom marker saved as a user observation.');}
 catch(e){notifyError(e);}finally{markPending=false;render();}
}
async function toggleMonitor(){if(monitor){await stopMonitor();render();return;}if(busy||viewed||!connected())return;monitor=true;render();await poll();}
async function saveRecording(){try{await api('x5_save');return true;}catch(e){monitor=false;notifyError(e);return false;}}
async function poll(){
 if(!monitor)return;
 const started=Date.now();
 try{await readOnce();}
 catch(e){
  const expectedStop=!monitor&&/cancelled|stopped/i.test(String(e));monitor=false;
  await refreshCurrent();const saved=await saveRecording();render();
  if(!expectedStop)notifyError(e);else if(saved)notify('Recording stopped. Recorded samples were saved locally.');
  return;
 }
 if(!monitor||(current?.session?.samples?.length||0)%10===0){if(!await saveRecording()){render();return;}}
 if(monitor)timer=setTimeout(poll,Math.max(500,2100-(Date.now()-started)));
}
async function stopMonitor(){monitor=false;clearTimeout(timer);timer=null;await api('x5_cancel');if(!busy){try{await api('x5_save');}catch(e){notifyError(e);}}updateControls();}
function explanations(){const root=$('content'),s=report(),intro=card('Local diagnostic explanations','English reference descriptions, recorded evidence and inspection guidance. Sources and ECU applicability are shown separately. No AI, API key or internet connection.');intro.append(node('div','warning-strip','Bundled descriptions are reference material; applicability to the detected ECU remains unverified. A code alone does not establish a failed component.'));root.append(intro);const rows=faultRows(s);if(!rows.length)root.append(append(card(),empty('No recorded faults to explain','Run a successful fault scan or open a saved diagnostic report.')));for(const {module:m,fault:f} of rows){const c=card();c.classList.add('insight','space');append(c,append(node('div','insight-heading'),badge(f.code,'warn'),node('h3','',`${m.name} · ${f.description}`)),node('h4','','KNOWN FROM THE RESPONSE'),node('p','sub',`ECU ${hex(m.address)} returned code ${f.code}; raw status ${hex(f.status_raw)}. ${f.status}`),node('h4','','REFERENCE DESCRIPTION'),node('p','sub',`${f.description} — ${f.description_source}`),node('h4','','POSSIBLE CAUSES · HYPOTHESES'));const causes=node('ul');for(const text of f.possible_causes||[])causes.append(node('li','',text));c.append(causes);c.append(node('h4','','SUGGESTED INSPECTION'));const steps=node('ul');for(const text of f.inspection_steps||[])steps.append(node('li','',text));c.append(steps);root.append(c);}}
function connectionPage(){const root=$('content'),grid=node('div','grid equal'),form=card('Choose a diagnostic source','Nothing connects automatically. Real-vehicle communication starts only when you select Connect.');const modeLabel=node('label','','Connection mode'),mode=node('select');mode.id='mode';modeLabel.htmlFor='mode';for(const [value,text] of [['simulator','Simulator · virtual E90 / N52'],['simulator_service','Simulator · E70/N57 parked service test'],['vehicle','USB K+DCAN · E70 D-CAN (115200 baud)']]){const opt=node('option','',text);opt.value=value;mode.append(opt);}mode.value=selectedMode;mode.disabled=connected()||busy;mode.addEventListener('change',()=>{selectedMode=mode.value;render();});append(form,modeLabel,mode);
 if(selectedMode==='vehicle'){const label=node('label','','Detected serial ports'),row=node('div','form-row'),select=node('select');select.id='port';label.htmlFor='port';if(!ports.length)select.append(node('option','','No serial ports found'));for(const p of ports){const opt=node('option','',`${p.name} · ${p.product||p.manufacturer||'Serial device'}${p.suspected_adapter?' · FTDI candidate':''}`);opt.value=p.name;select.append(opt);}select.value=selectedPort;select.disabled=connected()||busy;select.addEventListener('change',()=>{selectedPort=select.value;});const refresh=button('Refresh',refreshPorts);refresh.disabled=busy;append(row,select,refresh);append(form,label,row);const manualLabel=node('label','','Manual COM port'),manual=node('input');manual.id='manual-port';manualLabel.htmlFor='manual-port';manual.placeholder='e.g. COM3';manual.value=selectedPort;manual.disabled=connected()||busy;manual.addEventListener('input',()=>{selectedPort=manual.value.trim().toUpperCase();});append(form,manualLabel,manual,node('p','warning-text','FTDI identification indicates a possible adapter, not confirmed K+DCAN compatibility. Set its VCP Latency Timer to 1 ms in Device Manager.'));if(portError)form.append(node('p','warning-text',portError));}
 const controls=node('div','actions space');const connect=button(connected()?'Disconnect':'Connect',async()=>{if(connected()){await stopMonitor();await operation(async()=>{current=await api('x5_disconnect');render();notify('Disconnected. Recorded results remain available.');});}else{await operation(async()=>{viewed=null;originalBackups=null;selectedBackup='';comfortBackups=[];current=await api('x5_connect',{kind:selectedMode,port:selectedMode==='vehicle'?selectedPort:null});render();notify(selectedMode!=='vehicle'?'Simulator connected. Scan to read the simulated modules.':'Serial port opened. Scan to identify responding modules.');});}},connected()?'button':'button primary');connect.disabled=busy;controls.append(connect);form.append(controls);
 const help=card('Connection checklist','For the first vehicle session, review the included user guide.');const steps=node('ol','steps');for(const t of ['Install your adapter’s official signed USB driver before going offline. Choose the cable’s documented D-CAN switch position.','Confirm the adapter’s COM number and FTDI Latency Timer = 1 ms in Windows Device Manager. Close other diagnostic software.','With the vehicle stationary, connect the cable and switch the ignition on. Select the correct COM port and Connect.','Scan once. A module is detected only after a valid response. Timeouts and unsupported layouts stay visible as unknown results.','If the USB cable is removed, the current read stops with an error. Reconnect explicitly; no automatic traffic is sent.'])steps.append(node('li','',t));help.append(steps);append(grid,form,help);root.append(grid);const policy=card('Communication policy','Identification, fault-memory, workshop and live-data reads use fixed requests.');policy.classList.add('space');append(policy,node('div','warning-strip','Named CIC and comfort changes, transfer-case oil service, same-spec battery registration and per-module fault clearing each require a fresh review and explicit confirmation. The backend permits only the matched procedure.'));root.append(policy);}
async function loadHistory(){history=await api('x5_history');compareIds=new Set([...compareIds].filter(id=>history.some(h=>h.id===id)));if(page==='history')render();}
function historyPage(){const root=$('content'),tools=node('div','history-toolbar');append(tools,node('span','',`${history.length} locally saved sessions`),button('Import JSON',async()=>{await stopMonitor();await operation(async()=>{const s=await api('x5_import');if(s){viewed=s;await loadHistory();notify('Imported report. File data is user supplied; provenance is preserved.');}});render();}),button('Refresh',loadHistory),button('Compare selected',compareSelected,'button primary'));root.append(tools);
 if(!history.length)root.append(append(card(),empty('Your diagnostic history starts here','Scans save automatically. Save a session to retain measurements; reports stay on this computer.')));else{const wrap=node('div','table-wrap card'),table=node('table'),head=node('tr');for(const t of ['COMPARE','RECORDED','SOURCE / VIN','MODULES','FAULTS','SAMPLES',''])head.append(node('th','',t));append(table,append(node('thead'),head));const body=node('tbody');for(const h of history){const row=node('tr'),box=node('input','history-check');box.type='checkbox';box.checked=compareIds.has(h.id);box.setAttribute('aria-label',`Select session ${h.id}`);box.addEventListener('change',()=>{if(box.checked)compareIds.add(h.id);else compareIds.delete(h.id);});append(row,append(node('td'),box),node('td','',time(h.started_at_ms)),append(node('td'),badge(h.mode.toUpperCase(),h.mode==='simulator'?'warn':'ok'),node('small','',h.vin||'VIN unavailable')),node('td','',h.modules),node('td','',h.faults??'—'),node('td','',h.samples),append(node('td'),button('Open',async()=>{await stopMonitor();viewed=await api('x5_load',{id:h.id});navigate('overview');},'button small')));body.append(row);}append(table,body);wrap.append(table);root.append(wrap);}
 if(comparison){const c=card('Session comparison',`${time(comparison.a.started_at_ms)} → ${time(comparison.b.started_at_ms)} · ${comparison.a.vin}`);c.classList.add('space');for(const [key,label] of [['added','Newly reported faults'],['absent','No longer reported (does not establish a repair)'],['statusChanged','Changed raw status'],['incomplete','Cannot compare: incomplete module reads']]){c.append(node('h4','',label));c.append(node('p','sub',comparison.result[key].join(' · ')||'None'));}c.append(node('h4','','Latest recorded values · descriptive comparison'),node('p','sub','Use Preventive Maintenance for trends grouped by operating conditions.'));for(const r of comparison.result.readings)c.append(node('div','compare-metrics',`${r.label}: ${formatValue(r.before)} → ${formatValue(r.after)} ${r.unit}`));root.append(c);}}
async function compareSelected(){if(compareIds.size!==2)throw new Error('Select exactly two sessions.');const reports=await Promise.all([...compareIds].map(id=>api('x5_load',{id})));reports.sort((a,b)=>a.started_at_ms-b.started_at_ms);comparison={a:reports[0],b:reports[1],result:compareReports(...reports)};render();}
const mountMaintenance=createMaintenanceView(api,notify);
const pages={maintenance:['Preventive Maintenance','Plan service and review saved diagnostic evidence.',()=>mountMaintenance($('content'))],factory:['Factory coding library','Stage factory settings and review supported changes.',factoryLibrary],customize:['E70 personalisation','Factory-feature research and your local dashboard preferences.',customizationsPage],workshop:['Module details & services','Read DDE, CIC and VTG evidence and review matched services.',workshop],overview:['Vehicle overview','A clear view of your vehicle. Every reading backed by a response.',overview],modules:['ECU & fault scanner','Successful communication establishes detection. Missing responses remain unknown.',modules],live:['Live engine data','Verified measurements, clear units, and a timestamp for every sample.',live],explain:['Diagnostic insights','Known evidence, reference descriptions, and inspection suggestions.',explanations],history:['Session history','Your diagnostic records, saved locally and available offline.',historyPage],connection:['Connection manager','Connect your USB K+DCAN adapter or explore the vehicle simulator.',connectionPage]};
function render(){if(liveContextTimer!==null){window.clearInterval(liveContextTimer);liveContextTimer=null;}chartObserver?.disconnect();const [title,desc,fn]=pages[page];$('page-title').textContent=title;$('page-description').textContent=desc;$('breadcrumb').textContent=title;document.querySelectorAll('[data-page]').forEach(n=>n.classList.toggle('active',n.dataset.page===page));$('content').replaceChildren();fn();updateControls();}
pages.module=['Module workspace','Identification, stored faults, coding evidence and factory readings.',modulePage];
function navigate(next){
 page=next;
 render();
 if(next==='history')loadHistory().catch(notifyError);
 if(next==='factory'&&!busy&&!monitor)operation(loadFactory).catch(notifyError);
}
export async function initialize(){
 document.documentElement.dataset.theme=preferences.theme;
 document.querySelectorAll('[data-page]').forEach(n=>n.addEventListener('click',()=>navigate(n.dataset.page)));
 $('scan').addEventListener('click',()=>operation(async()=>{$('progress').hidden=false;$('progress-text').textContent='Reading module identifications…';$('progress-bar').value=0;try{current=await api('x5_scan');navigate('modules');const incomplete=current.session.modules.filter(m=>!m.detected||!Array.isArray(m.faults)).length;const detailErrors=(current.session.module_details||[]).some(c=>!c.finished||c.items.some(i=>i.error));const missingCic=workshopReadiness(current.session).cic?.coding_index===0x1A&&workshopReadiness(current.session).blocks<5;notify(incomplete?`Scan saved. ${incomplete} module fault read(s) incomplete; the fault total is a lower bound.`:detailErrors||missingCic?'Fault scan saved; coding/service evidence is incomplete. Review Module details & services.':'Scan saved, including matched coding/service captures.',incomplete>0||detailErrors||missingCic);}catch(e){await refreshCurrent();navigate('modules');throw e;}finally{$('progress').hidden=true;}}).catch(notifyError));
 $('cancel').addEventListener('click',()=>{monitor=false;clearTimeout(timer);api('x5_cancel').then(()=>notify('Stop requested. Waiting for the current bounded request to finish.')).catch(notifyError);});
 $('save').addEventListener('click',()=>operation(async()=>notify(`Session saved to ${await api('x5_save')}`)).catch(notifyError));
 if(window.__TAURI__?.event?.listen)await window.__TAURI__.event.listen('x5-progress',e=>{const p=e.payload;$('progress-text').textContent=`${p.done} / ${p.total} · ${p.module.name} · ${p.module.detected?'responded':'no valid response'}`;$('progress-bar').max=p.total;$('progress-bar').value=p.done;});
 if(window.__TAURI__?.event?.listen)await window.__TAURI__.event.listen('x5-error',async e=>{await refreshCurrent();render();notify(e.payload,true);});
 if(window.__TAURI__?.event?.listen)await window.__TAURI__.event.listen('x5-stage',e=>{$('progress-text').textContent=String(e.payload);$('progress-bar').removeAttribute('value');});
 if(window.__TAURI__?.event?.listen)await window.__TAURI__.event.listen('x5-coding-progress',e=>{const labels={preflight:'Rechecking module, complete backup and parked conditions…',block_write:'Writing the reviewed comfort settings…',working_readback:'Checking the written coding…',module_restart:'Restarting the selected module…',master_copy:'Saving the CIC working configuration to master storage…',reference_crc:'Saving the CIC reference CRC…',complete_readback:'Verifying all captured coding blocks…'};$('progress-text').textContent=labels[e.payload.stage]||'Checking comfort coding…';$('progress-bar').removeAttribute('value');});
 render();await refreshCurrent();await refreshPorts();render();
 window.addEventListener('beforeunload',()=>{if(liveContextTimer!==null)window.clearInterval(liveContextTimer);monitor=false;clearTimeout(timer);api('x5_cancel').catch(()=>{});});
}
export const ready=initialize();
