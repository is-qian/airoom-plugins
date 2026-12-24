import assert from 'node:assert/strict';
import test from 'node:test';
import { inspectDesign, hardwareRole, maxDesignBytes } from '../src/hardware.ts';
import { exampleBoard } from '../src/hardwareExample.ts';

test('hardware templates stay separate from existing roles', () => {
  assert.ok(hardwareRole({ id: 'hw-pcb' }));
  assert.ok(!hardwareRole({ id: 'bmad-architect' }));
});

test('sample board exposes real positions, layers and pad networks', () => {
  const board = inspectDesign(exampleBoard);
  assert.equal(board.board, true);
  assert.equal(board.parts.length, 4);
  assert.deepEqual(board.parts.find(p => p.ref === 'R1'), {
    ref: 'R1', value: '1k', at: { x: 29, y: 8 }, footprint: 'R_0603',
    pads: ['1 → +3V3', '2 → LED_A'],
  });
  assert.deepEqual([...new Set(board.lines.map(line => line.layer))], ['Edge.Cuts', 'F.Cu', 'B.Cu']);
});

test('single sheet excludes library symbols and power flags and counts repeated sheets', () => {
  const sch = inspectDesign(String.raw`(kicad_sch
    (lib_symbols (symbol "unused" (property "Reference" "R")))
    (symbol (property "Reference" "#PWR01"))
    (symbol (property "Reference" "R1") (property "Value" "10k (1%) \"test\""))
    (sheet (property "Sheetfile" "a")) (sheet (property "Sheetfile" "a"))
    (wire (pts (xy 1 2) (xy 3 4))))`);
  assert.equal(sch.board, false);
  assert.equal(sch.parts.length, 1);
  assert.equal(sch.parts[0].value, '10k (1%) "test"');
  assert.equal(sch.sheets, 2);
  assert.deepEqual(sch.lines[0].to, { x: 3, y: 4 });
});

test('rejects malformed, truncated and oversized data without partial results', () => {
  for (const input of ['', '(pcb)', '(kicad_sch', '(kicad_pcb)(kicad_pcb)', '(kicad_sch (sheet "oops))',
    '('.repeat(100), ' '.repeat(maxDesignBytes + 1)]) {
    assert.throws(() => inspectDesign(input));
  }
});

test('hardware proposals are bounded and restricted to complete employee blocks', async () => {
  const { designProposals } = await import('../src/hardware.ts');
  const content = '\n```hardware-design\r\n{"name":"Board"}\r\n```\r\n';
  const agent = { id: 'a', sender_kind: 'agent', sender_name: 'Iris', content };
  const result = designProposals([agent, { ...agent, sender_kind: 'user' },
    { ...agent, id: 'b', content: content.replace('Board', 'Revision') },
    { ...agent, content: content.slice(0, -5) }, { ...agent, content: content.replace('Board', 'x'.repeat(70000)) }]);
  assert.deepEqual(result.map(p => JSON.parse(p.text).name), ['Revision', 'Board']);
});

import { hardwareTargets, matchProject, suggestedHardwareRole } from '../src/hardware.ts';
import { boardModel } from '../src/boardModel.ts';

test('native deliveries distinguish project stems and ignore archives, external and user links', () => {
  const content = '[PCB](RGB%204/Board.kicad_pcb) `RGB 4/Board.kicad_pro`\n原理图：Other.kicad_sch。\n'
    + 'a.kicad_pcb.zip [ZIP](Board.zip) [external](https://example.org/Board.kicad_pro) `../outside.kicad_sch`';
  const delivery = { sender_kind: 'agent', sender_name: 'Iris', content };
  assert.deepEqual(hardwareTargets(delivery).map(t => t.file), ['RGB 4/Board.kicad_pcb', 'Other.kicad_sch']);
  assert.deepEqual(hardwareTargets({ ...delivery, sender_kind: 'user' }), []);
  const projects = ['A/Board.kicad_pro', 'B/Board.kicad_sch', 'RGB 4/Board.kicad_pro'];
  assert.equal(matchProject(projects, 'RGB 4/Board.kicad_pcb'), projects[2]);
  assert.equal(matchProject(projects, 'Board.kicad_sch'), undefined);
  assert.equal(matchProject(projects.slice(0,1), 'Board.kicad_pcb'), projects[0]);
  assert.equal(matchProject(projects.slice(0,1), 'C/Board.kicad_pcb'), undefined);
});

