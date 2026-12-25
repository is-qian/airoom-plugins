import assert from 'node:assert/strict';
import test from 'node:test';
import {screwBlocks,screwSelection,screwBlocked,enclosureIssue} from '../src/enclosure.ts';

const board={size:[40,30,1.6],parts:[],holeRefs:['H2','H1']};
const screw={length:4,diameter:2.5,headHeight:2,headDiameter:4.5,driverDiameter:4,reach:12,handleDiameter:18};
const screws=board.holeRefs.map((reference,i)=>({index:i+1,reference,hole:[5+30*i,4,2.7],grip:1.6,problems:[]}));
const review={plan:{screw,headroom:8},board,links:{screws}};

test('driver preview follows chosen mount and leaves all other screws seated',()=>{
  const blocks=screwBlocks(review,2);
  assert.equal(blocks.length,6);
  assert.ok(blocks.every(b=>b.installation==='open'&&b.polygon.length===48));
  assert.equal(blocks.filter(b=>b.kind==='screw').length,4);
  assert.deepEqual(blocks[0].at,[5,-4,-2.4]);
  assert.deepEqual(blocks.filter(b=>b.kind==='driver').map(b=>b.at),[[35,-4,3.6],[35,-4,15.6]]);
  assert.equal(screwSelection(review,10).index,1);
  assert.deepEqual(screwBlocks({plan:{}}),[]);
});

test('closed assembly uses the reported seat, not bare PCB thickness',()=>{
  const closed={...review,plan:{...review.plan,lidScrews:true,screw:{...screw,length:14}},
    links:{screws:[{...screws[0],grip:11.6}]}};
  const blocks=screwBlocks(closed);
  assert.ok(blocks.every(b=>b.installation==='closed'));
  assert.deepEqual(blocks[1].at,[5,-4,11.6]);
  assert.deepEqual(blocks[2].at,[5,-4,13.6]);
});

test('a STEP-only conflict selects and highlights just the affected hole',()=>{
  const failed={...review,interference:{conflicts:['screw#2/driver/pcba','screw#10/head/tray']}};
  assert.equal(screwSelection(failed).index,2);
  assert.equal(screwBlocked(failed,screws[0]),false);
  assert.deepEqual(screwBlocks(failed).map(b=>b.kind),['screw','screw','obstruction','obstruction','blockedTool','blockedTool']);
  assert.equal(screwBlocks(failed,1).filter(b=>b.kind==='driver').length,2);
  assert.ok(screwBlocked(review,{...screws[0],problems:['insufficient minimum penetration']}));
});

test('tool and screw conflicts identify the current hole in both languages',()=>{
  assert.equal(enclosureIssue('#1 · handle path near tray wall',board,true),'H2 (#1) · 手柄路径靠近 底壳侧壁');
  assert.equal(enclosureIssue('#2 · insufficient pilot bottom clearance',board,true),'H1 (#2) · 孔底余量不足');
  assert.equal(enclosureIssue('STEP collision: screw#2/driver/pcba',board,true),'STEP 干涉 · 螺钉 H1 (#2) / 刀杆 / pcba');
  assert.equal(enclosureIssue('#2 · driver path near J1',board,false),'H1 (#2) · driver path near J1');
});
