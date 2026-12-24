import assert from 'node:assert/strict';
import test from 'node:test';
import {newSketch,editVertex,movePoint,setDimension,solidPlan,profile} from '../src/solid.ts';

const rectangle=()=>newSketch('extrude').parts[0].features[0];

test('signed dimensions propagate only along constrained axes and preserve source',()=>{
  const f=rectangle();
  let g=setDimension(f,0,'dy',0);
  g=setDimension(g,1,'dx',0);
  g=setDimension(g,0,'dx',40);
  assert.deepEqual(g.points,[[0,0],[40,0],[40,18],[0,18]]);
  assert.deepEqual(movePoint(g,1,[41,2]).points,[[1,2],[41,2],[41,18],[0,18]]);
  assert.deepEqual(setDimension(g,0,'dx').dimensions,[{edge:2,dx:0},{edge:1,dy:0}]);
  assert.deepEqual(f,rectangle());
});

test('locked closing edge detects conflicts and moves the connected group',()=>{
  let f=rectangle();
  for(const [i,v] of [32,0,-32,0].entries())f=setDimension(f,i,'dx',v);
  assert.equal(setDimension(f,3,'dx',5),undefined);
  assert.deepEqual(movePoint(f,3,[5,15]).points,[[5,0],[37,0],[37,18],[5,15]]);
});

test('point insertion and deletion preserve dimension indices or reject changes',()=>{
  const f=setDimension(rectangle(),3,'dx',0);
  assert.equal(editVertex(f,3,true),undefined);
  assert.equal(editVertex(f,0,false),undefined);
  const g=editVertex(f,0,true);
  assert.deepEqual(g.points[1],[16,0]);
  assert.equal(g.dimensions[0].edge,5);
  assert.deepEqual(editVertex(g,1,false),f);
  assert.equal(editVertex(editVertex(rectangle(),1,false),1,false),undefined);
});

test('invalid sketch data and negative revolved radii are refused',()=>{
  const f=newSketch('revolve').parts[0].features[0];
  assert.ok(profile(f));
  assert.equal(movePoint(f,0,[-1,2]),undefined);
  assert.equal(setDimension(f,0,'dx',-1),undefined);
  for(const change of [{points:[null,null,null]},{dimensions:[null]},{dimensions:[{edge:6,dx:1}]}]){
    assert.equal(profile({...f,...change}),false);
  }
});

test('a mate replaces the fixed pose and requires a parent',()=>{
  const p=newSketch('extrude');
  const child={name:'Child',parent:'Part1',mate:{plane:'above',distance:1,angle:30},features:[]};
  p.parts.push(child);
  assert.deepEqual(solidPlan(JSON.stringify(p)),p);
  for(const change of [{parent:undefined},{at:[0,0,0]},{turn:0},{mate:null},{mate:{...child.mate,axes:2}}]){
    p.parts[1]={...child,...change};
    assert.equal(solidPlan(JSON.stringify(p)),undefined);
  }
});
