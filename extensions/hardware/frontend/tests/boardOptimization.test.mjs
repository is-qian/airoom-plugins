import test from 'node:test';
import assert from 'node:assert/strict';
import {firmwareInput,pinSnapshot,addSearch,names} from '../src/boardOptimization.ts';
import {reviewReference} from '../src/designReview.ts';

test('CubeMX snapshot keeps only device identity and pin signals or labels',()=>{
  const text='\uFEFFMcu.CPN=STM32G431RBT6\r\nMcu.Package=LQFP64\r\nProjectManager.ProjectName=Demo\r\nPA2.Signal=USART2_TX\r\nPA2.GPIO_Label=TX485\r\nPA13 (JTMS-SWDIO).Signal=SYS_JTMS-SWDIO';
  const fw=firmwareInput(' U1 ',text,'TX485 = USART2_TX\n/Bus/RX = USART2_RX',false);
  assert.equal(fw.ioc.split('\n').length,5);
  assert.ok(fw.ioc.includes('PA13 (JTMS-SWDIO).Signal'));
  assert.equal(fw.ref,'U1');
  assert.equal(fw.expected['/Bus/RX'],'USART2_RX');
  assert.equal(pinSnapshot('PA2.Mode=Alternate\nPA2.GPIO_PuPd=GPIO_PULLUP'),'');
  assert.equal(reviewReference(['CubeMX','error','ioc.signal','U1','14','PA2']),'U1');
});

test('duplicate net intent or missing .ioc signal cannot be submitted',()=>{
  for(const map of ['A=TX\nA=RX','A=TX=RX','A=','B'])assert.throws(()=>firmwareInput('U1','PA2.Signal=USART2_TX',map,true));
  assert.throws(()=>firmwareInput('U1','Mcu.Package=LQFP64','',false));
});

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
