import assert from 'node:assert/strict';
import test from 'node:test';
import {removePoint,extendRoute} from '../src/cables.ts';
import {solidPlan,solidRequest} from '../src/solid.ts';
import {dimensionsOf,withFormulas} from '../src/parameters.ts';

const cable={points:[[5,-5,5],[30,-5,5],[30,-23,5]],diameter:3,radius:6,minRadius:5,allowance:10};
const plan={parts:[{name:'Slide',at:[0,0,0],features:[{kind:'box'}]}],cables:[cable]};

test('solid requests preserve cable coordinates and optional stock, rejecting malformed input',()=>{
  assert.deepEqual(solidRequest(JSON.stringify(plan),false,''),{action:'solid',plan});
  for(const change of [{points:[[0,0,1]]},{points:[[0,0,1],[2,3]]},{available:'20'},
    {diameter:null},{points:Array(13).fill([0,0,0])},{formulas:{radius:7}}]){
    assert.equal(solidPlan(JSON.stringify({...plan,cables:[{...cable,...change}]})),undefined);
  }
  assert.equal(solidPlan(JSON.stringify({...plan,cables:Array(5).fill(cable)})),undefined);
});

test('point removal keeps formulas with the intended waypoint and removes only deleted axes',()=>{
  const linked={...cable,formulas:{'points.0.2':'Z','points.1.0':'X','points.2.1':'Y',radius:'R'}};
  const updated=removePoint(linked,1);
  assert.deepEqual(updated.points,[cable.points[0],cable.points[2]]);
  assert.deepEqual(updated.formulas,{'points.0.2':'Z','points.1.1':'Y',radius:'R'});
  assert.equal(removePoint(updated,0),updated);
  assert.equal(linked.points.length,3);
});

test('a new path leg changes direction and respects the waypoint limit',()=>{
  const longer=extendRoute(cable);
  assert.deepEqual(longer.points[3],[50,-23,5]);
  assert.equal(cable.points.length,3);
  const full={...cable,points:Array(12).fill([0,0,0])};
  assert.equal(extendRoute(full),full);
});

test('stock and XYZ formula slots stay distinct across multiple routes',()=>{
  const paired={...plan,cables:[cable,{...cable,available:0}]};
  const slots=dimensionsOf(paired);
  assert.equal(slots.find(s=>s.id==='cable1/points.2.2').label,'Cable#2 · P3 Z');
  assert.equal(slots.some(s=>s.id==='cable0/available'),false);
  const linked=withFormulas(paired,[['Height','PCB_T + 3.4']],{'cable1/points.2.2':'Height','cable1/available':'55','cable0/minRadius':'6'});
  assert.deepEqual(linked.cables[0].formulas,{minRadius:'6'});
  assert.deepEqual(linked.cables[1].formulas,{'points.2.2':'Height',available:'55'});
  assert.equal(cable.formulas,undefined);
});
