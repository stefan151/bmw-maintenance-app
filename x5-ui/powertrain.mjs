// SPDX-License-Identifier: GPL-3.0-or-later
export const recordingPresets=[
 {id:'standard',label:'Standard engine + DPF',note:'Standard OBD measurements and matched N57 DPF evidence. DPF reads are at least ten seconds apart.'},
 {id:'engine',label:'Engine air and fuel comparison',note:'Adds DDE rail pressure, charge pressure and air mass actual/target pairs, plus EGR command and reported deviation. These observations do not establish a failed component.'},
 {id:'cold_drivetrain',label:'Cold drivetrain jerking',note:'Prioritizes engine and gearbox context: speed, coolant, rail/air/charge comparison, EGS oil temperature, gear, converter state and shaft speeds. DPF polling pauses for this profile. Sequential samples cannot resolve rapid shudder vibration.'}
];
export function presetChannels(id,definitions,session,historical=false){
 if(historical){const recorded=new Set((session?.samples||[]).flatMap(s=>s.readings.map(r=>r.id)));return definitions.filter(([id])=>recorded.has(id));}
 return definitions.filter(([channel])=>id==='cold_drivetrain'?['rpm','speed','coolant'].includes(channel)||channel.startsWith('dde_')||channel.startsWith('egs_'):!channel.startsWith('egs_')&&(id==='engine'||!channel.startsWith('dde_')));
}
export function traceChannels(id){
 for(const prefix of ['dde_rail','dde_charge','dde_air'])if([prefix+'_actual',prefix+'_target'].includes(id))return [prefix+'_actual',prefix+'_target'];
 return [id];
}
export function markerContext(session,mark){
 // Each value must be close to the user's event, not merely the last value.
 return ['coolant','egs_oil_temp','egs_gear','egs_converter','egs_sampled_slip'].flatMap(id=>{
  const nearest=(session?.samples||[]).flatMap(s=>s.readings).filter(r=>r.id===id&&Number.isFinite(r.value)&&Math.abs(r.timestamp_ms-mark.timestamp_ms)<=6000)
   .sort((a,b)=>Math.abs(a.timestamp_ms-mark.timestamp_ms)-Math.abs(b.timestamp_ms-mark.timestamp_ms))[0];
  return nearest?[nearest]:[];
 });
}
export const powertrainGuidance=[
 'Start the recording while parked. During a drive, let a passenger operate the laptop and mark jerking or smooth operation. Record normal gentle driving while cold, then comparable conditions after warming up.',
 'Compare converter state and engine/turbine speeds alongside rail, air-mass and charge-pressure tracking. Controlled converter slip can be normal; sequential speed difference is not a measured high-frequency slip or a diagnosis.',
 'Actual gearbox hydraulic pressure is unavailable for this controller. Learned filling-pressure corrections are separate stored adaptations, with no universal wear or pass/fail limit.',
 'For suspected restriction, use the separate DPF view with pressure, soot, temperature and regeneration evidence. Air/EGR/fuel control, tyres, transfer case and mechanical faults can also cause similar symptoms.',
 'A scan cannot certify engine or transmission health. Preserve fault evidence before service; do not reset transmission adaptations as a diagnostic shortcut.'
];