test('revision and blueprint open the exact submitted content', () => {
  const sender = { sender_kind:'agent', sender_name:'Leo', id:'2' };
  const edit = { reference:'R1', before:'390', after:'470' };
  const data = { path:'a.kicad_pro', revision:'1'.repeat(64), edit };
  const target = hardwareTargets({...sender, content:'```hardware-revision\n'+JSON.stringify(data)+'\n```\n`a.kicad_pcb`'});
  assert.deepEqual(target,[{file:data.path,change:{revision:data.revision, edit}}]);
  assert.equal(hardwareTargets({...sender,content:'```hardware-design\n{}\n```'})[0].proposal.text,'{}');
});

test('an existing custom-named employee is matched using its bound hardware skill', () => {
  const iris = {id:'hw-schematic',role:'Schematic Engineer',skill_ids:['hardware-design','kicad-schematic']};
  assert.equal(suggestedHardwareRole([iris],'原理图工程师',['kicad-schematic']),iris);
  assert.equal(suggestedHardwareRole([iris],'Reviewer',['code-review']),undefined);
});

test('PCBA preview uses rotated pads, front and back surfaces, holes and DNP', () => {
  const model = boardModel(`(kicad_pcb (general(thickness 1.2))
    (gr_rect(start 1 2)(end 31 22)(layer "Edge.Cuts"))
    (footprint "Q" (at 15 10 90)(layer "B.Cu")(property "Reference" "U1")
      (pad "1" smd rect (at 2 0 90)(size 2 1)(layers "B.Cu")))
    (footprint "C" (at 10 8)(layer "F.Cu")(attr smd dnp)
      (pad "1" smd rect (at 0 0)(size 2 1)(layers "F.Cu")))
    (footprint "hole" (at 6 8)(pad "" np_thru_hole circle (at 0 0)(drill 2)(size 2 2)))
    (segment (start 10 5)(end 11 6)(layer "F.Cu")(width 0.3)))`);
  assert.deepEqual(model.blocks[0].size, [30,20,1.2]);
  assert.deepEqual(model.blocks[0].holes, [[6,-8,1]]);
  assert.equal(model.bodies,1);
  const pad = model.blocks.find(b => b.kind === 'pad');
  assert.deepEqual(pad.at, [14,-8.5,-0.06]);
  assert.equal(pad.rotation,Math.PI/2);
  assert.ok(model.blocks.find(b => b.kind === 'body').at[2]<0);
  assert.ok(model.blocks.some(b => b.kind === 'trace'));
  assert.throws(() => boardModel('(kicad_sch)'));
  assert.throws(() => boardModel('(kicad_pcb)'));
});

test('legacy delivery prompt upgrade keeps custom instructions and excludes reviewers', async () => {
  const { deliveryPrompt } = await import('../src/hardware.ts');
  const custom = '按公司规则。只读分析设计文件，遵循工具授权，检查料号。';
  const updated = deliveryPrompt('hw-schematic',custom);
  assert.match(updated,/^按公司规则。.*KiCad.*检查料号。$/);
  assert.equal(deliveryPrompt('hw-schematic',updated),updated);
  assert.equal(deliveryPrompt('hw-review',custom),custom);
  assert.equal(deliveryPrompt('hw-schematic','Read only.'),'Read only.');
});

test('Mia enclosure handoff binds a complete plan and revision to the workspace file', () => {
  const data = { path:'case/Board.kicad_pro', revision:'a'.repeat(64), plan:{wall:2,mounts:[1]} };
  const message = d => ({sender_kind:'agent',content:'```hardware-enclosure\n'+JSON.stringify(d)+'\n```'});
  const result = hardwareTargets({...message(data),content:message(data).content+'\n`case/Board.kicad_pcb`'});
  assert.deepEqual(result,[{file:data.path,enclosure:{revision:data.revision,plan:data.plan}}]);
  for (const invalid of [{revision:'a'}, {plan:[]}, {plan:null}, {path:'../Board.kicad_pcb'}]) {
    assert.deepEqual(hardwareTargets(message({...data,...invalid})),[]);
  }
  assert.deepEqual(hardwareTargets({...message(data),sender_kind:'user'}),[]);
});

