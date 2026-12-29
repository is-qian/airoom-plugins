import test from 'node:test';
import assert from 'node:assert/strict';
import {gateDefaults, mosfetPlan} from '../src/mosfetReview.ts';
import {reviewReference, reviewRows} from '../src/designReview.ts';
import {i2cPlan} from '../src/i2cReview.ts';
import {powerPlan} from '../src/powerReview.ts';

const devices=[{ref:'Q1',voltage:{}},{ref:'Q2'},{ref:'Q3',voltage:{}}];
const form=(entries,i=0)=>{
  const data=new FormData();
  for(const [k,v] of Object.entries(entries)) data.set('fet-'+i+'-'+k,String(v));
  return data;
};
test('MOSFET preserves signed values, zero and exact reference across unsupported devices',()=>{
  const input={gateOnV:[0,0.1],gateOffV:[3.1,3.4],driveV:2.5,offV:0,leakageUa:0,tolerancePct:5,vgsMinV:-8,vgsMaxV:8};
  const {gateOnV,gateOffV,...fields}=gateDefaults(input);
  assert.deepEqual(mosfetPlan(devices,form(fields,2),false),{Q3:input});
  assert.equal(mosfetPlan(devices,form(fields,1),false),undefined);
  assert.equal(mosfetPlan(devices,new FormData(),false),undefined);
});
test('MOSFET rejects partial ranges, reversed limits and incorrect signed ratings',()=>{
  for(const fields of [{onHi:3},{offLo:0},{onLo:2,onHi:1},{vgsMinV:1},{vgsMaxV:0},
    {driveV:0},{offV:-1},{driveV:1,offV:1},{offV:Infinity},{leakageUa:-1},{tolerancePct:100},{offHi:1001,offLo:0}]) {
    assert.throws(()=>mosfetPlan(devices,form(fields),true),/Q1/);
  }
});
test('MOSFET and bus inputs coexist with rail values without implicit defaults',()=>{
  const data=form({onLo:2.9,onHi:3.4});
  data.set('0-volts','3.3');
  data.set('line-0-capPf','200');
  assert.deepEqual(mosfetPlan(devices,data,false).Q1.gateOnV,[2.9,3.4]);
  assert.equal(mosfetPlan(devices,data,false).Q1.driveV,undefined);
  assert.equal(i2cPlan([{net:'SDA'}],data,false).SDA.capPf,200);
  assert.equal(powerPlan([{net:'VDD',loads:{}}],data,false).VDD.volts,3.3);
});
test('MOSFET issue links the switch while retaining the diode evidence',()=>{
  const row=['MOSFET','error','fet.flybackPolarity','Q2','L1 · D3','hash'];
  assert.deepEqual(reviewRows([row],'D3','MOSFET','error'),[row]);
  assert.equal(reviewReference(row),'Q2');
  assert.equal(reviewReference(['MOSFET','unverified','failed','Check Q2']),undefined);
});
