import {useEffect,useRef,useState} from 'react';
import * as THREE from 'three';
import {OrbitControls} from 'three/examples/jsm/controls/OrbitControls.js';
import {datum,measureFaces,selectedFeature,type Operation,type Topology} from '../topology';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 w-full min-w-0 p-1.5';
const button='rounded border border-slate-700 px-2 py-1.5 hover:border-teal-400 disabled:opacity-40 cursor-pointer';

function Surface({data,edges,selected,pick,zh,reference}:{data:Topology;reference:number;edges:boolean;selected:number;pick:(n:number)=>void;zh:boolean}){
  const host=useRef<HTMLDivElement>(null);
  const [failed,fail]=useState(false);
  const highlight=useRef<(edges:boolean,index:number,reference:number)=>void>(undefined);
  const edgeMode=useRef(edges);
  useEffect(()=>{
    const el=host.current!;
    const events=new AbortController();
    const scene=new THREE.Scene();
    let renderer:THREE.WebGLRenderer|undefined,controls:OrbitControls|undefined,observer:ResizeObserver|undefined;
    try {
      const vertices=new THREE.Float32BufferAttribute(data.positions.flat(),3);
      const geometry=(indices:number[])=>{
        const g=new THREE.BufferGeometry();
        g.setAttribute('position',vertices);
        g.setIndex(indices);
        return g;
      };
      const faces=data.faces.map(f=>{
        const mesh=new THREE.Mesh(geometry(f.triangles.flat()),new THREE.MeshStandardMaterial({
          flatShading:true,roughness:.58,side:THREE.DoubleSide,polygonOffset:true,polygonOffsetFactor:1,polygonOffsetUnits:1
        }));
        scene.add(mesh);
        return mesh;
      });
      const lines=data.edges.map(e=>{
        const line=new THREE.Line(geometry(e.path),new THREE.LineBasicMaterial());
        scene.add(line);
        return line;
      });
      const box=new THREE.Box3().setFromBufferAttribute(vertices);
      const center=box.getCenter(new THREE.Vector3()),size=box.getSize(new THREE.Vector3()).length();
      const camera=new THREE.OrthographicCamera(-1,1,1,-1,.001*size,8*size);
      camera.up.set(0,0,1);
      camera.position.set(.62,-1,.85).setLength(size*2).add(center);
      const sun=new THREE.DirectionalLight(0xfff5e6,2.2);
      sun.position.set(4,-3,7);
      scene.add(sun,new THREE.HemisphereLight(0xefedff,0xb1caea,1.8));
      renderer=new THREE.WebGLRenderer({antialias:true});
      renderer.setPixelRatio(Math.min(devicePixelRatio,2));
      renderer.setClearColor(0x091322);
      const canvas=renderer.domElement;
      el.appendChild(canvas);
      controls=new OrbitControls(camera,canvas);
      controls.target.copy(center);
      controls.minZoom=.4;controls.maxZoom=30;controls.update();
      const render=()=>renderer!.render(scene,camera);
      controls.addEventListener('change',render);
      observer=new ResizeObserver(()=>{
        if(!el.clientWidth||!el.clientHeight)return;
        renderer!.setSize(el.clientWidth,el.clientHeight);
        const aspect=el.clientWidth/el.clientHeight;
        const half=size*.54/Math.min(1,aspect);
        camera.top=half;camera.bottom=-half;camera.left=-half*aspect;camera.right=half*aspect;
        camera.updateProjectionMatrix();render();
      });
      observer.observe(el);
      highlight.current=(edges,n,ref)=>{
        faces.forEach((f,i)=>f.material.color.setHex(!edges&&i===n?0x28cfb9:i===ref?0xf1b764:0x6595bb));
        lines.forEach((l,i)=>{
          l.material.color.setHex(edges&&i===n?0xffbb40:edges?0xb5eceb:0x10243d);
          l.material.depthTest=!(edges&&i===n);
          l.renderOrder=edges&&i===n?2:1;
        });
        render();
      };
      let start:THREE.Vector2|undefined;
      canvas.addEventListener('pointerdown',e=>{start=new THREE.Vector2(e.clientX,e.clientY)},{signal:events.signal});
      canvas.addEventListener('pointerup',e=>{
        if(!start||start.distanceTo(new THREE.Vector2(e.clientX,e.clientY))>4)return;
        const r=canvas.getBoundingClientRect();
        const ray=new THREE.Raycaster();
        ray.setFromCamera(new THREE.Vector2(2*(e.clientX-r.left)/r.width-1,1-2*(e.clientY-r.top)/r.height),camera);
        const surface=ray.intersectObjects(faces,false)[0];
        if(!edgeMode.current){pick(faces.findIndex(f=>f===surface?.object));return}
        const tolerance=7*(camera.top-camera.bottom)/camera.zoom/r.height;
        ray.params.Line.threshold=tolerance;
        const hit=ray.intersectObjects(lines,false).filter(h=>!surface||h.distance<=surface.distance+tolerance)
          .sort((a,b)=>ray.ray.distanceToPoint(a.point)-ray.ray.distanceToPoint(b.point))[0];
        pick(lines.findIndex(l=>l===hit?.object));
      },{signal:events.signal});
    } catch {fail(true)}
    return ()=>{
      events.abort();controls?.dispose();observer?.disconnect();highlight.current=undefined;
      scene.traverse(o=>{if(o instanceof THREE.Mesh||o instanceof THREE.Line){o.geometry.dispose();o.material.dispose()}});
      renderer?.dispose();renderer?.domElement.remove();
    };
  },[data,pick]);
  useEffect(()=>{edgeMode.current=edges;highlight.current?.(edges,selected,reference)},[data,edges,selected,reference]);
  return <div ref={host} className="h-72 rounded-lg overflow-hidden">{failed&&(zh?'三维显示不可用，请用下方名称选择。':'3D unavailable. Select by name below.')}</div>;
}

