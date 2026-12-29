import {useEffect,useLayoutEffect,useMemo,useRef,useState} from 'react';
import * as THREE from 'three';
import {STLLoader} from 'three/examples/jsm/loaders/STLLoader.js';
import {views,viewports} from '../views';
import {ViewCube} from './ViewCube';

import {sectionPlane,sectionLines,rulers,patternMarks,type PatternCheck,type Cut} from '../section';
import {motionPose,type MotionReport} from '../solid';

type Part={name:string;pose:number[][];volume?:number};
type Props={system?:boolean;checks?:{status:string;pair:string[]}[];previous?:number;patterns?:PatternCheck[];massCenter?:number[];fixedMeshes?:{name:string;mesh:string}[];motion?:MotionReport;index:number;parts:Part[];meshes:string[];zh:boolean};
type Settings={layer:number;references:boolean;chosen:number;offset:number;frame:number;opaque:boolean;showCenter:boolean;cut:Cut;isolate:boolean;measure:boolean};
const tool='rounded px-2 py-1 border border-slate-700 cursor-pointer disabled:opacity-40 aria-pressed:border-teal-400 aria-pressed:text-teal-100';

const palette=[0x4f9cad,0xf1b764,0x98bb7a,0xaa99cc,0xc77882,0x78b8fc,0xcea37e,0x9dabbf,0x249765];

const origin=[[1,0,0,0],[0,1,0,0],[0,0,1,0]];
function centerMark(point:number[],center:THREE.Vector3){
  const icon=document.createElement('canvas');
  icon.width=icon.height=96;
  const ctx=icon.getContext('2d')!;
  ctx.translate(48,48);
  for(const [width,color] of [[13,'#111827'],[7,'#fbbf24']] as const){
    ctx.lineWidth=width;
    ctx.strokeStyle=color;
    ctx.beginPath();
    ctx.arc(0,0,26,0,Math.PI*2);
    ctx.moveTo(-42,0);ctx.lineTo(42,0);ctx.moveTo(0,-42);ctx.lineTo(0,42);
    ctx.stroke();
  }
  const map=new THREE.CanvasTexture(icon);
  map.colorSpace=THREE.SRGBColorSpace;
  const marker=new THREE.Sprite(new THREE.SpriteMaterial({map,sizeAttenuation:false,depthTest:false,depthWrite:false}));
  marker.position.fromArray(point).sub(center);
  marker.onBeforeRender=(_renderer,_scene,camera)=>{
    if(camera instanceof THREE.OrthographicCamera)marker.scale.setScalar((camera.top-camera.bottom)*.075/camera.zoom);
  };
  marker.renderOrder=10;
  return marker;
}

