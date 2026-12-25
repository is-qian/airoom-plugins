import assert from 'node:assert/strict';
import test from 'node:test';
import {dimensionsOf,withFormulas} from '../src/parameters.ts';
import {solidPlan,newSketch} from '../src/solid.ts';
import {moveFeature,suppressionBlock,topologyPlan} from '../src/topology.ts';

function fixture(){
  const p=newSketch('extrude');
  const f=p.parts[0].features;
  f.push({kind:'cylinder',at:[10,0,0],diameter:4,height:6,formulas:{height:'Height + 2'}},
    {kind:'cylinder',at:[20,0,0],diameter:4,height:6});
  p.parts.push({name:'Pin',parent:'Part1',features:structuredClone(f),mate:{axes:[2,3],plane:'bottom',distance:0,angle:0}});
  p.parameters={Height:'4'};
  return p;
}

test('moves preserve binding ownership and remap both sides of a mate',()=>{
  const p=fixture();
  const a=moveFeature(p,0,1,2);
  const b=moveFeature(a,1,1,2);
  assert.deepEqual(p.parts[1].mate.axes,[2,3]);
  assert.deepEqual(a.parts[1].mate.axes,[3,3]);
  assert.deepEqual(b.parts[1].mate.axes,[3,2]);
  assert.equal(b.parts[0].features[2].formulas.height,'Height + 2');
  assert.equal(suppressionBlock(b,0,2),'mate');
  assert.equal(suppressionBlock(b,1,1),'mate');
  assert.equal(suppressionBlock(b,0,0),'base');
  assert.equal(suppressionBlock(b,0,1),undefined);
  assert.deepEqual(topologyPlan(b.parts[0],b.parameters).parameters,p.parameters);
});

test('changing earlier history cannot silently retarget face and edge picks',()=>{
  for(const kind of ['fillet','chamfer','offset_face']){
    const p=fixture();
    const fs=p.parts[0].features;
    fs.push({kind});
    for(const move of [[1,2],[2,3],[3,1],[0,2],[1,9],[-1,2]])assert.equal(moveFeature(p,0,...move),undefined);
    assert.equal(suppressionBlock(p,0,2),'downstream');
    fs[3].suppressed=true;
    assert.equal(suppressionBlock(p,0,2),undefined);
    fs[2].suppressed=true;
    assert.equal(suppressionBlock(p,0,3),'upstream');
  }
});

test('parameter drafts clone the source, allow sketch, case and pose links and preserve the numeric value on unlink',()=>{
  const p=fixture();
  p.enclosure={wall:2,timeline:false};
  const fields=dimensionsOf(p);
  assert.equal(fields.some(s=>s.key==='timeline'),false);
  const rows=[['Width','48'],['Height','5']];
  const out=withFormulas(p,rows,{'0.0/points.1.0':'Width','0/at.2':'PCB_T','shell/wall':'Height / 2'});
  assert.equal(out.parts[0].features[0].formulas['points.1.0'],'Width');
  assert.equal(out.parts[0].formulas['at.2'],'PCB_T');
  assert.equal(out.enclosure.formulas.wall,'Height / 2');
  assert.equal(out.parts[0].features[1].formulas,undefined);
  assert.equal(out.parts[0].features[1].height,6);
  assert.ok(p.parts[0].features[1].formulas);
  assert.deepEqual(solidPlan(JSON.stringify(out)),out);
  assert.equal(withFormulas(p,[...rows,rows[0]],{}),undefined);
  assert.equal(withFormulas(p,[['bad name','1']],{}),undefined);
});

test('invalid expression maps and suppression flags never enter the controls',()=>{
  const p=fixture();
  for(const bad of [{parameters:null},{parameters:['1']},{parameters:{A:2}},{enclosure:{formulas:{wall:false}}}])
    assert.equal(solidPlan(JSON.stringify({...p,...bad})),undefined);
  for(const bad of [{suppressed:1},{formulas:{height:[]}}]){
    p.parts[0].features[1]= {kind:'box',...bad};
    assert.equal(solidPlan(JSON.stringify(p)),undefined);
  }
});

test('pattern seeds follow edits and cannot cross or outlive their source',()=>{
  const plan=fixture();
  const fs=plan.parts[0].features;
  fs.push({kind:'grid',seed:3,columns:3,rows:4,pitch_x:8,pitch_y:6});
  assert.equal(suppressionBlock(plan,0,2),'pattern');
  assert.equal(moveFeature(plan,0,3,2),undefined);
  const moved=moveFeature(plan,0,2,1);
  assert.equal(moved.parts[0].features[3].seed,2);
  assert.equal(fs[3].seed,3);
  fs[3].suppressed=true;
  assert.equal(suppressionBlock(plan,0,2),undefined);
  fs[2].suppressed=true;
  assert.equal(suppressionBlock(plan,0,3),'seed');
  const keys=dimensionsOf(plan).filter(s=>s.id.startsWith('0.3/')).map(s=>s.key);
  assert.deepEqual(keys,['columns','rows','pitch_x','pitch_y']);
});

test('shell needs a unique face, a positive thickness and uninterrupted input history',async()=>{
  const {selectedFeature}=await import('../src/topology.ts');
  const data={faces:[{name:'F1:+z'}]};
  const shell=selectedFeature(data,'shell',0,2);
  assert.deepEqual(shell,{kind:'shell',face:'F1:+z',thickness:2});
  assert.equal(selectedFeature(data,'shell',0,-2),undefined);
  data.faces.push(data.faces[0]);
  assert.equal(selectedFeature(data,'shell',0,2),undefined);
  const plan=fixture();
  plan.parts[0].features.push(shell);
  assert.equal(suppressionBlock(plan,0,2),'downstream');
  assert.equal(moveFeature(plan,0,1,2),undefined);
  assert.ok(dimensionsOf(plan).some(s=>s.key==='thickness'));
});