function FaceReading({data,index,reference,zh}:{data:Topology;index:number;reference:number;zh:boolean}){
  const a=data.faces[reference],b=data.faces[index];
  const result=measureFaces(a?.surface,b?.surface);
  const fmt=(n:number)=>n!==0&&Math.abs(n)<.00001?n.toExponential(3):String(+n.toFixed(5));
  const row=(face:Topology['faces'][number],id:number)=>{
    const d=datum(face.surface);
    return <div key={id} className={id===reference?'text-amber-300':'text-teal-300'}>
      #{id+1} · {face.name} · {!d?(zh?'不支持此曲面':'Unsupported surface'):
        d.kind==='axis'?(zh?'圆柱面':'Cylinder')+' Ø'+fmt(d.diameter)+' mm':(zh?'平面':'Plane')}
      {d&&<p>{d.kind==='axis'?(zh?'轴向':'Axis'):(zh?'法向':'Normal')} ({d.dir.map(fmt).join(', ')})</p>}
    </div>;
  };
  return <div className="space-y-1 bg-slate-950 rounded p-2 tabular-nums break-words" role="status">
    {a&&row(a,reference)}
    {b&&row(b,index)}
    {result?<p className="font-semibold">{result.kind==='plane'?(zh?'平面夹角':'Plane angle'):(zh?'轴线夹角':'Axis angle')} {fmt(result.angle)}°
      {' · '}{result.parallel?(zh?'平行':'Parallel'):(zh?'不平行':'Not parallel')}
      {result.gap!==undefined&&' · '+(result.kind==='plane'?(zh?'面间距':'Plane spacing'):(zh?'轴间距':'Axis spacing'))+' '+fmt(result.gap)+' mm'}</p>:
      <p>{a&&b?(zh?'请选择两个平面或两个圆柱面。':'Choose two planes or two cylinders.'):
        (zh?'点选平面或孔壁，连续选两面可比较。':'Pick a plane or bore wall. Pick two faces to compare.')}</p>}
    <p className="text-slate-400">{zh?'SolidCraft 原生几何 · 零件局部坐标。夹角范围 0–90°，间距按无限平面或轴线计算。':'SolidCraft geometry · part coordinates. Angles 0–90°, spacing of infinite planes or axes.'}</p>
  </div>;
}