export function SolidViewer({system,checks,previous=0,patterns,massCenter,parts:pieces,meshes:stl,fixedMeshes,zh,motion,index}:Props) {
  const parts=useMemo<Part[]>(()=>fixedMeshes?[...pieces,...fixedMeshes.map(f=>({name:f.name,pose:origin}))]:pieces,[pieces,fixedMeshes]);
  const meshes=useMemo(()=>fixedMeshes?[...stl,...fixedMeshes.map(f=>f.mesh)]:stl,[stl,fixedMeshes]);
  const conflicts=useMemo(()=>new Set(checks?.filter(c=>c.status==='overlap'||c.status==='gap').flatMap(c=>c.pair)),[checks]);
  const shell=(i:number)=>i>=pieces.length && ['Tray','Lid'].includes(parts[i].name);
  const [layer,showLayer]=useState(0);
  const [references,showReferences]=useState(true);
  const color=(i:number)=>i>=pieces.length?(shell(i)?0x9aaecf:parts[i].name==='PCBA'?palette[8]:0xffad42):previous?(i<previous?0xffb247:0x3dd9cf):palette[i];
  const [opaque,solid]=useState(false);
  const host=useRef<HTMLDivElement>(null);
  const adjust=useRef<((options:Settings)=>void)|undefined>(undefined);
  const [quad,split]=useState(false);
  const layout=useRef<((quad:boolean)=>void)|undefined>(undefined);
  const orient=useRef<((view:number)=>void)|undefined>(undefined);
  const [cut,section]=useState<Cut>({axis:-1,percent:50,reverse:false});
  const [isolate,solo]=useState(false);
  const [measure,ruler]=useState(false);
  const [delta,reading]=useState<THREE.Vector3|null>();
  const [expanded,expand]=useState(false);
  const wrapper=useRef<HTMLDivElement>(null);
  const select=(i:number)=>{pick(i);if(i<0)solo(false)};
  useEffect(()=>{
    const el=wrapper.current;
    const fullscreen=()=>expand(!!el&&(el.getRootNode() as Document|ShadowRoot).fullscreenElement===el);
    const escape=(e:KeyboardEvent)=>{if(e.key==='Escape'&&!document.fullscreenElement)expand(false)};
    document.addEventListener('fullscreenchange',fullscreen);
    document.addEventListener('keydown',escape);
    return ()=>{document.removeEventListener('fullscreenchange',fullscreen);document.removeEventListener('keydown',escape)};
  },[]);
  async function enlarge(){
    if(expanded){
      if(document.fullscreenElement)await document.exitFullscreen();
      expand(false);
    }else{
      try{await wrapper.current!.requestFullscreen()}catch{expand(true)}
    }
  }
  const [failed,fail]=useState(false);
  const [selected,pick]=useState(-1);
  const [spread,explode]=useState(0);
  const missing=patterns?.some(row=>row.missing.length>0);
  const [mark,toggle]=useState(!missing);
  const initial=!measure&&!isolate&&cut.axis<0&&spread===0&&(!motion||index===0);
  useLayoutEffect(()=>{
    const el=host.current!;
    const scene=new THREE.Scene();
    const models:THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>[]=[];
    let marker:THREE.Sprite|undefined;
    let renderer:THREE.WebGLRenderer|undefined;
    let panes:ReturnType<typeof viewports>|undefined;
    const events=new AbortController();
    const gauge=rulers(scene);
    const rim=new THREE.LineBasicMaterial({color:0x5ef8e3});
    const contours:THREE.LineSegments[]=[];
    const alerts:THREE.LineSegments[]=[];
    const oldEdges:THREE.LineSegments[]=[];
    const amber=new THREE.LineBasicMaterial({color:0xffb247,transparent:true,opacity:.78,depthTest:false,depthWrite:false});
    const oldRim=new THREE.LineBasicMaterial({color:0xffb247,transparent:true,depthTest:false,depthWrite:false});
    const red=new THREE.LineBasicMaterial({color:0xff385c,transparent:true,depthTest:false,depthWrite:false});
    let clipped:THREE.Plane|undefined;
    let measuring=false;
    try{
      const loader=new STLLoader();
      for(const [i,src] of meshes.entries()){
        const geometry=loader.parse(Uint8Array.from(atob(src),c=>c.charCodeAt(0)).buffer);
        const model=new THREE.Mesh(geometry,new THREE.MeshStandardMaterial({color:color(i),roughness:.58}));
        if(i<previous){
          const wire=new THREE.LineSegments(new THREE.EdgesGeometry(geometry,24),amber);
          wire.renderOrder=3;
          oldEdges.push(wire);model.add(wire);
        }
        model.visible=!motion?.removed?.includes(parts[i].name);
        const outline=new THREE.LineSegments(new THREE.BufferGeometry(),i<previous?oldRim:rim);
        outline.visible=false;
        outline.renderOrder=4;
        model.add(outline);
        contours.push(outline);
        models.push(model);
        const pose=new THREE.Matrix4().fromArray([...parts[i].pose.flat(),0,0,0,1]).transpose();
        model.applyMatrix4(pose);
        if(model.visible)scene.add(model);
      }
      const box=new THREE.Box3();
      for(const m of models)if(m.visible)box.expandByObject(m);
      const base=models.map(m=>{m.updateMatrix();return m.matrix.clone()});
      const matrices=parts.map((part,i)=>{
        if(!motion?.moving.includes(part.name))return;
        const bounds=new THREE.Box3().setFromObject(models[i]);
        const axis=new THREE.Vector3(...motion.spec.axis).normalize();
        return motion.frames.map((_,j)=>{
          const position=motionPose(motion,j,part.name);
          if(!position)throw Error('Missing motion output');
          const {pivot,angle,travel}=position;
          const matrix=new THREE.Matrix4().makeTranslation(...pivot)
            .multiply(new THREE.Matrix4().makeRotationAxis(axis,angle*Math.PI/180))
            .multiply(new THREE.Matrix4().makeTranslation(-pivot[0],-pivot[1],-pivot[2]))
            .premultiply(new THREE.Matrix4().makeTranslation(...travel));
          box.union(bounds.clone().applyMatrix4(matrix));
          return matrix;
        });
      });
      // Attach annotations after framing so a stray feature cannot shrink the model.
      if(patterns)for(const [i,m] of models.entries()){
        const points=patternMarks(patterns,parts[i].name);
        if(!points.count)continue;
        const lines=new THREE.LineSegments(new THREE.BufferGeometry().setAttribute('position',points),red);
        lines.renderOrder=20;
        alerts.push(lines);m.add(lines);
      }
      const center=box.getCenter(new THREE.Vector3());
      if(massCenter){
        marker=centerMark(massCenter,center);
        scene.add(marker);
      }
      const size=box.getSize(new THREE.Vector3()).length();
      if(!(size>0&&Number.isFinite(size)))throw Error();
      const home=(motion?new THREE.Vector3(-.48,-1,.58):new THREE.Vector3(.65,-1,.9)).setLength(size*2);
      const light=new THREE.DirectionalLight(0xfff4e1,2.4);
      light.position.set(3,-4,7);
      scene.add(light,new THREE.HemisphereLight(0xe8f3ff,0x9fb8d7,1.9));
      renderer=new THREE.WebGLRenderer({antialias:true});
      renderer.localClippingEnabled=true;
      renderer.setPixelRatio(Math.min(devicePixelRatio,2));
      renderer.setClearColor(0x0b1322);
      const canvas=renderer.domElement;
      el.appendChild(canvas);
      panes=viewports(el,renderer,scene,box.getSize(new THREE.Vector3()),home,ray=>{
        if(previous)return;
        const hit=ray.intersectObjects(models.filter(m=>m.visible&&m.material.opacity>.2),false)
          .find(h=>!clipped||clipped.distanceToPoint(h.point)>=-1e-7);
        if(measuring){
          if(hit){reading(gauge.add(hit.point)??null);panes!.render()}
        }else select(models.findIndex(m=>m===hit?.object));
      },events.signal);
      layout.current=panes.layout;
      orient.current=panes.orient;
      const levels=parts.map((p,i)=>{
        if(!fixedMeshes)return i/Math.max(1,models.length-1)-.5;
        if(i<pieces.length)return (i+1)/(pieces.length+1)*.65;
        return p.name==='Tray' ? -.55 : p.name==='Lid' ? .7 : 0;
      });
      adjust.current=({layer,references,chosen,offset,frame,opaque,showCenter,cut,isolate,measure})=>{
        measuring=measure;
        el.style.cursor=measure?'crosshair':'grab';
        gauge.clear();reading(undefined);
        clipped=sectionPlane(box,cut);
        if(marker)marker.visible=showCenter;
        amber.clippingPlanes=clipped?[clipped]:null;
        for(const wire of oldEdges)wire.visible=layer===0;
        for(const lines of alerts)lines.visible=!measure&&!clipped;
        panes!.spread(2*Math.max(...levels.map(Math.abs))*size*.68*offset/100);
        models.forEach((m,i)=>{
          m.visible=!motion?.removed?.includes(parts[i].name)&&(!isolate||i===chosen);
          if(previous)m.visible=i>=pieces.length?references&&layer!==1:layer===0||layer===(i<previous?1:2);
          const pose=base[i].clone();
          const transform=matrices[i]?.[frame];
          if(transform)pose.premultiply(transform);
          pose.decompose(m.position,m.quaternion,m.scale);
          m.position.sub(center);
          m.position.z+=levels[i]*size*.68*offset/100;
          const contour=contours[i];
          contour.visible=!!clipped&&m.visible;
          m.material.clippingPlanes=clipped?[clipped]:null;
          const side=clipped?THREE.DoubleSide:THREE.FrontSide;
          if(m.material.side!==side){m.material.side=side;m.material.needsUpdate=true}
          if(clipped&&m.visible){
            m.updateMatrix();
            contour.geometry.dispose();
            contour.geometry=new THREE.BufferGeometry();
            contour.geometry.setAttribute('position',sectionLines(m.geometry.getAttribute('position'),clipped,m.matrix));
          }
          const sample=motion?.frames[frame];
          const failed=sample ? sample.violations && sample.pair.includes(parts[i].name)
            : !offset && conflicts.has(parts[i].name);
          const warning=parts[i].name.startsWith('Cable#')?0xff6826:0xe34b65;
          m.material.color.setHex(failed?warning:color(i));
          m.material.emissive.setHex(chosen===i?0x165654:failed?0x661017:0);
          const ghost=shell(i) && !opaque && chosen!==i;
          m.material.opacity=ghost ? .16 : chosen>=0&&chosen!==i ? .23 : 1;
          if(previous&&i<previous){
            m.material.opacity=layer?1:.22;
            m.material.depthTest=!!layer;
          }
          const transparent=m.material.opacity<1;
          if(m.material.transparent!==transparent){
            m.material.transparent=transparent;
            m.material.needsUpdate=true;
          }
          m.material.depthWrite=!m.material.transparent;
        });
        panes!.render();
      };
    }catch{fail(true)}
    return ()=>{
      layout.current=undefined;adjust.current=undefined;orient.current=undefined;
      gauge.dispose();rim.dispose();red.dispose();
      amber.dispose();oldRim.dispose();
      for(const line of [...alerts,...oldEdges])line.geometry.dispose();
      for(const line of contours)line.geometry.dispose();
      events.abort();panes?.dispose();
      for(const m of models){m.geometry.dispose();m.material.dispose()}
      marker?.material.map?.dispose();marker?.material.dispose();
      renderer?.dispose();renderer?.domElement.remove();
    };
  },[meshes,parts,motion,massCenter,patterns,previous,conflicts]);
  useLayoutEffect(()=>layout.current?.(quad),[quad,meshes,parts,motion,massCenter,patterns,previous,conflicts]);
  useLayoutEffect(()=>adjust.current?.({layer,references,chosen:selected,offset:spread,frame:index,opaque,showCenter:mark&&initial,cut,isolate,measure}),
    [previous,layer,references,selected,spread,meshes,parts,index,motion,opaque,massCenter,mark,initial,cut,isolate,measure,patterns,conflicts]);
  if(failed)return <p className="text-amber-300">{zh?'交互预览不可用，请切换至 STEP 快照。':'Interactive view unavailable. Switch to a STEP snapshot.'}</p>;
  return <div ref={wrapper} className={'space-y-2 text-xs '+(expanded?'fixed inset-0 overflow-auto bg-slate-900 p-4 text-slate-100 z-50':'')}>
    <div className="flex gap-1 items-center flex-wrap">
      <button className={tool} onClick={()=>void enlarge()}>{expanded?(zh?'退出全屏':'Exit fullscreen'):(zh?'全屏':'Fullscreen')}</button>
      <button className={tool} aria-pressed={quad} onClick={()=>split(!quad)}>{zh?'四视图':'Quad view'}</button>
      <button className={tool} onClick={()=>orient.current?.(-1)}>{zh?'复位':'Reset'}</button>
      {views.map((v,i)=><button className={tool} key={i} aria-label={zh?v.zh:v.en+' view'} onClick={()=>orient.current?.(i)}>{zh?v.zh:v.en}</button>)}
      {previous?(zh?['叠加','修改前','当前']:['Overlay','Before','Current']).map((label,i)=>
        <button key={label} className={tool} aria-pressed={layer===i} style={{color:['','#ffb247','#3dd9cf'][i]}} onClick={()=>showLayer(i)}>{label}</button>):<>
      <button className={tool} disabled={spread!==0} aria-pressed={measure} onClick={()=>ruler(!measure)}>{zh?'两点测量':'Measure'}</button>
      <button className={tool} disabled={selected<0} aria-pressed={isolate} onClick={()=>solo(!isolate)}>{zh?'隔离选件':'Isolate'}</button></>}
    </div>
    <div ref={host} className="relative w-full overflow-hidden rounded-lg" style={{height:expanded?'max(260px,calc(100vh - 275px))':quad?'clamp(340px,51vh,580px)':'clamp(256px,35vh,380px)'}}>
      <ViewCube zh={zh} quad={quad} orient={i=>orient.current?.(i)}/>
    </div>
    <div className="flex gap-1 items-center flex-wrap">
      <span>{zh?'剖切':'Section'}</span>
      {[zh?'关闭':'Off','X','Y','Z'].map((v,i)=><button key={i} className={tool} disabled={spread!==0&&i>0} aria-pressed={cut.axis===i-1} onClick={()=>section({...cut,axis:i-1})}>{v}</button>)}
      {cut.axis>=0&&<>
        <input className="min-w-16 flex-1 accent-teal-400" aria-label={zh?'剖切位置':'Section position'} type="range" min={0} max={100} value={cut.percent} onChange={e=>section({...cut,percent:+e.target.value})}/>
        <span>{cut.percent}%</span>
        <button className={tool} aria-pressed={cut.reverse} onClick={()=>section({...cut,reverse:!cut.reverse})}>{zh?'反向':'Flip'}</button>
      </>}
    </div>
    {!motion&&!spread&&conflicts.size>0&&<p className="text-rose-300">{zh?'红色和橙红色标出初始位置发生干涉或间隙不足的实体。':'Red and vermilion mark overlaps or insufficient clearance at the initial pose.'}</p>}
    {missing&&!measure&&cut.axis<0&&<p className="text-rose-300">{zh?'红圈标出未核实的圆柱面，按设计轴线中点投影。':'Red rings mark unverified walls at the midpoint of each planned axis.'}</p>}
    {measure&&<p className="text-amber-300 tabular-nums" role="status">{delta?
      (zh?'网格估算 ':'Mesh estimate ')+'≈ '+delta.length().toFixed(3)+' mm · ΔXYZ ('+delta.toArray().map(n=>n.toFixed(3)).join(', ')+') mm':
      delta===null?(zh?'点选第二个表面点':'Pick a second surface point'):(zh?'点选两个可见表面点。网格估算，不用于公差验收。':'Pick two visible surface points. Mesh estimate only, not for tolerances.')}</p>}
    {!previous&&<div className="flex items-center gap-2 flex-wrap">
      {parts.map((part,i)=>!motion?.removed?.includes(part.name)&&<button key={part.name} aria-pressed={selected===i} className="border border-slate-700 rounded px-2 py-1 cursor-pointer"
        style={{color:'#'+color(i).toString(16)}} onClick={()=>select(selected===i?-1:i)}>{part.name}</button>)}
      {parts[selected]?.volume!=null && <span>{parts[selected].volume.toFixed(2)} mm³</span>}
    </div>}
    {massCenter && <label className="flex gap-2 items-center text-amber-300">
      <input type="checkbox" checked={initial&&mark} disabled={!initial} onChange={e=>toggle(e.target.checked)}/>
      {system?(zh?'显示整机重心 · 仅完整初始位姿':'System center of mass · full initial assembly only'):zh?'显示机械件重心 · 仅完整初始位姿':'Mechanical center of mass · full initial assembly only'}
    </label>}
    {previous>0&&!!fixedMeshes?.length&&<label className="flex items-center gap-2">
      <input type="checkbox" checked={references&&layer!==1} disabled={layer===1} onChange={e=>showReferences(e.target.checked)}/>
      {zh?'显示当前版本的联查参照':'Show current build references'} · {fixedMeshes.map(m=>m.name).join(' / ')}
    </label>}
    {fixedMeshes?.some(m=>m.name==='Lid') && (!previous||references&&layer!==1) && <label className="flex items-center gap-2">
      <input type="checkbox" checked={opaque} onChange={e=>solid(e.target.checked)}/>{zh?'不透明外壳':'Opaque case'}
    </label>}
    {!previous && !motion && parts.length>1 && <label className="flex items-center gap-2">{zh?'爆炸图':'Explode'}
      <input className="flex-1 accent-teal-400 min-w-0" type="range" min="0" max="100" value={spread} onChange={e=>{explode(+e.target.value);ruler(false);section({...cut,axis:-1})}}/>{spread}%</label>}
    {previous>0&&layer===0&&<p className="text-amber-300">{zh?'橙色为修改前的半透明模型和轮廓，青色为当前模型。':'Amber outlines and shading show the previous build. Teal shows the current build.'}</p>}
    {quad&&<p className="text-slate-400">{zh?'左上视图可旋转。其余三视图拖动平移，各视图独立缩放。':'Orbit at top left. Drag the fixed views to pan. Zoom each view independently.'}</p>}
    {!previous&&!quad&&<p className="text-slate-400">{zh?'拖动旋转，滚轮缩放，点击选件。网格仅供预览。':'Drag to rotate, scroll to zoom, click to select. Meshes are for preview only.'}</p>}
  </div>;
}
