import test from 'node:test';
import assert from 'node:assert/strict';
import {addSearch,names} from '../src/boardOptimization.ts';

test('search keeps netlist, widths and all existing limits',()=>{
  const p={board:[{route:['/TX','/RX'],width:0.22,atomic:true}],constraints:{fixed:['U1'],minWidth:{'/TX':0.22}},expect:{'/TX':['U1.1']}};
  assert.deepEqual(addSearch(JSON.stringify(p),'1.5',true),{...p,search:{viaCostMm:1.5}});
  for(const cost of ['','-1','bad','1001'])assert.throws(()=>addSearch(JSON.stringify(p),cost,false));
});

test('search requires a compatible operation and preserves scoped names',()=>{
  assert.deepEqual(names('/Control/SWCLK， AIN2, /SWDIO'),['/Control/SWCLK','AIN2','/SWDIO']);
  for(const p of [{create:{},optimizeLocal:{}},{board:[{route:['A']}]},{routePair:{guide:[]}}])assert.throws(()=>addSearch(JSON.stringify(p),'2',true));
  assert.equal(addSearch('{"optimizeLocal":{"ref":"R2"}}','0',false).search.viaCostMm,0);
});