test('assembly uses board-local coordinates, removes windows and preserves post bores', async () => {
  const { enclosureBlocks } = await import('../src/enclosure.ts');
  const blocks = enclosureBlocks({
    board:{origin:[120,80],size:[44,44,1.6],parts:[{reference:'D1',rect:[13,12,4,3],height:2,back:false}]},
    shapes:[
      {kind:'lid',at:[-2,-46,9],size:[48,48,2]},
      {kind:'lid',at:[11,-14,8],size:[4,4,4],cut:true},
      {kind:'tray',at:[-2,-46,-6],size:[48,48,15]},
      {kind:'tray',at:[0,-44,-4],size:[44,44,14],cut:true},
      {kind:'tray',at:[18,-0.1,0],size:[8,2.2,4],cut:true},
      {kind:'tray',at:[4,-4,-4],size:[5,5,4],bore:2},
    ],
  },[{kind:'pcb',at:[120,-124,0],size:[44,44,1.6],polygon:[[120,-80]],holes:[[124,-84,1.35]]}]);
  assert.deepEqual(blocks[0].holes,[[4,-4,1.35]]);
  assert.deepEqual(blocks[0].polygon,[[0,0]]);
  assert.deepEqual(blocks.find(b => b.kind==='led').at,[11,-13.5,1.6]);
  assert.deepEqual(blocks.find(b => b.kind==='tray' && b.holes).holes,[[4,-4,1]]);
  const tray = blocks.filter(b => b.kind==='tray' && !b.holes);
  assert.ok(Math.abs(tray.reduce((n,b) => n+b.size[0]*b.size[1]*b.size[2],0)-(48*48*15-44*44*13-8*2*4))<1e-6);
  assert.deepEqual(blocks.find(b => b.kind==='lid').windows,[[11,-14,4,4]]);
});

test('legacy Mia prompt can opt into the dedicated enclosure format', async () => {
  const {deliveryPrompt} = await import('../src/hardware.ts');
  const updated = deliveryPrompt('hw-mechanical','保留这句。提交 hardware-design 方案供用户审核。');
  assert.match(updated,/^保留这句。.*hardware-enclosure/);
  assert.equal(deliveryPrompt('hw-mechanical',updated),updated);
});

test('atomic change handoff rejects ambiguous and mixed batches',()=>{
 const a={reference:'R1',before:'1k',after:'2k'}, b={...a,reference:'R2'};
 const parse=(edits,edit)=>hardwareTargets({sender_kind:'agent',content:'```hardware-revision\n'+JSON.stringify({path:'T.kicad_pro',revision:'a'.repeat(64),edits,edit})+'\n```'});
 assert.deepEqual(parse([a,b])[0].change.edits,[a,b]);
 assert.deepEqual(parse([a,a]),[]);
 assert.deepEqual(parse([a],b),[]);
 assert.deepEqual(parse([]),[]);
});

test('rounded lid and through spacers match mounting coordinates', async()=>{
 const {enclosureBlocks}=await import('../src/enclosure.ts');
 const blocks=enclosureBlocks({board:{origin:[0,0],size:[40,30,1.6],parts:[]},shapes:[
 {kind:'lid',at:[-2,-32,9.6],size:[44,34,2],radius:1.5},
 {kind:'lid',at:[4,-4,1.6],size:[5,5,10],bore:2.7}
 ]},[]);
 assert.equal(blocks[0].size[2],8);
 assert.equal(blocks[1].polygon.length,52);
 assert.deepEqual(blocks[1].holes,[[4,-4,1.35]]);
});

test('review changes count unique ERC and DRC IDs and require coverage on both revisions', async () => {
  const { compareFindings } = await import('../src/hardware.ts');
  const checks = [['ERC','clear'],['DRC','findings']];
  const old = {checks,rows:[['DRC','warning','#abc012345678'],['DRC','warning','#abc012345678']]};
  const next = {checks,rows:[['DRC','new','#000000000001'],['Gerber','#000000000002']]};
  assert.deepEqual(compareFindings(old,next), {added:['DRC #000000000001'],absent:['DRC #abc012345678']});
  for (const status of ['failed','skipped','incomplete']) {
    const partial = {checks:[['ERC','clear'],['DRC',status]],rows:[]};
    assert.equal(compareFindings(old,partial),undefined);
    assert.equal(compareFindings(partial,next),undefined);
  }
});

