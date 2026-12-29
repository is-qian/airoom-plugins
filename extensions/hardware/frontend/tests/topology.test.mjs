import assert from 'node:assert/strict';
import test from 'node:test';
import {removable,selectedFeature,topologyPlan} from '../src/topology.ts';
import {solidPlan} from '../src/solid.ts';

const mesh={
  positions:[[0,0,0],[1,1,0],[2,0,0]],
  faces:[{name:'F2:top'}],
  edges:[
    {name:'F2:a|F2:b',curve:{type:'line'},path:[0,2],bounds:{between:[1,2]}},
    {name:'F2:a|F3:side',curve:{type:'circle'},path:[0,1,2],bounds:{between:[1,3]}},
    {name:'F2:seam',curve:{type:'line'},path:[0,1],bounds:{between:[1,1]}},
  ]
};

test('face editing preserves the native reference and signed distance',()=>{
  assert.deepEqual(selectedFeature(mesh,'offset_face',0,-1),{kind:'offset_face',face:'F2:top',distance:-1});
  for(const v of [NaN,Infinity,0,-.001,1001])assert.equal(selectedFeature(mesh,'offset_face',0,v),undefined);
  assert.equal(selectedFeature({...mesh,faces:[...mesh.faces,...mesh.faces]},'offset_face',0,1),undefined);
});

test('edge picks preserve the exact line midpoint or curve vertex and exclude seams',()=>{
  assert.deepEqual(selectedFeature(mesh,'fillet',0,1),{kind:'fillet',edges:[[1,0,0]],targets:['F2:a|F2:b'],radius:1});
  assert.deepEqual(selectedFeature(mesh,'chamfer',1,.1),{kind:'chamfer',edges:[[1,1,0]],targets:['F2:a|F3:side'],distance:.1});
  for(const i of [-1,2,3])assert.equal(selectedFeature(mesh,'fillet',i,1),undefined);
  assert.equal(selectedFeature(mesh,'fillet',0,-1),undefined);
  assert.equal(selectedFeature({...mesh,edges:[...mesh.edges,...mesh.edges]},'fillet',0,1),undefined);
});

test('the feature tree protects both mate datums and only removes the last feature',()=>{
  const p={parts:[
    {name:'Base',at:[3,4,5],features:[{kind:'box'},{kind:'cylinder'}],material:'Aluminum'},
    {name:'Pin',parent:'Base',mate:{axes:[2,2],plane:'top',angle:45,distance:1},features:[{kind:'box'},{kind:'cylinder'}]}
  ]};
  for(const i of [0,1]){
    assert.equal(removable(p,i,0),false);
    assert.equal(removable(p,i,1),false);
  }
  p.parts[1].features.push({kind:'fillet'});
  assert.ok(removable(p,1,2));
  assert.equal(removable(p,1,1),false);
  assert.deepEqual(topologyPlan(p.parts[1]),{parts:[{name:'Pin',at:[0,0,0],features:p.parts[1].features}]});
  assert.deepEqual(solidPlan(JSON.stringify(p)),p);
  p.parts[0].material={};
  assert.equal(solidPlan(JSON.stringify(p)),undefined);
});
