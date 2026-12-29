import test from 'node:test';
import assert from 'node:assert/strict';
import {powerKey, powerPlan, powerFindings} from '../src/powerReview.ts';
import {reviewReference} from '../src/designReview.ts';

const rails = [
  {net:'/Supply/VBUS', loads:{U2:['1']}},
  {net:'VDD33', loads:{U1:['1','16','32','48','64'], Y1:['4']}},
];

function form(values) {
  const data = new FormData();
  for (const [key, v] of Object.entries(values)) data.set(key, String(v));
  return data;
}

test('power budgets attach one triple to each fitted load on an exact net', () => {
  const data = form({'0-volts':5,'1-volts':3.3,'1-toleranceV':0.1,'1-headroomV':0.4,
    '1-load0-0':0,'1-load0-1':25,'1-load0-2':140,'0-extra-0':0,'0-extra-1':0,'0-extra-2':0});
  const p = JSON.parse(JSON.stringify(powerPlan(rails, data, true)));
  assert.deepEqual(p['/Supply/VBUS'], {volts:5, extraMa:[0,0,0], loadsMa:{}});
  assert.deepEqual(p.VDD33, {volts:3.3, toleranceV:0.1, headroomV:0.4, loadsMa:{U1:[0,25,140]}});
});

test('partial triples and invalid tolerances are never replaced with zero', () => {
  for (const raw of [{'1-load1-0':0},{'1-extra-1':3},{'1-limitMa':-2},{'1-volts':3,'1-toleranceV':3},{'1-toleranceV':0.2}]) {
    assert.throws(()=>powerPlan(rails,form(raw),false),/VDD33/);
  }
});

test('budget identity changes with workspace, room, file or revision', () => {
  const key = ['ws','r','design.kicad_pro','abc'];
  key.forEach((_, i)=>assert.notEqual(powerKey(...key),powerKey(...key.map((v,j)=>i===j?'other':v))));
  assert.equal(reviewReference(['Power','error','power.range','U3','3','VCC','VDD33']), 'U3');
  assert.equal(reviewReference(['Power','unverified','power.inputs','','VDD33']), undefined);
});

test('schematic strings remain literal map keys', () => {
  const rail = {net:'__proto__',loads:{constructor:['1']}};
  const p=powerPlan([rail],form({'0-load0-0':0,'0-load0-1':1,'0-load0-2':2}),false);
  assert.deepEqual(p.__proto__.loadsMa.constructor, [0,1,2]);
});

test('group equal limits by rail, keep different conditions and prioritize errors', () => {
  const groups=powerFindings([
    ['Power','unverified','power.unknown','Y1'],
    ['G431','error','supply.short','U1'],
    ...['16','32','48','64'].map(pin=>['Power','error','power.range','U1',pin,'VDD','VDD33','3.65 V','1.71–3.6 V']),
    ['Power','error','power.range','U3','3','VCC','VDD33','3.65 V','3–3.6 V'],
    ['Power','error','power.range','U4','8','VCC','VDD33','3.65 V','3–3.6 V'],
  ]);
  assert.deepEqual(groups.map(g=>[g.rule,...g.refs]),[
    ['power.range','U1'],['power.range','U3','U4'],['power.unknown','Y1'],
  ]);
});

const cascade = [
  {net:'VIN', loads:{U5:['1']}},
  {net:'MID', drivers:['U5'], loads:{U2:['1']}, dcdcCandidate:'VIN'},
  {net:'OUT', drivers:['U2'], loads:{}, upstream:'MID'},
];

test('only a confirmed converter attaches total efficiencies to the output', () => {
  const eta = {'1-eta-0':75,'1-eta-1':90,'1-eta-2':88,'1-noLoadMa':0};
  assert.equal(powerPlan(cascade,form(eta),false).MID.dcdc,undefined);
  const p=powerPlan(cascade,form({...eta,'1-convert':'on'}),true);
  assert.deepEqual(p.MID.dcdc,{ref:'U5',upstream:'VIN',efficiencyPct:[75,90,88],noLoadMa:0});
  assert.deepEqual(p.VIN.loadsMa,{});
  for(const override of [{'1-eta-0':''},{'1-eta-0':0},{'1-eta-2':101},{'1-noLoadMa':-1}]) {
    assert.throws(()=>powerPlan(cascade,form({...eta,'1-convert':'on',...override}),false),/MID/);
  }
});

test('LDO ambient can be negative and thermal inputs are optional as a group', () => {
  const t={'2-ambientC':-20,'2-limitC':115,'2-thetaJa':120};
  assert.deepEqual(powerPlan(cascade,form(t),true).OUT.thermal,{ambientC:-20,limitC:115,thetaJa:120});
  assert.equal(powerPlan(cascade,form({}),false).OUT.thermal,undefined);
  for(const override of [{'2-ambientC':''},{'2-ambientC':-274},{'2-thetaJa':0},{'2-limitC':501}]) {
    assert.throws(()=>powerPlan(cascade,form({...t,...override}),true),/OUT/);
  }
});

test('thermal violations retain mode, rail and limit evidence',()=>{
  const rows=['run','peak'].map(m=>['Power','error','power.hot','U2','VDD33',m,'121 °C > 115 °C','#digest']);
  const warnings=powerFindings(rows);
  assert.deepEqual(warnings.map(w=>w.detail),['VDD33 · run · 121 °C > 115 °C','VDD33 · peak · 121 °C > 115 °C']);
  assert.equal(reviewReference(rows[0]),'U2');
});

const copperFields = {'1-sourcePad':' U2.5 ','1-tempC':-20,'1-copperUm':35,'1-platingUm':20,
  '1-maxDropMv':3,'1-traceAMm2':40,'1-viaAMm2':20};

test('copper profile keeps the exact pad keys and independent trace and via limits',()=>{
  const p=powerPlan(rails,form({...copperFields,'1-extraPad':'U1.16'}),true);
  assert.deepEqual(p.VDD33.copper,{sourcePad:'U2.5',extraPad:'U1.16',tempC:-20,copperUm:35,
    platingUm:20,maxDropMv:3,traceAMm2:40,viaAMm2:20});
  assert.equal(p['/Supply/VBUS'].copper,undefined);
});

test('an incomplete process, unassigned extra current or duplicate source is rejected',()=>{
  for(const override of [{'1-platingUm':''},{'1-copperUm':0},{'1-viaAMm2':0},{'1-tempC':201},
    {'1-sourcePad':'U2'},{'1-extraPad':'U2.5'},{'1-extra-0':0,'1-extra-1':0,'1-extra-2':1}])
    assert.throws(()=>powerPlan(rails,form({...copperFields,...override}),false),/VDD33/);
});

test('copper issues keep separate coordinates and pad voltage evidence',()=>{
  const rows=['track','via'].map(k=>['Power','error','power.density','U2','VDD33','peak',k,'(1, 2) mm','15 > 10','#id']);
  rows.push(['Power','error','power.padLow','U3','VDD33','peak','U3.3','2.999 V < 3 V','p.6','#id']);
  const groups=powerFindings(rows);
  assert.equal(groups.length,3);
  assert.match(groups[1].detail,/via · \(1, 2\)/);
  assert.equal(groups[2].detail,'VDD33 · peak · U3.3 · 2.999 V < 3 V · p.6');
});