test('orthogonal case preview respects a missing corner and retains clip geometry',async()=>{
  const {enclosureBlocks}=await import('../src/enclosure.ts');
  const polygon=[[0,0],[8,0],[8,4],[4,4],[4,8],[0,8]];
  const pieces=enclosureBlocks({board:{origin:[0,0],size:[8,8,1],parts:[]},shapes:[
    {kind:'tray',at:[0,0,0],size:[8,8,2],polygon},
    {kind:'lid',at:[0,0,4],size:[8,8,1],polygon},
    {kind:'lid',at:[-1,0,0],size:[1,1,5]}
  ]},[]);
  assert.equal(pieces.filter(p=>p.kind==='lid').length,2);
  assert.equal(pieces.filter(p=>p.kind==='tray').reduce((n,p)=>n+p.size[0]*p.size[1],0),48);
});

test('simulation template maps passives and leaves unknown models and sources unresolved',async()=>{
  const {simulationTemplate}=await import('../src/hardware.ts');
  const t=simulationTemplate([['component','J1','Header'],['component','C1','100n'],['component','R1','4.7k'],
    ['net','/GND','R1.2 · J1.2 · C1.2'],['net','VIN','R1.1 · J1.1 · C1.1']]);
  assert.deepEqual(t.models.R1,['R',['1','2'],4700]);
  assert.deepEqual(t.models.C1,['C',['1','2'],1e-7]);
  assert.equal(t.models.J1[0],'?');
  assert.equal(t.ground,'/GND');
  assert.equal(t.sources[0][1],'?');
});

test('native edit links bind a plan to the delivered baseline or a new project', () => {
  const parse = data => hardwareTargets({sender_kind:'agent',content:'```hardware-edit\n'+JSON.stringify(data)+'\n```'});
  const plan={schematic:[{set:'R1',value:'470'}]};
  const revision='a'.repeat(64);
  assert.deepEqual(parse({plan,revision,path:'main.kicad_pro'}),[{file:'main.kicad_pro',native:{revision,plan}}]);
  assert.deepEqual(parse({plan,path:'main.kicad_pro'}),[]);
  assert.deepEqual(parse({plan,path:'../main.kicad_pro',revision}),[]);
  assert.equal(parse({plan:{create:{name:'Test'}}})[0].native.plan.create.name,'Test');
});

test('archived plans never become executable native proposals', async () => {
  const { deliveryPrompt } = await import('../src/hardware.ts');
  const [old] = hardwareTargets({sender_kind:'agent',content:'```hardware-design\n{"name":"Archive"}\n```'});
  assert.equal(old.native, undefined);
  assert.equal(old.proposal.text, '{"name":"Archive"}');
  for(const [role,original] of [
    ['hw-mechanical','已有板外壳提交 hardware-enclosure，新建整板提交 hardware-design，等待用户审核。'],
    ['hw-schematic','保留原工程，授权后直接在新目录交付 KiCad 源文件，列出相对路径，不打包。遵循工具授权，'],
    ['hw-pcb','Preserve existing designs. When authorized, deliver native KiCad sources in a new directory with relative paths. No ZIP. Respect permissions']
  ]){
    const migrated=deliveryPrompt(role,original);
    assert.match(migrated,/hardware-edit/);
    assert.doesNotMatch(migrated,/hardware-design/);
    assert.equal(deliveryPrompt(role,migrated),migrated);
  }
});

test('native footprint transforms agree with classic KiCad layout and PCBA geometry',()=>{
  const board='(kicad_pcb (general (thickness 1.6)) (gr_rect(start 100 100)(end 145 130)(layer "Edge.Cuts")) (footprint "R" (layer "F.Cu") (transform (translate 127 115)(rotate 90)(scale 1 1)) (property "Reference" "R2")(pad "1" smd rect(at -0.9125 0 90)(size 1.025 1.4)(layers "F.Cu")(net "/Power/TEST_A"))))';
  const legacy=board.replace('(transform (translate 127 115)(rotate 90)(scale 1 1))','(at 127 115 90)');
  assert.deepEqual(inspectDesign(board).parts[0].at,{x:127,y:115});
  assert.equal(boardModel(board).bodies,1);
  assert.deepEqual(boardModel(board),boardModel(legacy));
  assert.throws(()=>boardModel(board.replace('scale 1 1','scale 1 2')));
});

