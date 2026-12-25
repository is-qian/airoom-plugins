import assert from 'node:assert/strict';
import test from 'node:test';
import * as THREE from 'three';
import {views,look,frame,projectedSize,cubeFaces} from '../src/views.ts';
import {datum,measureFaces} from '../src/topology.ts';
import {compareBuilds,compareEvidence,recordBuild} from '../src/buildHistory.ts';

const home=new THREE.Vector3(1,-2,3).setLength(200);
const dims=new THREE.Vector3(80,50,14);

test('six orthographic cameras and the orientation cube agree on axes and handedness',()=>{
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,.01,1000);
  const spans=[[80,14],[50,14],[80,50]];
  for(const [i,v] of views.entries()){
    look(camera,i,home);
    assert.ok(camera.getWorldDirection(new THREE.Vector3()).negate().distanceTo(new THREE.Vector3(...v.normal))<1e-10);
    assert.deepEqual(projectedSize(camera,dims).map(Math.round),spans[i%3]);
    assert.deepEqual(cubeFaces(camera).flatMap((f,j)=>f?[j]:[]),[i]);
    const up=new THREE.Vector3(0,1,0).applyQuaternion(camera.quaternion);
    assert.ok((v.normal[2]?up.y*v.normal[2]:up.z)>.99999);
  }
  look(camera,-1,home);
  assert.deepEqual(cubeFaces(camera).flatMap((f,j)=>f?[j]:[]),[0,1,2]);
});

test('portrait and landscape viewports contain all corners, including spread along Z',()=>{
  const camera=new THREE.OrthographicCamera(-1,1,1,-1,.01,1000);
  for(const aspect of [.35,1,3])for(const i of [-1,0,1,2,3,4,5]){
    look(camera,i,home);
    frame(camera,projectedSize(camera,dims),aspect,80);
    for(const x of [-40,40])for(const y of [-25,25])for(const z of [-47,47]){
      const p=new THREE.Vector3(x,y,z).project(camera);
      assert.ok(Math.max(Math.abs(p.x),Math.abs(p.y),Math.abs(p.z))<1);
    }
  }
});

const plane=(point,normal)=>({type:'plane',point,normal});
const axis=(origin,axis,radius=2)=>({type:'cylinder',origin,axis,radius});
const a=plane([0,0,4],[0,0,-2]);
const b=axis([3,4,10],[0,0,2]);

test('opposite plane normals give unsigned separation without tangential offsets',()=>{
  assert.deepEqual(measureFaces(a,plane([50,3,-1],[0,0,1])),{kind:'plane',angle:0,parallel:true,gap:5});
  assert.equal(measureFaces(a,plane([0,0,0],[0,0,3])).gap,4);
  const tilted=measureFaces(a,plane([0,0,0],[1,0,1]));
  assert.equal(tilted.angle,45);
  assert.equal(tilted.gap,undefined);
  assert.equal(measureFaces(a,plane([0,0,0],[0,1,0])).angle,90);
  assert.equal(measureFaces(a,plane([0,0,0],[0,.000001,1])).parallel,false);
});

test('a cylinder reports diameter and perpendicular distance between parallel axes',()=>{
  assert.equal(datum(b).diameter,4);
  assert.equal(measureFaces(b,axis([0,0,30],[0,0,-1])).gap,5);
  assert.equal(measureFaces(b,axis([3,4,-2],[0,0,1])).gap,0);
  assert.equal(measureFaces(b,axis([3,0,0],[1,0,0])).gap,undefined);
  assert.equal(measureFaces(b,a),undefined);
});

test('malformed native surfaces and unavailable geometry never give a nominal reading',()=>{
  for(const invalid of [null,{},plane([0,0,0],[0,0,0]),axis([3,2,1],[1,0,0],0),
    {...b,axis:[NaN,1,0]},{...b,radius:Infinity},{...b,radius:'2'},{...b,type:'cone'},{...a,point:[0,1]}]){
    assert.equal(datum(invalid),undefined);
    assert.equal(measureFaces(invalid,b),undefined);
  }
});

const part={name:'Tray',volume:20,bounds:[0,0,0,10,4,2],pose:[[1,0,0,0],[0,1,0,0],[0,0,1,0]]};
test('history is bounded, isolates board revisions, drops proposals and retains unmodified formulas',()=>{
  let h=[];
  const report={parts:[part],checks:[],meshes:['mesh'],proposal:'preview',views:{},status:'clear'};
  const plan={parameters:{Length:'0'},parts:[]};
  for(let i=1;i<=5;i++){
    plan.parameters.Length=String(i);
    h=recordBuild(h,'a',plan,report);
  }
  assert.equal(h.length,4);
  assert.equal(JSON.parse(h[3].source).parameters.Length,'2');
  assert.ok(!('proposal' in h[0])&&!('views' in h[0]));
  h=recordBuild(h,'a',plan,{...report,status:'blocked'});
  assert.deepEqual(h.map(b=>b.id),[6,4,3,2]);
  assert.ok(h[0].blocked);
  assert.equal(recordBuild(h,'b',plan,report).length,1);
});

test('build comparison matches names, reporting moved, removed and added components',()=>{
  const moved={...part,bounds:[1,2,3,5,14,5],volume:25,pose:[[0,-1,0,5],[1,0,0,2],[0,0,1,3]]};
  const rows=compareBuilds({parts:[part,{...part,name:'Old'}]},{parts:[{...part,name:'New'},moved]});
  assert.deepEqual(rows,[
    {name:'Tray',volume:5,change:'paired',size:[-6,8,0],shift:[5,2,3],turn:90},
    {name:'Old',volume:-20,change:'removed'},{name:'New',volume:20,change:'added'}
  ]);
  assert.equal(compareBuilds({parts:[moved]},{parts:[moved]})[0].turn,0);
});

test('spreading along Z preserves the top view scale',()=>{
  const camera=new THREE.OrthographicCamera();
  for(const i of [2,5]){
    look(camera,i,home);
    const span=projectedSize(camera,dims);
    frame(camera,span,1,0);
    const height=camera.top;
    frame(camera,span,1,200);
    assert.equal(camera.top,height);
  }
});

test('changes track solved values and static checks even when names reorder or limits alone change',()=>{
  const pair={pair:['Pin','Tray'],minimum:.1,gap:.2,overlap:0,status:'clear'};
  const other={...pair,pair:['Tray','Lid']};
  const build=(values,checks,massG)=>recordBuild([],'tray',{parts:[]},{
    parts:[part],status:'clear',parameters:{values},checks,massProperties:{massG}
  })[0];
  const old=build({L:80,W:30,A:0},[pair,other],4);
  const reversed={...pair,pair:['Tray','Pin']};
  const same=build({W:30,L:80,A:0},[other,reversed],4);
  assert.deepEqual(compareEvidence(old,same),{checks:[],values:[]});
  const changed={...reversed,minimum:.25,status:'gap'};
  const next=build({L:90,W:30,B:0},[changed]);
  assert.equal(next.massG,undefined);
  const {values,checks}=compareEvidence(old,next);
  assert.deepEqual(values,[{name:'L',from:80,to:90},{name:'A',from:0,to:undefined},{name:'B',from:undefined,to:0}]);
  assert.deepEqual(checks.map(c=>[c.from,c.to]),[[pair,changed],[other,undefined]]);
  assert.equal(compareEvidence(next,old).checks[1].from,undefined);
});
