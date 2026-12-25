import * as THREE from 'three';
import {OrbitControls} from 'three/examples/jsm/controls/OrbitControls.js';

export const views=[
  {zh:'前',en:'Front',normal:[0,-1,0]},
  {zh:'右',en:'Right',normal:[1,0,0]},
  {zh:'顶',en:'Top',normal:[0,0,1]},
  {zh:'后',en:'Back',normal:[0,1,0]},
  {zh:'左',en:'Left',normal:[-1,0,0]},
  {zh:'底',en:'Bottom',normal:[0,0,-1]},
] as const;

export function look(camera:THREE.OrthographicCamera,view:number,home:THREE.Vector3){
  const face=views[view];
  camera.position.copy(face?new THREE.Vector3(...face.normal).setLength(home.length()):home);
  camera.up.set(0,0,1);
  if(face?.normal[2])camera.up.set(0,face.normal[2],0);
  camera.lookAt(0,0,0);
  camera.updateMatrixWorld();
}

export function projectedSize(camera:THREE.Camera,dims:THREE.Vector3){
  const m=camera.matrixWorld.elements;
  const span=(i:number)=>Math.abs(m[i])*dims.x+Math.abs(m[i+1])*dims.y+Math.abs(m[i+2])*dims.z;
  return [span(0),span(4)];
}

export function frame(camera:THREE.OrthographicCamera,span:number[],aspect:number,extra:number){
  // Exploded parts travel along world Z, which has no screen extent in a top view.
  const m=camera.matrixWorld.elements;
  const h=.61*Math.max(span[1]+extra*Math.abs(m[6]),(span[0]+extra*Math.abs(m[2]))/aspect);
  camera.top=h;camera.bottom=-h;camera.left=-h*aspect;camera.right=h*aspect;
  camera.updateProjectionMatrix();
}

// Map the same camera basis to a small SVG. Only the three outward faces accept clicks.
export function cubeFaces(camera:THREE.Camera){
  const inverse=camera.quaternion.clone().invert();
  return views.map(({normal})=>{
    const n=new THREE.Vector3(...normal);
    const up=normal[2]?new THREE.Vector3(0,normal[2],0):new THREE.Vector3(0,0,1);
    const right=up.clone().cross(n).applyQuaternion(inverse);
    up.applyQuaternion(inverse);n.applyQuaternion(inverse);
    if(n.z<.001)return;
    return {x:50+24*n.x,y:50-24*n.y,visible:n.z,
      points:[[-1,-1],[-1,1],[1,1],[1,-1]].map(([x,y])=>
        [50+24*(n.x+x*right.x+y*up.x),50-24*(n.y+x*right.y+y*up.y)].join(',')).join(' ')};
  });
}

export function viewports(host:HTMLElement,renderer:THREE.WebGLRenderer,scene:THREE.Scene,
  dims:THREE.Vector3,home:THREE.Vector3,hit:(ray:THREE.Raycaster)=>void,signal:AbortSignal){
  const size=dims.length();
  let quad=false,extra=0;
  const panes=Array.from(host.querySelectorAll<HTMLElement>('[data-pane]')).map((el,i)=>{
    const camera=new THREE.OrthographicCamera(-1,1,1,-1,.001*size,8*size);
    const view=[-1,2,0,1][i];
    look(camera,view,home);
    const controls=new OrbitControls(camera,el);
    controls.enableRotate=i===0;
    controls.minZoom=.15;controls.maxZoom=60;
    if(i)controls.mouseButtons.LEFT=THREE.MOUSE.PAN;
    let start:THREE.Vector2|undefined;
    el.addEventListener('pointerdown',e=>{
      start=e.isPrimary&&e.button===0?new THREE.Vector2(e.clientX,e.clientY):undefined;
    },{signal});
    el.addEventListener('pointercancel',()=>{start=undefined},{signal});
    el.addEventListener('pointerup',e=>{
      if(!start||start.distanceTo(new THREE.Vector2(e.clientX,e.clientY))>4)return;
      start=undefined;
      const r=el.getBoundingClientRect();
      const ray=new THREE.Raycaster();
      ray.setFromCamera(new THREE.Vector2(2*(e.clientX-r.left)/r.width-1,1-2*(e.clientY-r.top)/r.height),camera);
      hit(ray);
    },{signal});
    return {camera,controls,view};
  });
  const cube=Array.from(host.querySelectorAll<SVGGElement>('[data-cube]'));
  function render(){
    const w=host.clientWidth,h=host.clientHeight;
    if(!w||!h)return;
    renderer.setScissorTest(true);
    for(const [i,{camera}] of panes.entries()){
      if(i&&!quad)break;
      const midX=Math.floor(w/2),midY=Math.floor(h/2);
      const x=i%2?midX:0,y=quad&&i<2?midY:0;
      const width=quad&&!x?midX:w-x,height=quad&&!y?midY:h-y;
      if(!width||!height)continue;
      camera.updateMatrixWorld();
      frame(camera,projectedSize(camera,dims),width/height,extra);
      renderer.setViewport(x,y,width,height);
      renderer.setScissor(x,y,width,height);
      renderer.render(scene,camera);
    }
    const faces=cubeFaces(panes[0].camera);
    cube.forEach((g,i)=>{
      const face=faces[i];
      g.style.display=face?'':'none';
      if(!face)return;
      g.querySelector('polygon')!.setAttribute('points',face.points);
      const label=g.querySelector('text')!;
      label.setAttribute('x',String(face.x));
      label.setAttribute('y',String(face.y));
      label.setAttribute('opacity',face.visible>.32?'1':'0');
    });
  }
  function orient(index:number){
    for(const [i,p] of panes.entries()){
      if(i&&index>=0)continue;
      p.controls.target.set(0,0,0);
      p.camera.zoom=1;
      look(p.camera,i?p.view:index,home);
      if(!i){
        // OrbitControls keeps Z up. Preserve the azimuth on the first drag from either pole.
        p.camera.up.set(0,0,1);
        if(views[index]?.normal[2])p.camera.position.y=-size*1e-9;
      }
    }
    render();
  }
  for(const p of panes)p.controls.addEventListener('change',render);
  const observer=new ResizeObserver(()=>{
    if(!host.clientWidth||!host.clientHeight)return;
    renderer.setSize(host.clientWidth,host.clientHeight);
    render();
  });
  observer.observe(host);
  return {render,orient,
    layout(split:boolean){quad=split;render()},
    spread(mm:number){extra=mm},
    dispose(){observer.disconnect();for(const p of panes)p.controls.dispose()}
  };
}
