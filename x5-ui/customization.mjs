// SPDX-License-Identifier: GPL-3.0-or-later
export const personalizationOptions=[
 {id:'digital_speed',label:'Digital speed in the car’s board computer',module:'KOMB70 / KMBI_E70',
  description:'An extra speed page selected with the BC button on the indicator stalk. This does not replace the instrument cluster.',
  status:'Guarded coding available · matched C03',detail:'Prepare digital speed saves the complete original coding. Explicit application updates the setting and checksum, reads it back, restarts the matched module and verifies all blocks. Original coding can be restored from its saved backup.'},
 {id:'startup_volume',label:'Maximum iDrive volume at startup',module:'CIC / CICM',
  description:'Limit the volume restored when iDrive starts.',status:'CIC.C1A map imported · feature integration pending',
  detail:'The matching coding library is available. This setting needs selection and validation in the shared coding workflow before it can be applied.'},
 {id:'mirrors',label:'Mirror folding with convenient closing',module:'FRM + power-folding mirror hardware',
  description:'Use the existing comfort-locking function to fold equipped mirrors.',status:'Hardware and FRM verification needed',
  detail:'Depends on installed power-folding mirrors and the matching FRM variant. Older FRM modules also require attention to their documented memory-corruption risk. This build does not write FRM coding.'},
 {id:'welcome',label:'Welcome-light duration and lighting choices',module:'FRM',
  description:'Personalise an existing welcome-light function while retaining normal road-lighting behaviour.',status:'Matching coding map needed',
  detail:'Available options vary with lighting hardware and software. No lamp actuation, warning suppression or raw coding editor is exposed.'},
 {id:'cic_style',label:'Custom CIC wallpaper or a newer tile interface',module:'Factory CIC head unit',
  description:'The factory CIC is a different platform from newer BMW iDrive systems.',status:'No verified simple coding method',
  detail:'These PRG files do not provide an arbitrary-wallpaper or modern-iDrive conversion. A compatible CarPlay/Android Auto MMI interface is a separate hardware route worth evaluating; fitment is not established by the diagnostic cable.'},
];
export const optionSource='Feature candidates cross-checked against BimmerCode’s published E70 support list: https://bimmercode.app/vehicles/e70/. Published support is not a byte-level coding map or proof of installed hardware.';
export const libraryResearch={date:'2026-11-02',files:1813,readable:1811,unrecognized:2,
 clusterDefinition:'KOMB70.PRG',clusterSha256:'eee7b30207d9b05a7b5e5d8ff1bfacf2a5c7c328b3cebb2da0e31200b8d11aa6',
 note:'The owner-supplied library was inspected offline. No PRG code is executed or bundled. Diagnostics and coding parameter definitions are separate; no feature is enabled merely because a job name exists.'};
export const defaultPreferences={theme:'midnight',speedUnit:'km/h',pinned:['rpm','coolant','voltage','dpf_soot']};
export function normalizePreferences(value,channels){
 const known=new Set(channels.map(c=>c[0]));
 return {theme:['midnight','graphite','amber'].includes(value?.theme)?value.theme:'midnight',
  speedUnit:['km/h','mph'].includes(value?.speedUnit)?value.speedUnit:'km/h',
  pinned:Array.isArray(value?.pinned)?[...new Set(value.pinned.filter(id=>typeof id==='string'&&known.has(id)&&id!=='speed'))].slice(0,6):[...defaultPreferences.pinned]};
}
export function displayedSpeed(reading,unit){
 if(!Number.isFinite(reading?.value)||reading.unit!=='km/h')return null;
 return unit==='mph'?reading.value/1.609344:reading.value;
}
