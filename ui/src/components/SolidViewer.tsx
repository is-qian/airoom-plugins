import {useEffect,useRef,useState} from 'react';
import * as THREE from 'three';
import {STLLoader} from 'three/examples/jsm/loaders/STLLoader.js';
import {OrbitControls} from 'three/examples/jsm/controls/OrbitControls.js';

import type {MotionReport} from '../solid';

type Part={name:string;pose:number[][];volume:number};
type Props={motion?:MotionReport;index:number;parts:Part[];meshes:string[];zh:boolean};
const palette=[0x4f9cad,0xf1b764,0x98bb7a,0xaa99cc,0xc77882,0x78b8fc,0xcea37e,0x9dabbf];

export function SolidViewer({parts,meshes,zh,motion,index}:Props) {
  const host=useRef<HTMLDivElement>(null);
  const adjust=useRef<((chosen:number,offset:number,frame:number)=>void)|undefined>(undefined);
  const [failed,fail]=useState(false);
  const [selected,pick]=useState(-1);
  const [spread,explode]=useState(0);
  useEffect(()=>{
    const el=host.current!;
    const scene=new THREE.Scene();
    const models:THREE.Mesh<THREE.BufferGeometry,THREE.MeshStandardMaterial>[]=[];
    let renderer:THREE.WebGLRenderer|undefined;
    let controls:OrbitControls|undefined;
    let observer:ResizeObserver|undefined;
    const events=new AbortController();
    try{
      const loader=new STLLoader();
      for(const [i,src] of meshes.entries()){
        const geometry=loader.parse(Uint8Array.from(atob(src),c=>c.charCodeAt(0)).buffer);
        const model=new THREE.Mesh(geometry,new THREE.MeshStandardMaterial({color:palette[i],roughness:.58}));
        models.push(model);
        const pose=new THREE.Matrix4().fromArray([...parts[i].pose.flat(),0,0,0,1]).transpose();
        model.applyMatrix4(pose);
        scene.add(model);
      }
      const box=new THREE.Box3().setFromObject(scene);
      const base=models.map(m=>{m.updateMatrix();return m.matrix.clone()});
      const matrices=motion?.frames.map(frame=>{
        const {pivot,axis,travel,steps}=motion.spec;
        const t=frame.step/steps;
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
        const hit=ray.intersectObjects(models,false)[0];
        pick(models.findIndex(m=>m===hit?.object));
      },{signal:events.signal});
      adjust.current=(chosen,offset,frame)=>{
        models.forEach((m,i)=>{
          const fraction=i/Math.max(1,models.length-1)-.5;
          const pose=base[i].clone();
          if(moving[i]&&matrices?.[frame])pose.premultiply(matrices[frame]);
          pose.decompose(m.position,m.quaternion,m.scale);
          m.position.sub(center);
          m.position.z+=fraction*size*.68*offset/100;
          const sample=motion?.frames[frame];
          const failed=sample?.violations && sample.pair.includes(parts[i].name);
          m.material.emissive.setHex(chosen===i?0x165654:failed?0x561017:0);
          m.material.transparent=chosen>=0&&chosen!==i;
          m.material.opacity=m.material.transparent?.23:1;
          m.material.depthWrite=!m.material.transparent;
        });
        render();
      };
    }catch{fail(true)}
    return ()=>{
      adjust.current=undefined;
      events.abort();observer?.disconnect();controls?.dispose();
      for(const m of models){m.geometry.dispose();m.material.dispose()}
      renderer?.dispose();renderer?.domElement.remove();
    };
  },[meshes,parts,motion]);
  useEffect(()=>adjust.current?.(selected,spread,index),[selected,spread,meshes,parts,index,motion]);
  if(failed)return <p className="text-amber-300">{zh?'交互预览不可用，请切换至 STEP 快照。':'Interactive view unavailable. Switch to a STEP snapshot.'}</p>;
  return <div className="space-y-2">
    <div ref={host} className="h-64 w-full overflow-hidden rounded-lg"/>
    <div className="flex items-center gap-2 flex-wrap">
      {parts.map((part,i)=><button key={part.name} aria-pressed={selected===i} className="border border-slate-700 rounded px-2 py-1 cursor-pointer"
        style={{color:'#'+palette[i].toString(16)}} onClick={()=>pick(selected===i?-1:i)}>{part.name}</button>)}
      {selected>=0 && <span>{parts[selected].volume.toFixed(2)} mm³</span>}
    </div>
    {!motion && parts.length>1 && <label className="flex items-center gap-2">{zh?'爆炸图':'Explode'}
      <input className="flex-1 accent-teal-400 min-w-0" type="range" min="0" max="100" value={spread} onChange={e=>explode(+e.target.value)}/>{spread}%</label>}
    <p className="text-slate-400">{zh?'拖动旋转，滚轮缩放，点击选件。仅显示机械件 STL。':'Drag to rotate, scroll to zoom, click to select. Mechanical STL only.'}</p>
  </div>;
}