export function TopologyViewer({data,zh,append}:{data:Topology;zh:boolean;append:(f:{kind:string})=>void}){
  const [op,choose]=useState<Operation>('offset_face');
  const [{measuring,reference,index},setPicks]=useState({measuring:false,reference:-1,index:-1});
  const pick=useRef((n:number)=>setPicks(p=>({
    measuring:p.measuring,index:n,
    reference:p.measuring&&n>=0&&p.reference<0&&n!==p.index?p.index:-1
  }))).current;
  const toggle=(on:boolean)=>setPicks({measuring:on,reference:-1,index:-1});
  const [amount,set]=useState('0.5');
  const edge=(k:Operation)=>k==='fillet'||k==='chamfer';
  const edges=!measuring&&edge(op);
  const feature=selectedFeature(data,op,index,Number(amount));
  const options=edges?data.edges:data.faces;
  const labels=zh?['偏移面','边圆角','边倒角','抽壳']:['Offset face','Fillet edge','Chamfer edge','Shell'];
  return <div className="space-y-2">
    <div className="flex gap-1 flex-wrap items-center">
      {(['offset_face','fillet','chamfer','shell'] as const).map((k,i)=><button className={button+(!measuring&&k===op?' bg-teal-900 text-teal-100':'')}
        key={k} aria-pressed={!measuring&&k===op} onClick={()=>{if(measuring||edges!==edge(k))toggle(false);choose(k)}}>{labels[i]}</button>)}
      <button className={button+(measuring?' bg-teal-900 text-teal-100':'')} aria-pressed={measuring} onClick={()=>toggle(!measuring)}>{zh?'选面测量':'Measure faces'}</button>
      <span className="ml-auto text-slate-400">{data.faces.length} {zh?'面':'faces'} · {data.edges.length} {zh?'边':'edges'}</span>
    </div>
    <Surface {...{data,zh,edges,selected:index,pick,reference}}/>
    <select className={field} aria-label={zh?'几何选择':'Geometry selection'} value={index} onChange={e=>pick(+e.target.value)}>
      <option value={-1}>{edges?(zh?'点选边线或在此选择':'Pick an edge or select here'):(zh?'点选表面或在此选择':'Pick a face or select here')}</option>
      {options.map((v,i)=><option key={i} value={i}>#{i+1} · {v.name}</option>)}
    </select>
    {measuring?<><FaceReading {...{zh,data,index,reference}}/>
      <button className={button} disabled={index<0} onClick={()=>pick(-1)}>{zh?'清除测量':'Clear measurement'}</button></>:<>
    <div className="flex items-end gap-2">
      <label className="flex-1">{op==='shell'?(zh?'内壁厚 mm':'Inside wall mm'):op==='fillet'?(zh?'半径 mm':'Radius mm'):edges?(zh?'倒角 mm':'Chamfer mm'):(zh?'偏移 mm · 正值向外':'Offset mm · positive outward')}
        <input type="number" className={field} step="any" value={amount} onChange={e=>set(e.target.value)}/></label>
      <button className={button+' bg-teal-900 text-teal-100'} disabled={!feature} onClick={()=>feature&&append(feature)}>{zh?'添加到特征树':'Append feature'}</button>
    </div>
    {index>=0&&!feature&&<p className="text-amber-300">{zh?'请检查尺寸和选择，接缝或不唯一的边不可用。':'Check the dimension and selection. Seams and ambiguous edges are unavailable.'}</p>}
    </>}
    <p className="text-slate-400">{zh?'拖动旋转，滚轮缩放。这里只显示当前零件，添加后请重建装配。':'Drag to orbit, scroll to zoom. Local part only. Rebuild the assembly after editing.'}</p>
  </div>;
}
