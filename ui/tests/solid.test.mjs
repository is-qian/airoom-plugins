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

import {addFastener} from '../src/solid.ts';

test('hardware uses distinct names, parent order and fixed standoff dimensions',()=>{
  const p=addFastener(undefined,'socket_head_cap_screw','M3',8);
  const q=addFastener(p,'socket_head_cap_screw','M3',12,'Screw1');
  assert.deepEqual(q.parts.map(v=>v.name),['Screw1','Screw2']);
  assert.equal(p.parts.length,1);
  assert.equal(q.parts[1].parent,'Screw1');
  const post=addFastener(q,'brass_standoff','M6',20);
  assert.deepEqual(post.parts[2].features[0],{kind:'fastener',family:'brass_standoff',size:'M3',length:10});
  assert.equal(addFastener(p,'washer','M3',8,'Missing'),undefined);
  assert.equal(addFastener(p,'socket_head_cap_screw','M3',7),undefined);
  assert.equal(addFastener({parts:Array(8).fill(p.parts[0])},'hex_nut','M3',8),undefined);
});

test('fit input requires paired limits, axes and source, preserves drawing request',()=>{
  const p=newSketch('extrude');
  const fit={bore:[3.4,3.5],shaft:[2.95,3],required:[0.4,0.55],source:'example'};
  const mate={axes:[1,1],plane:'above',distance:0,angle:0,fit};
  p.drawings=true;
  p.parts.push({name:'Screw',parent:'Part1',features:[],mate});
  assert.deepEqual(solidPlan(JSON.stringify(p)),p);
  for(const bad of [null,{}, {...fit,shaft:[3]}, {...fit,bore:[0,null]}, {...fit,source:42}]){
    p.parts[1].mate={...mate,fit:bad};
    assert.equal(solidPlan(JSON.stringify(p)),undefined);
  }
  p.parts[1].mate={...mate,axes:undefined};
  assert.equal(solidPlan(JSON.stringify(p)),undefined);
});

test('process inputs must include numeric limits',()=>{
  const plan=newSketch('extrude');
  for(const process of [{kind:'print',angle:45},{kind:'sheet',thickness:4},{kind:'cnc',wall:1,radius:2,ratio:4}]){
    plan.parts[0].process=process;
    assert.deepEqual(solidPlan(JSON.stringify(plan)),plan);
  }
  for(const process of [null,{}, {kind:'print',angle:'90'}, {kind:'sheet'}, {kind:'cnc',wall:2}]){
    plan.parts[0].process=process;
    assert.equal(solidPlan(JSON.stringify(plan)),undefined);
  }
});

import {corners,edgeAngle,setCorner} from '../src/solid.ts';
test('tangent corners trim both incident edges and follow vertex edits',()=>{
  const f=setCorner(rectangle(),0,'radius',4);
  assert.deepEqual(corners(f)[0],{start:[0,4],end:[4,0],ccw:true,trim:4,radius:4});
  assert.equal(setCorner(f,3,'radius',14),undefined);
  assert.equal(setCorner(f,1,'radius',-1),undefined);
  assert.equal(movePoint(f,3,[0,3]),undefined);
  assert.equal(editVertex(f,0,false),undefined);
  assert.deepEqual(setCorner(f,0,'radius').dimensions,[]);
  assert.deepEqual(rectangle().points[0],[0,0]);
});

test('angled edges keep length, respect locks and propagate on drag',()=>{
  const f=setCorner(rectangle(),0,'angle',22.5);
  assert.ok(Math.abs(edgeAngle(f,0)-22.5)<1e-8);
  assert.ok(Math.abs(Math.hypot(...f.points[1])-32)<1e-8);
  const g=movePoint(f,0,[1,2]);
  assert.ok(Math.abs(edgeAngle(g,0)-22.5)<1e-8);
  assert.equal(setDimension(g,0,'dy',0),undefined);
  assert.equal(setCorner(setDimension(rectangle(),0,'dy',0),0,'angle',45),undefined);
  assert.equal(setCorner(f,0,'angle',361),undefined);
  assert.deepEqual(setCorner(f,0,'angle').dimensions,[]);
});

test('motion vectors and tilt are validated before rendering controls',()=>{
  const p=newSketch('extrude');
  const m={part:'Part1',axis:[0,-1,0],pivot:[1,2,3],travel:[0,0,0],angle:90,steps:12};
  p.parts[0].tilt=[45,30];
  const parse=motion=>solidPlan(JSON.stringify({...p,motion}));
  assert.deepEqual(parse(m).motion,m);
  for(const bad of [null,{}, {...m,pivot:[1,2]}, {...m,axis:null}, {...m,travel:[0,'0',0]}, {...m,steps:2.5}]){
    assert.equal(parse(bad),undefined);
  }
  p.parts[0].tilt=[90];
  assert.equal(parse(m),undefined);
});

