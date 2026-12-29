import { useEffect, useRef, useState } from 'react';
import * as THREE from 'three';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';
import { SVGRenderer } from 'three/examples/jsm/renderers/SVGRenderer.js';
import { Expand, Minimize } from 'lucide-react';
import { getT } from '@airoom/sdk/i18n';

type Vec = [number, number, number];
const colors = { screw: 0xfac96b, obstruction: 0xff4559, driver: 0x2dd4bf, blockedTool: 0xff4559, selected: 0xff3575, sweep: 0xf97316, led: 0xfaf0c4, capacitor: 0xc28e54, pcb: 0x008267, body: 0x374151, tray: 0x748da6, lid: 0xa0bacc, pad: 0xfbbf50, pin: 0xc8d3de, trace: 0x54c19d };
export type Block = { installation?: 'open'|'closed'; kind: keyof typeof colors; at: Vec; size: Vec; rotation?: number; polygon?: [number, number][]; windows?: [number, number, number, number][]; holes?: [number, number, number][] };

export default function HardwareAssembly({ blocks, lang }: { blocks: Block[]; lang: string }) {
  const t = getT(lang);
  const host = useRef<HTMLDivElement>(null);
  const installation=blocks.find(b=>b.installation)?.installation;
  const [mode, change] = useState<string>(installation??'open');
  useEffect(()=>{if(installation) change(installation)},[installation]);
  const [ghost, transparent] = useState(false);
  const [large, expand] = useState(false);
  useEffect(() => {
    const el = host.current!;
    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(36, 1, 0.1, 3000);
    camera.up.set(0, 0, 1);
    let renderer: THREE.WebGLRenderer | SVGRenderer;
    try {
      renderer = new THREE.WebGLRenderer({ antialias: true });
      renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    } catch {
      renderer = new SVGRenderer();
    }
    scene.background = new THREE.Color(0x0c1729);
    el.appendChild(renderer.domElement);
    const controls = new OrbitControls(camera, el);
    const group = new THREE.Group();
    const geometry = new THREE.BoxGeometry();
    const materials = new Map<string, THREE.MeshLambertMaterial>();
    const solids: THREE.ExtrudeGeometry[] = [];
    const lift = Math.max(...(blocks.find(b => b.kind === 'pcb')?.size ?? [25])) * 0.4;
    for (const { kind, at, size, rotation, polygon, holes, windows, installation } of blocks) {
      if (installation && mode!==installation) {
        const seated=kind==='screw'||kind==='obstruction';
        if (!seated || installation!=='open' || mode!=='closed') continue;
      }
      if (mode === 'tray' || mode === 'lid') {
        if (kind !== mode) continue;
      } else if ((kind === 'tray' && mode === 'board') || (kind === 'lid' && !['closed','explode'].includes(mode))) continue;
      const offset = mode === 'explode' ? kind === 'tray' ? -lift : kind === 'lid' ? lift : 0 : 0;
      if (!materials.has(kind)) {
        const tool=kind==='driver'||kind==='blockedTool';
        const clear = tool || kind==='sweep' || ghost && (kind === 'tray' || kind === 'lid');
        materials.set(kind, new THREE.MeshLambertMaterial({ color: colors[kind], transparent: clear, opacity: tool ? 0.58 : clear ? 0.32 : 1, depthWrite: !clear }));
      }
      if (polygon) {
        const shape = new THREE.Shape(polygon.map(p => new THREE.Vector2(...p)));
        for (const [x,y,r] of holes ?? []) {
          const hole = new THREE.Path();
          hole.absarc(x, y, r, 0, Math.PI * 2, true);
          shape.holes.push(hole);
        }
        for (const [x,y,w,h] of windows ?? []) {
          const hole = new THREE.Path();
          hole.moveTo(x,y);
          hole.lineTo(x,y+h);
          hole.lineTo(x+w,y+h);
          hole.lineTo(x+w,y);
          hole.closePath();
          shape.holes.push(hole);
        }
        const substrate = new THREE.ExtrudeGeometry(shape, { depth: size[2], bevelEnabled: false, curveSegments: 6 });
        solids.push(substrate);
        substrate.translate(0, 0, at[2] + offset);
        group.add(new THREE.Mesh(substrate, materials.get(kind)));
        continue;
      }
      const mesh = new THREE.Mesh(geometry, materials.get(kind));
      mesh.rotation.z = rotation ?? 0;
      mesh.scale.set(...size);
      mesh.position.set(...at).addScaledVector(mesh.scale, 0.5);
      mesh.position.z += offset;
      group.add(mesh);
    }
    const bounds = new THREE.Box3().setFromObject(group);
    group.position.sub(bounds.getCenter(new THREE.Vector3()));
    const light = new THREE.DirectionalLight(0xffffff, 2.4);
    light.position.set(-2, -4, 7);
    scene.add(group, new THREE.AmbientLight(0xffffff, 1.65), light);
    function render() { renderer.render(scene, camera); }
    controls.addEventListener('change', render);
    const resize = new ResizeObserver(() => {
      const { clientWidth: width, clientHeight: height } = el;
      if (!width || !height) return;
      renderer.setSize(width, height);
      camera.aspect = width / height;
      camera.updateProjectionMatrix();
      const span = bounds.getSize(new THREE.Vector3()).length();
      camera.position.set(0.5, -1, mode === 'explode' ? 0.73 : installation===mode ? 0.9 : 1.35).setLength(span * 1.52 / Math.min(camera.aspect, 1));
      controls.target.set(0, 0, 0);
      controls.update();
      render();
    });
    resize.observe(el);
    return () => {
      resize.disconnect();
      controls.dispose();
      for (const m of materials.values()) m.dispose();
      for (const solid of solids) solid.dispose();
      geometry.dispose();
      if ('dispose' in renderer) renderer.dispose();
      renderer.domElement.remove();
    };
  }, [blocks, mode, ghost, installation]);
  return <div className={large ? 'fixed inset-4 z-[100] bg-slate-950 p-3 rounded flex flex-col' : ''}>
    <div className="flex flex-wrap items-center gap-1 mb-1.5">
      {blocks.some(b => b.kind === 'tray') && [['board', 'PCBA'], ['open', t.hwTray], ['closed', t.hwLid], ['explode', t.hwExplode], ['tray', t.hwBaseOnly], ['lid', t.hwLidOnly]].map(([key, name]) =>
        <button key={key} aria-pressed={mode === key} className={'rounded py-1 px-1.5 cursor-pointer ' + (mode === key ? 'text-teal-200 bg-teal-950' : 'hover:bg-slate-800')} onClick={() => change(key)}>{name}</button>)}
      {blocks.some(b => b.kind === 'tray') && <label className="flex gap-1 items-center cursor-pointer text-slate-400">
        <input type="checkbox" checked={ghost} onChange={e => transparent(e.target.checked)} />{t.hwGhost}
      </label>}
      <button className="ml-auto cursor-pointer p-1" title={large ? t.hwClose : t.hwExpand} onClick={() => expand(!large)}>
        {large ? <Minimize size={15} /> : <Expand size={15} />}
      </button>
    </div>
    <div ref={host} className={'rounded overflow-hidden cursor-grab touch-none ' + (large ? 'flex-1 min-h-0' : installation===mode?'h-80':'h-60')} />
    <p className="text-slate-400 text-[11px] mt-1">{t.hwEnvelope}</p>
  </div>;
}
