import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';

export default function HardwareGlb({ data, lang }: {data:string; lang:string}) {
  const host=useRef<HTMLDivElement>(null);
  const [failed,fail]=useState(false);
  const [large,expand]=useState(false);
  useEffect(()=>{
    const el=host.current!;
    let closed=false;
    let cleanup: (()=>void)|undefined;
    const manager=new THREE.LoadingManager();
    manager.setURLModifier(url=>{if(!url.startsWith('blob:') && !url.startsWith('data:'))throw Error();return url});
    const bytes=Uint8Array.from(atob(data), c=>c.charCodeAt(0));
    new GLTFLoader(manager).parseAsync(bytes.buffer,'').then(({scene})=>{
      const dispose=()=>scene.traverse(node=>{
        if(node instanceof THREE.Mesh){
          node.geometry.dispose();
          for(const m of [node.material].flat())m.dispose();
        }
      });
      if(closed){dispose();return}
      const renderer=new THREE.WebGLRenderer({antialias:true});
      const bounds=new THREE.Box3().setFromObject(scene);
      const size=bounds.getSize(new THREE.Vector3()).length();
      if(!size || !Number.isFinite(size)){dispose();renderer.dispose();throw Error()}
      scene.position.sub(bounds.getCenter(new THREE.Vector3()));
      renderer.setClearColor(0x0c1729);
      const camera=new THREE.PerspectiveCamera(38,1,size/1000,size*100);
      const light=new THREE.DirectionalLight(0xffffff,2);
      light.position.set(1,2,3);
      scene.add(light,new THREE.HemisphereLight(0xffffff,0xf0f5ff,2));
      el.appendChild(renderer.domElement);
      const controls=new OrbitControls(camera,el);
      const render=()=>renderer.render(scene,camera);
      controls.addEventListener('change',render);
      const resize=new ResizeObserver(()=>{
        const w=el.clientWidth,h=el.clientHeight;
        if(!w||!h)return;
        renderer.setSize(w,h);
        camera.aspect=w/h;
        camera.position.set(.45,1,.65).setLength(1.55*size/Math.min(1,camera.aspect));
        camera.updateProjectionMatrix();controls.update();render();
      });
      resize.observe(el);
      cleanup=()=>{resize.disconnect();controls.dispose();dispose();renderer.dispose();renderer.domElement.remove()};
    }).catch(()=>{if(!closed)fail(true)});
    return ()=>{closed=true;cleanup?.()};
  },[data]);
  const zh=lang==='zh-CN';
  return <div className={large?'fixed inset-4 z-[100] bg-slate-950 p-3 flex flex-col':''}>
    <button className="text-teal-200 cursor-pointer p-1" onClick={()=>expand(!large)}>
      {large?(zh?'收起':'Collapse'):(zh?'放大 GLB':'Expand GLB')}</button>
    {failed && <p role="alert">{zh?'GLB 加载失败，请检查 WebGL 或使用 PCBA 3D。':'Check WebGL or switch to PCBA 3D.'}</p>}
    <div ref={host} className={large?'flex-1 min-h-0':'h-64'} />
  </div>;
}