import {progress,worstFrame,solidRequest} from '../src/solid.ts';

test('adaptive controls preserve signed limits and reject malformed joints and unlinked shells',()=>{
  const p=newSketch('extrude');
  const m={part:'Part1',axis:[0,1,0],pivot:[1,2,3],travel:[0,-5,0],angle:0,steps:2,adaptive:true,
    joint:{kind:'slider',limits:[-5,0]}};
  const parse=motion=>solidPlan(JSON.stringify({...p,motion}));
  assert.deepEqual(parse(m).motion,m);
  for(const joint of [null,{}, {kind:'slider',limits:[-5]}, {kind:'hinge',limits:[0,'90']}, {kind:'bad',limits:[0,1]}])
    assert.equal(parse({...m,joint}),undefined);
  assert.equal(parse({...m,adaptive:1}),undefined);
  const text=JSON.stringify({...p,enclosure:{wall:2}});
  assert.equal(solidRequest(text,false,''),undefined);
  assert.equal(solidRequest(text,true,'pcb','rev').plan.enclosure.wall,2);
});

test('motion playback uses normalized adaptive time and keeps legacy spacing',()=>{
  const m={spec:{steps:2},frames:[{step:0,t:0,gap:1,minimum:0,overlap:0},
    {step:1,t:.125,gap:0,minimum:1,overlap:0},{step:2,t:.25,gap:0,minimum:1,overlap:2},
    {step:3,t:.5,gap:0,minimum:1,overlap:1},{step:4,t:1,gap:1,minimum:1,overlap:0}]};
  assert.equal(worstFrame(m),2);
  assert.equal(progress(m,2),.25);
  assert.equal(progress(m,4),1);
  assert.equal(progress({spec:m.spec,frames:[{step:0},{step:1}]},1),.5);
});

import {motionPose} from '../src/solid.ts';

test('drive controls validate vectors, limits, tooth pairs and extraction steps',()=>{
  const plan=newSketch('extrude');
  const gear={kind:'gear',part:'Output',pivot:[10,0,0],teeth:[12,24],limits:[-45,0]};
  const crank={kind:'crank',rod:'Rod',slider:'Slide',direction:[1,0,0],radius:10,length:30,limits:[-20,0]};
  const m={part:'Part1',axis:[0,0,1],pivot:[0,0,0],travel:[0,0,0],angle:90,steps:2,
    joint:{kind:'hinge',limits:[0,90]}};
  const parse=(drives,removal)=>solidPlan(JSON.stringify({...plan,motion:{...m,drives},removal}));
  assert.deepEqual(parse([gear,crank]).motion.drives,[gear,crank]);
  for(const bad of [null,{},[null],[{...gear,teeth:[0.5,1]}],[{...gear,limits:[]}],
    [{...crank,direction:[1,0]}],[{...crank,radius:'one'}]])assert.equal(parse(bad),undefined);
  const removal=[{part:'Output',direction:'-Z'}];
  assert.deepEqual(parse([gear],removal).removal,removal);
  for(const bad of [null,{},[null],[{part:'Output',direction:'Z'}],[{direction:'+Y'}]])
    assert.equal(parse([],bad),undefined);
});

test('playback uses checked poses of independent subtrees without scaling outputs twice',()=>{
  const m={spec:{part:'Arm',pivot:[0,0,0],travel:[8,0,0],steps:2},
    moving:['Arm','Rod','Child'],groups:[{part:'Arm',members:['Arm']},{part:'Rod',pivot:[10,0,0],members:['Rod','Child']}],
    frames:[{angle:45,t:.25,outputs:[{part:'Rod',angle:-22.5,travel:[1,2,3]}]}]};
  assert.deepEqual(motionPose(m,0,'Arm'),{pivot:[0,0,0],angle:45,travel:[2,0,0]});
  assert.deepEqual(motionPose(m,0,'Child'),{pivot:[10,0,0],angle:-22.5,travel:[1,2,3]});
  assert.equal(motionPose(m,0,'Base'),undefined);
  m.frames[0].outputs=[];
  assert.equal(motionPose(m,0,'Rod'),undefined);
  delete m.groups;
  assert.deepEqual(motionPose(m,0,'Child'),motionPose(m,0,'Arm'));
});