test('guided layout targets an anchored pad and protects its position', async()=>{
  const {placementPlan}=await import('../src/hardware.ts');
  const plan=placementPlan('U1，J1 U1','C1.1','U1.4',2,true);
  assert.deepEqual(plan.constraints.fixed,['U1','J1']);
  assert.deepEqual(plan.board[0].place_board.near,[['C1.1','U1.4',2,1]]);
  assert.equal(plan.board[0].dry_run,true);
  assert.equal(placementPlan('U1','C1.1','U1.4',2,false).board[0].dry_run,false);
  for(const args of [['U1','U1.1','U1.2',1],['','C1.1','U1.1',1],['U1','C1','U1.1',2],['J1','C1.1','U1.1',1],['U1','C1.1','U1.1',0]])
    assert.equal(placementPlan(...args,true),undefined);
});

test('assembly review separates BOM and placement exclusions in both languages', async () => {
  const { assemblyGroups, assemblyLabel } = await import('../src/assembly.ts');
  const summary = { bomCount: 1, placementCount: 2, boardOnly: ['H1'], dnp: [],
    excludedFromBom: ['R2'], excludedFromPlacement: [] };
  assert.deepEqual(assemblyGroups(summary, true), [
    { label: '仅 PCB', refs: ['H1'] }, { label: '排除 BOM', refs: ['R2'] },
  ]);
  assert.equal(assemblyGroups(summary, false)[1].label, 'Excluded from BOM');
  assert.equal(assemblyLabel('excludedFromPlacement', false), 'Excluded from placement');
  assert.equal(assemblyLabel('dnp', true), '不装配');
});

test('differential plan retains exact net labels and validates geometry and limits', async () => {
  const { differentialPlan } = await import('../src/hardware.ts');
  const args = [' /USB/D+ ', '/USB/D-', 'F.Cu', '0.2', '.25', '0'];
  const plan = differentialPlan(...args);
  assert.deepEqual(plan.routePair, { nets: ['/USB/D+', '/USB/D-'], layer: 'F.Cu', width: 0.2, gap: 0.25 });
  assert.deepEqual(plan.constraints.matchGroups, [{ nets: plan.routePair.nets, maxDeltaMm: 0 }]);
  for (const [index, value] of [[0,' '], [1,'/USB/D+'], [2,'In1.Cu'], [3,'-1'], [4,'0'], [4,'Infinity'], [5,'']]) {
    assert.equal(differentialPlan(...args.map((a,i) => i===index ? value : a)), undefined);
  }
});

test('group tuning preserves exact names and rejects ambiguous directions and limits', async () => {
  const { tuningPlan } = await import('../src/hardware.ts');
  assert.deepEqual(tuningPlan(' /A,B 1，C', '', '2', 'B 1'),
    { tuneGroup: { nets: ['/A','B 1','C'], bends: 2, reverse: ['B 1'] } });
  assert.equal(tuningPlan('A,B','23.5','8','').tuneGroup.targetMm,23.5);
  for (const args of [['A,A','','2',''], ['A,B','','9',''], ['A,B','-1','2',''], ['A,B','','1','C'], ['A','','1','']]) {
    assert.equal(tuningPlan(...args),undefined);
  }
});

test('BGA escape keeps ball IDs and rejects invalid geometry or duplicate balls', async () => {
  const { escapePlan } = await import('../src/hardware.ts');
  const fields = [' U1 ', ' C5, H6，E3 F8', 'In1.Cu', '.16', '0.2', '.55', '0.3'];
  assert.deepEqual(escapePlan(...fields), {escapeBga: {ref:'U1', balls:['C5','H6','E3','F8'],
    layer:'In1.Cu',width:0.16,clearance:0.2,via:{size:0.55,drill:0.3}}});
  for (const [i,v] of [[0,' '],[1,'C5 C5'],[1,''],[1,Array.from({length:17},(_,i)=>'B'+i).join(',')],
    [2,'In0.Cu'],[3,'NaN'],[4,'0'],[5,'0.3'],[6,'-.3']]) {
    assert.equal(escapePlan(...fields.map((a,j)=>i===j?v:a)),undefined);
  }
});

