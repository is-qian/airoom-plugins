import assert from 'node:assert/strict';
import test from 'node:test';
import {enclosureBlocks,enclosureIssue,linkPort,portCandidates,suggestPort,toggleMount} from '../src/enclosure.ts';

const usb={reference:'J1',footprint:'Connector_USB:USB_C_Horizontal',rect:[15,56.6,8.94,6.8]};
const header={reference:'J2',footprint:'Connector_PinHeader_Vertical',rect:[4,10,7.62,2.54]};
const board={parts:[header,usb],origin:[100,100],size:[80,60,1.6],holeRefs:['H2','H1',null]};
const plan={mounts:[],mountRefs:['H1'],openings:[[4,10,8.82,3.74],[12,11,5,4]]};

test('port candidates prioritize USB and exclude duplicate, unnamed and linked parts',()=>{
  const other={reference:'R1',footprint:'R'};
  const names=parts=>portCandidates({...board,parts},plan).map(p=>p.reference);
  assert.deepEqual(names([other,header,usb]),['J1','J2','R1']);
  assert.deepEqual(names([other,header,usb,usb,{...usb,reference:'J?'},{...usb,reference:''}]),['J2','R1']);
  assert.deepEqual(portCandidates(board,{...plan,ports:[{reference:'J1'}]}),[header]);
});

test('horizontal connectors follow nearest edges and vertical headers retain top access',()=>{
  for(const [x,y,face] of [[15,56.6,'south'],[3,22,'west'],[78,20,'east'],[31,3,'north']]){
    assert.equal(suggestPort(board,{...usb,rect:[x,y,8,6]}).face,face);
  }
  assert.equal(suggestPort(board,header).face,'top');
  assert.equal(suggestPort({...board,outline:[[0,0]]},usb).face,'top');
  assert.equal(suggestPort(board,{...header,back:true}).face,'west');
});

test('linking a port replaces only its matching suggested lid window',()=>{
  const port=suggestPort(board,header);
  const patch=linkPort(plan,header,port);
  assert.deepEqual(patch,{ports:[port],openings:[[12,11,5,4]]});
  assert.equal(plan.openings.length,2);
  assert.deepEqual(linkPort({...plan,openings:[[4,10,9,3.74]]},header,port).openings,[[4,10,9,3.74]]);
});

test('mount selection follows the named hole through renumbering and keeps anonymous holes numeric',()=>{
  assert.deepEqual(toggleMount(plan,board,1,false),{mounts:[],mountRefs:[]});
  assert.deepEqual(toggleMount(plan,board,2,true),{mounts:[3],mountRefs:['H1']});
  assert.deepEqual(toggleMount({mounts:[2,3]},board,1,true),{mounts:[3],mountRefs:['H1']});
  assert.deepEqual(toggleMount(plan,{holeRefs:['H1','H2']},0,false),{mounts:[],mountRefs:[]});
});

test('all side plug sweeps occupy their CAD positions in the shared enclosure preview',()=>{
  const shapes=[[10,-64,2],[-4,-10,3]].map(at=>({kind:'sweep',at,size:[2,3,4]}));
  const blocks=enclosureBlocks({plan,board,shapes},[]);
  assert.deepEqual(blocks.filter(b=>b.kind==='sweep'),shapes);
});

test('issue labels resolve the current mounting reference and retain the measured deficit',()=>{
  assert.equal(enclosureIssue('J1 · plug path near post #2',board,true),'J1 · 插头路径靠近支柱 H1 (#2)');
  assert.equal(enclosureIssue('J1 · plug too short by 0.500 mm to reach footprint',board,true),'J1 · 插头距器件包络还差 0.500 mm');
  assert.equal(enclosureIssue('#1 · lid post wall or window clearance',board,false),'H2 (#1) · lid post wall or window clearance');
});
