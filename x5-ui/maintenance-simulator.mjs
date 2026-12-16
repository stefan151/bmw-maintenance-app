// SPDX-License-Identifier: GPL-3.0-or-later
import {channelDefinitions} from './model.mjs';

export const scenarios=[
 ['highway','Highway with observed regeneration'],['city','Short city trips'],
 ['cooling','Coolant drops during steady driving'],['frequency','Shorter regeneration intervals'],
 ['blocked','Regeneration followed by a blocked state'],['pressure','Pressure changes at matched conditions'],
 ['battery','Short-trip supply voltage observations'],['egr','EGR tracking deviation'],
 ['charge','Charge-pressure tracking deviation'],['jerk','Cold drivetrain jerking'],
 ['missing','Missing and contradictory evidence'],['disconnect','Recording ends during regeneration'],
 ['vehicles','Independent simulator vehicle histories'],
];

const units=new Map(channelDefinitions.map(([id,,unit])=>[id,unit]));
const DAY=86400000;

export function simulatedReports(scenario,now=Date.now()){
 return Array.from({length:scenario==='frequency'?6:5},(_,n)=>{
  const t=now-(7-n)*DAY;
  const length=scenario==='city'?20:scenario==='disconnect'?19:110;
  const samples=Array.from({length},(_,i)=>{
   const at=t+i*10000;
   const active=['highway','blocked','frequency','disconnect','missing'].includes(scenario)&&i>=12&&i<22;
   const completed=!['blocked','disconnect'].includes(scenario)&&i>=22;
   const interval=scenario==='frequency'&&n>=4?180:400+n*8;
   const coolant=scenario==='cooling'?Math.min(76,35+i*2)-Math.min(18,Math.max(0,i-27)*.65):Math.min(88,25+i*1.8);
   const values={rpm:1700,speed:65,coolant,iat:15,oil:Math.min(85,30+i),
    voltage:scenario==='battery'?12.5+(i%3)*.1:14.1,
    dpf_regen:active?1:0,dpf_blocked:scenario==='blocked'&&i>=22||scenario==='missing'&&i===15?1:0,
    dpf_requested:active?1:0,dpf_distance:completed?0.5+(i-22)/9:interval,
    dpf_elapsed:completed?0.01+(i-22)/360:9,
    dpf_soot:completed?6:28,dpf_pressure:scenario==='pressure'?3+n*.3+i%3*.06:2+i%3*.03,
    dpf_temperature:active?540:230,dde_rail_actual:448+i%3,dde_rail_target:450,
    dde_charge_actual:scenario==='charge'?1200-n*23+i%4:1195,dde_charge_target:1200,
    dde_air_actual:480,dde_air_target:490,dde_egr_command:35,
    dde_egr_error:scenario==='egr'?4+n*2+(i%3):1,
    egs_oil_temp:Math.min(70,18+i),egs_gear:5,egs_converter:1,
    egs_sampled_slip:scenario==='jerk'&&i<35?60+i%4*16:18+i%3};
   if(scenario==='missing'&&i%3===0){delete values.dpf_distance;delete values.coolant;}
   return {timestamp_ms:at,readings:Object.entries(values).map(([id,value])=>({id,value,unit:units.get(id),timestamp_ms:at}))};
  });
  return {id:`synthetic-${scenario}-${n}`,mode:'simulator',started_at_ms:t,samples,
   identities:[{address:18,profile:'Synthetic DDE',part_number:scenario==='vehicles'&&n>=3?'SYNTH-B':'SYNTH-A'}],
   symptom_marks:scenario==='jerk'?[{kind:'jerk',timestamp_ms:t+140000}]:[]};
 });
}