test('pair obstacle search is optional and bounded by pitch and step count', async () => {
  const { differentialPlan } = await import('../src/hardware.ts');
  const plan = options => differentialPlan('P','N','F.Cu','.2','.25','.01',options);
  assert.equal(plan().routePair.detour,undefined);
  assert.deepEqual(plan(['.5','4','.3']).routePair.detour, {step:.5,maxOffset:4,clearance:.3});
  for (const v of [['.4','4','.3'],['.5','17','.3'],['.5','1','0'],['NaN','4','.3']]) {
    assert.equal(plan(v),undefined);
  }
});

test('local placement requires explicit nets and bounded search', async () => {
  const { localPlan } = await import('../src/hardware.ts');
  assert.deepEqual(localPlan('R2','/A，/B','4','.5','.25'),{optimizeLocal:{
    ref:'R2',nets:['/A','/B'],radius:4,step:.5,clearance:.25
  }});
  for (const v of ['', '/A*','/A,/A','/B?']) assert.equal(localPlan('R2',v,'4','.5','.25'),undefined);
  assert.equal(localPlan('R2','/A','4','.2','.25'),undefined);
});

test('layer search validates destination and via clearance budget', async () => {
  const { differentialPlan } = await import('../src/hardware.ts');
  const plan = via => differentialPlan('P','N','F.Cu','.2','.25','.01',['.5','1','.3'],via);
  assert.deepEqual(plan(['In1.Cu','.6','.3']).routePair.detour.via,{to:'In1.Cu',size:.6,drill:.3});
  for (const v of [['F.Cu','.6','.3'],['In1.Cu','.8','.3'],['In1.Cu','.2','.3']]) assert.equal(plan(v),undefined);
});

import { factoryMetrics, factoryPlan } from '../src/factory.ts';

test('process presets are explicit, and unmeasured minima stay distinct from zero', () => {
  assert.equal(factoryPlan(''), undefined);
  assert.deepEqual(factoryPlan('pcbway1oz'), {preset:'pcbway1oz'});
  const limits={trace:0.1,gap:0.1,drill:0.15,viaRing:0.15,pthRing:0.15};
  const observed={gap:0,'via ring':0.125,trace:0.1-1e-15};
  const rows=factoryMetrics({limits,observed},true);
  assert.deepEqual(rows.map(r=>r.failed),[false,true,false,true,false]);
  assert.deepEqual(rows.map(r=>r.actual),['0.1','0','—','0.125','—']);
});

test('batch placement preserves order, single-plan compatibility and disjoint net limits', async () => {
  const {localBatch, localPlan}=await import('../src/hardware.ts');
  const rows=Array.from({length:16},(_,i)=>['R'+i,'/P'+i+',/N'+i,'4','.5','.25']);
  assert.deepEqual(localBatch([rows[0]]),localPlan(...rows[0]));
  assert.equal(localBatch(rows).optimizeLocal[15].ref,'R15');
  assert.equal(localBatch([...rows,['R16','/extra','4','.5','.25']]),undefined);
  for (const [r,n] of [['R0','/extra'],['R2','/P0'],['R2','*']])
    assert.equal(localBatch([rows[0],[r,n,'4','.5','.25']]),undefined);
  rows[0][1]+=',/extra';
  assert.equal(localBatch(rows),undefined);
});

import {solidRequest} from '../src/solid.ts';

test('PCB-linked solid checks require a path and revision, standalone checks omit both',()=>{
  const plan={parts:[{name:'Pin',at:[0,0,2],features:[{kind:'revolve'}]}]};
  const text=JSON.stringify(plan);
  assert.deepEqual(solidRequest(text,false,'a','b'),{action:'solid',plan});
  assert.deepEqual(solidRequest(text,true,'a','b'),{action:'solid',plan,path:'a',revision:'b'});
  assert.equal(solidRequest(text,true,'a'),undefined);
  assert.equal(solidRequest(text,true,'','b'),undefined);
});

test('malformed solid plans do not reach the placement controls',()=>{
  for(const text of ['{','{}','null','{"parts":[null]}','{"parts":[{"name":"A","at":[1,2,3],"features":[null]}]}',
    '{"parts":[{"name":"A","at":[1,2],"features":[]}]}']){
    assert.equal(solidRequest(text,false,''),undefined);
  }
});
