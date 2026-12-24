import {useEffect,useMemo,useRef,useState} from 'react';
import * as THREE from 'three';
import {STLLoader} from 'three/examples/jsm/loaders/STLLoader.js';
import {OrbitControls} from 'three/examples/jsm/controls/OrbitControls.js';

import {progress,type MotionReport} from '../solid';

type Part={name:string;pose:number[][];volume?:number};
type Props={massCenter?:number[];fixedMeshes?:{name:string;mesh:string}[];motion?:MotionReport;index:number;parts:Part[];meshes:string[];zh:boolean};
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
  marker.scale.setScalar(.067);
  marker.renderOrder=10;
  return marker;
}

export function SolidViewer({massCenter,parts:pieces,meshes:stl,fixedMeshes,zh,motion,index}:Props) {
  const parts=useMemo<Part[]>(()=>fixedMeshes?[...pieces,...fixedMeshes.map(f=>({name:f.name,pose:origin}))]:pieces,[pieces,fixedMeshes]);
  const meshes=useMemo(()=>fixedMeshes?[...stl,...fixedMeshes.map(f=>f.mesh)]:stl,[stl,fixedMeshes]);
  const shell=(i:number)=>i>=pieces.length && parts[i].name!=='PCBA';
  const color=(i:number)=>i<pieces.length?palette[i]:shell(i)?0x9aaecf:palette[8];
  const [opaque,solid]=useState(false);
  const host=useRef<HTMLDivElement>(null);
  const adjust=useRef<((chosen:number,offset:number,frame:number,opaque:boolean,mark:boolean)=>void)|undefined>(undefined);
  const [failed,fail]=useState(false);
  const [selected,pick]=useState(-1);
  const [spread,explode]=useState(0);
  const [mark,toggle]=useState(true);
  const initial=spread===0&&(!motion||index===0);
  useEffect(()=>{
    const el=host.current!;
    const scene=new THREE.Scene();
    const models:THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>[]=[];
    let marker:THREE.Sprite|undefined;
    let renderer:THREE.WebGLRenderer|undefined;
    let controls:OrbitControls|undefined;
    let observer:ResizeObserver|undefined;
    const events=new AbortController();
    try{
      const loader=new STLLoader();
      for(const [i,src] of meshes.entries()){
        const geometry=loader.parse(Uint8Array.from(atob(src),c=>c.charCodeAt(0)).buffer);
        const model=new THREE.Mesh(geometry,new THREE.MeshStandardMaterial({color:color(i),roughness:.58}));
        models.push(model);
        const pose=new THREE.Matrix4().fromArray([...parts[i].pose.flat(),0,0,0,1]).transpose();
        model.applyMatrix4(pose);
        scene.add(model);
      }
      const box=new THREE.Box3().setFromObject(scene);
      const base=models.map(m=>{m.updateMatrix();return m.matrix.clone()});
      const matrices=motion?.frames.map((frame,i)=>{
        const {pivot,axis,travel}=motion.spec;
        const t=progress(motion,i);
        return new THREE.Matrix4().makeTranslation(...pivot)
          .multiply(new THREE.Matrix4().makeRotationAxis(new THREE.Vector3(...axis).normalize(),frame.angle*Math.PI/180))
          .multiply(new THREE.Matrix4().makeTranslation(-pivot[0],-pivot[1],-pivot[2]))
          .premultiply(new THREE.Matrix4().makeTranslation(travel[0]*t,travel[1]*t,travel[2]*t));
      });
      const moving=parts.map(p=>motion?.moving.includes(p.name));
      for(const [i,m] of models.entries()){
        if(!moving[i])continue;
        const bounds=new THREE.Box3().setFromObject(m);
        for(const matrix of matrices??[])box.union(bounds.clone().applyMatrix4(matrix));
      }
      const center=box.getCenter(new THREE.Vector3());
      if(massCenter){
        marker=centerMark(massCenter,center);
        scene.add(marker);
      }
      const size=box.getSize(new THREE.Vector3()).length();
      if(!(size>0&&Number.isFinite(size)))throw Error();
      const camera=new THREE.PerspectiveCamera(36,1,size/2000,size*100);
      camera.up.set(0,0,1);
      if(motion)camera.position.set(-.48,-1,.58).setLength(size*1.36);
      else camera.position.set(.65,-1,.9).setLength(size*1.7);
      const light=new THREE.DirectionalLight(0xfff4e1,2.4);
      light.position.set(3,-4,7);
      scene.add(light,new THREE.HemisphereLight(0xe8f3ff,0x9fb8d7,1.9));
      renderer=new THREE.WebGLRenderer({antialias:true});
      renderer.setPixelRatio(Math.min(devicePixelRatio,2));
      renderer.setClearColor(0x0b1322);
      const canvas=renderer.domElement;
      el.appendChild(canvas);
      controls=new OrbitControls(camera,canvas);
      controls.minDistance=size*.12;
      controls.maxDistance=size*10;
      const render=()=>renderer!.render(scene,camera);
      controls.addEventListener('change',render);
      observer=new ResizeObserver(()=>{
        if(!el.clientWidth||!el.clientHeight)return;
        renderer!.setSize(el.clientWidth,el.clientHeight);
        camera.aspect=el.clientWidth/el.clientHeight;
        camera.updateProjectionMatrix();
        render();
      });
      observer.observe(el);
      let start:THREE.Vector2|undefined;
      canvas.addEventListener('pointerdown',e=>{start=new THREE.Vector2(e.clientX,e.clientY)},{signal:events.signal});
      canvas.addEventListener('pointerup',e=>{
        if(!start||start.distanceTo(new THREE.Vector2(e.clientX,e.clientY))>4)return;
        const rect=canvas.getBoundingClientRect();
        const ray=new THREE.Raycaster();
        ray.setFromCamera(new THREE.Vector2(2*(e.clientX-rect.left)/rect.width-1,1-2*(e.clientY-rect.top)/rect.height),camera);
        const hit=ray.intersectObjects(models.filter(m=>m.material.opacity>.2),false)[0];
        pick(models.findIndex(m=>m===hit?.object));
      },{signal:events.signal});
      const levels=parts.map((p,i)=>{
        if(!fixedMeshes)return i/Math.max(1,models.length-1)-.5;
        if(i<pieces.length)return (i+1)/(pieces.length+1)*.65;
        return p.name==='Tray' ? -.55 : p.name==='Lid' ? .7 : 0;
      });
      adjust.current=(chosen,offset,frame,opaque,showCenter)=>{
        if(marker)marker.visible=showCenter;
        camera.zoom=1/(1+.005*offset);
        camera.updateProjectionMatrix();
        models.forEach((m,i)=>{
          const pose=base[i].clone();
          if(moving[i]&&matrices?.[frame])pose.premultiply(matrices[frame]);
          pose.decompose(m.position,m.quaternion,m.scale);
          m.position.sub(center);
          m.position.z+=levels[i]*size*.68*offset/100;
          const sample=motion?.frames[frame];
          const failed=sample?.violations && sample.pair.includes(parts[i].name);
          m.material.color.setHex(failed?0xe34b65:color(i));
          m.material.emissive.setHex(chosen===i?0x165654:failed?0x661017:0);
          const ghost=shell(i) && !opaque && chosen!==i;
          m.material.opacity=ghost ? .16 : chosen>=0&&chosen!==i ? .23 : 1;
          m.material.transparent=m.material.opacity<1;
          m.material.depthWrite=!m.material.transparent;
        });
        render();
      };
    }catch{fail(true)}
    return ()=>{
      adjust.current=undefined;
      events.abort();observer?.disconnect();controls?.dispose();
      for(const m of models){m.geometry.dispose();m.material.dispose()}
      marker?.material.map?.dispose();marker?.material.dispose();
      renderer?.dispose();renderer?.domElement.remove();
    };
  },[meshes,parts,motion,massCenter]);
  useEffect(()=>adjust.current?.(selected,spread,index,opaque,mark&&initial),[selected,spread,meshes,parts,index,motion,opaque,massCenter,mark,initial]);
  if(failed)return <p className="text-amber-300">{zh?'交互预览不可用，请切换至 STEP 快照。':'Interactive view unavailable. Switch to a STEP snapshot.'}</p>;
  return <div className="space-y-2">
    <div ref={host} className="h-64 w-full overflow-hidden rounded-lg"/>
    <div className="flex items-center gap-2 flex-wrap">
      {parts.map((part,i)=><button key={part.name} aria-pressed={selected===i} className="border border-slate-700 rounded px-2 py-1 cursor-pointer"
        style={{color:'#'+color(i).toString(16)}} onClick={()=>pick(selected===i?-1:i)}>{part.name}</button>)}
      {parts[selected]?.volume!=null && <span>{parts[selected].volume.toFixed(2)} mm³</span>}
    </div>
    {massCenter && <label className="flex gap-2 items-center text-amber-300">
      <input type="checkbox" checked={initial&&mark} disabled={!initial} onChange={e=>toggle(e.target.checked)}/>
      {zh?'显示机械件重心 · 仅初始位姿':'Mechanical center of mass · initial pose only'}
    </label>}
    {fixedMeshes?.length===3 && <label className="flex items-center gap-2">
      <input type="checkbox" checked={opaque} onChange={e=>solid(e.target.checked)}/>{zh?'不透明外壳':'Opaque case'}
    </label>}
    {!motion && parts.length>1 && <label className="flex items-center gap-2">{zh?'爆炸图':'Explode'}
      <input className="flex-1 accent-teal-400 min-w-0" type="range" min="0" max="100" value={spread} onChange={e=>explode(+e.target.value)}/>{spread}%</label>}
    <p className="text-slate-400">{zh?'拖动旋转，滚轮缩放，点击选件。网格仅供预览。':'Drag to rotate, scroll to zoom, click to select. Meshes are for preview only.'}</p>
  </div>;
}
