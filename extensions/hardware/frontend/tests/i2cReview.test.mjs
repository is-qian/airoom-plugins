import test from 'node:test';
import assert from 'node:assert/strict';
import { i2cPlan } from '../src/i2cReview.ts';
import { reviewReference, reviewRows } from '../src/designReview.ts';
import { powerPlan } from '../src/powerReview.ts';

const lines = [{net:'/Panel/SDA'}, {net:'/Panel/SCL'}, {net:'/Sensor/SDA'}];
function form(values) {
  const data = new FormData();
  for (const [name,value] of Object.entries(values)) data.set(name,String(value));
  return data;
}

test('power and I²C fields share a form without mixing line names or units', () => {
  const data = form({'0-volts':3.3, '0-toleranceV':0.1, 'line-0-modeKhz':400, 'line-0-capPf':200,
    'line-0-tolerancePct':0,'line-1-modeKhz':400, 'line-1-volV':0.4, 'line-1-sinkMa':3,
    'line-2-highMinV':2.4, 'line-2-highMaxV':3.6});
  assert.deepEqual(i2cPlan(lines,data,false), {
    '/Panel/SDA':{modeKhz:400, capPf:200, tolerancePct:0},
    '/Panel/SCL':{modeKhz:400, volV:0.4, sinkMa:3},
    '/Sensor/SDA':{highMinV:2.4, highMaxV:3.6},
  });
  const power = powerPlan([{net:'VCC',loads:{}}],data,true);
  assert.equal(power.VCC.volts,3.3);
  assert.equal(power.VCC.toleranceV,0.1);
  assert.equal(power.VCC.capPf,undefined);
});

test('blank fields leave no I²C assumptions', () => {
  assert.equal(i2cPlan(lines,form({'line-1-sinkMa':''}),true), undefined);
  assert.deepEqual(i2cPlan(lines,form({'line-2-capPf':350}),false), {'/Sensor/SDA':{capPf:350}});
});

test('invalid pin limits, modes or loads fail with the exact line name', () => {
  for (const values of [{'line-1-sinkMa':0}, {'line-1-tolerancePct':100}, {'line-1-modeKhz':800},
      {'line-1-capPf':-2}, {'line-1-highMaxV':3.3,'line-1-highMinV':4}, {'line-1-highMinV':1,'line-1-volV':1},
      {'line-1-volV':'unknown'}]) {
    assert.throws(()=>i2cPlan(lines,form(values),true),/Panel\/SCL/);
  }
});

test('I²C findings locate the resistor, never a reference-like net name', () => {
  const rows=[['I2C','error','i2c.rise','R7','/Panel/SDA'],['I2C','unverified','i2c.peer','','U2']];
  assert.equal(reviewReference(rows[0]),'R7');
  assert.equal(reviewReference(rows[1]),undefined);
  assert.deepEqual(reviewRows(rows,'sda','I2C','error'),[rows[0]]);
});
