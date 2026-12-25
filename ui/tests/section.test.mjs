import assert from 'node:assert/strict';
import test from 'node:test';
import * as THREE from 'three';
import {sectionPlane,sectionLines,rulers} from '../src/section.ts';

test('clip planes use centered coordinates, flip without shifting and cut in local space',()=>{
  const box=new THREE.Box3(new THREE.Vector3(10,20,30),new THREE.Vector3(30,60,40));
  assert.equal(sectionPlane(box,{axis:-1}),undefined);
  const p=sectionPlane(box,{axis:0,percent:75,reverse:false});
  const q=sectionPlane(box,{axis:0,percent:75,reverse:true});
  const point=new THREE.Vector3(6,0,0);
  assert.equal(p.distanceToPoint(point),-1);
  assert.equal(q.distanceToPoint(point),1);
  const pos=new THREE.Float32BufferAttribute([0,0,0,2,0,0,0,2,0],3);
  const pose=new THREE.Matrix4().makeTranslation(4,0,0);
  assert.deepEqual([...sectionLines(pos,p,pose).array],[1,0,0,1,1,0]);
  assert.equal(sectionLines(pos,p,new THREE.Matrix4()).count,0);
  assert.equal(sectionLines(pos,p,new THREE.Matrix4().makeTranslation(3,0,0)).count,0);
});

test('measurement reports signed deltas and resets the segment on next point or scene change',()=>{
  const scene=new THREE.Scene();
  const g=rulers(scene);
  const a=new THREE.Vector3(2,0,1),b=new THREE.Vector3(-1,4,1);
  assert.equal(g.add(a),undefined);
  const delta=g.add(b);
  assert.equal(delta.length(),5);
  assert.deepEqual(delta.toArray(),[-3,4,0]);
  assert.equal(g.add(b),undefined);
  g.clear();
  assert.ok(scene.children.every(o=>!o.visible));
  assert.equal(g.add(a),undefined);
  g.dispose();
});

test('unverified members use the local cylinder midpoint and only mark their own part',async()=>{
  const {patternMarks}=await import('../src/section.ts');
  const rows=[{part:'Tray',diameter:4,centerZ:1,missing:[[20,10]]}];
  assert.equal(patternMarks(rows,'Pin').count,0);
  const marks=patternMarks(rows,'Tray');
  assert.equal(marks.count,68);
  assert.deepEqual([...marks.array.slice(0,3)],[22,10,1]);
});
