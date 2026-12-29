import assert from 'node:assert/strict';
import test from 'node:test';
import {solidPlan,solidRequest} from '../src/solid.ts';
import {reviewCenter,removeCase} from '../src/systemMass.ts';
import {recordBuild} from '../src/buildHistory.ts';

const plan={parts:[{name:'Pin',at:[0,0,0],features:[{kind:'box'}],material:'Steel'}],
  enclosure:{},systemMass:{limitG:20,boardDensityGcm3:1.85,componentG:{R1:0.01},trayDensityGcm3:1.1,lidDensityGcm3:1.2},
  cables:[{points:[[1,2,3],[4,5,6]],diameter:2,radius:5,minRadius:4,allowance:9,gramsPerMeter:30}]};

test('linked requests keep cable mass and case inputs, removing a case drops only its densities',()=>{
  assert.deepEqual(solidRequest(JSON.stringify(plan),true,'board','revision').plan,plan);
  const next=solidPlan(JSON.stringify(removeCase(plan)));
  assert.deepEqual(next.systemMass,{limitG:20,boardDensityGcm3:1.85,componentG:{R1:.01}});
  assert.equal(plan.systemMass.lidDensityGcm3,1.2);
});

test('mass inputs reject malformed data and double counting an entire PCBA',()=>{
  for(const systemMass of [null,[],false,{componentG:{R1:'10'}},{pcba:{massG:'2'}},{pcba:{},componentG:{R1:1}},
    {pcba:{},boardDensityGcm3:1.85},{limit:20},{componentG:[]}])
    assert.equal(solidPlan(JSON.stringify({...plan,systemMass})),undefined);
  assert.equal(solidPlan(JSON.stringify({...plan,cables:[{...plan.cables[0],gramsPerMeter:'3'}]})),undefined);
  assert.ok(solidPlan(JSON.stringify({...plan,systemMass:{pcba:{massG:10,x:0,y:-2,z:0}}})));
});

test('system center never falls back to the mechanical subset when coverage is incomplete',()=>{
  const old={massProperties:{centerMm:[1,2,3]}};
  assert.deepEqual(reviewCenter(old),[1,2,3]);
  assert.equal(reviewCenter({...old,systemMass:{}}),undefined);
  const current={...old,board:{},systemMass:{centerMm:[4,5,6]}};
  assert.equal(reviewCenter(current),undefined);
  assert.deepEqual(reviewCenter({...current,fixedMeshes:[{}]}),[4,5,6]);
});

test('history keeps separate mechanical and system results, never promotes a subtotal',()=>{
  const base={status:'clear',parts:[],checks:[],massProperties:{massG:3},systemMass:{massG:15,centerMm:[0,1,2]}};
  const first=recordBuild([],'board',plan,base);
  const [a,b]=recordBuild(first,'board',{...plan,systemMass:{}},{...base,status:'blocked',systemMass:{knownMassG:3}});
  assert.equal(a.systemG,undefined);
  assert.equal(a.massG,3);
  assert.equal(b.systemG,15);
  assert.deepEqual(b.systemCenter,[0,1,2]);
});
