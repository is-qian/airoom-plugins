import * as THREE from 'three';

export type Cut={axis:number;percent:number;reverse:boolean};

export function sectionPlane(box:THREE.Box3,cut:Cut){
  if(cut.axis<0)return;
  const axis=cut.axis;
  const normal=new THREE.Vector3().setComponent(axis,(axis===1?1:-1)*(cut.reverse?-1:1));
  const extent=box.getSize(new THREE.Vector3()).getComponent(axis);
  const position=extent*(cut.percent/100-.5);
  return new THREE.Plane(normal,-position*normal.getComponent(axis));
}

// STL triangles are local to each part. Move the plane once instead of transforming each vertex.
export function sectionLines(positions:THREE.BufferAttribute|THREE.InterleavedBufferAttribute,plane:THREE.Plane,matrix:THREE.Matrix4){
  const local=plane.clone().applyMatrix4(matrix.clone().invert());
  const vertices=[new THREE.Vector3(),new THREE.Vector3(),new THREE.Vector3()];
  const a=new THREE.Vector3(),b=new THREE.Vector3();
  const segments:number[]=[];
  for(let i=0;i<positions.count;i+=3){
    for(let k=0;k<3;k++)vertices[k].fromBufferAttribute(positions,i+k);
    let hits=0;
    for(let k=0;k<3;k++){
      const u=vertices[k],v=vertices[(k+1)%3];
      const du=local.distanceToPoint(u),dv=local.distanceToPoint(v);
      if((du<0)===(dv<0))continue;
      (hits++===0?a:b).lerpVectors(u,v,du/(du-dv));
    }
    if(hits===2&&a.distanceToSquared(b)>1e-16)segments.push(a.x,a.y,a.z,b.x,b.y,b.z);
  }
  return new THREE.Float32BufferAttribute(segments,3);
}

export function rulers(scene:THREE.Scene){
  const geometry=new THREE.BufferGeometry();
  const dots=new THREE.Points(geometry,new THREE.PointsMaterial({color:0xffdd65,size:8,sizeAttenuation:false,depthTest:false,depthWrite:false}));
  const line=new THREE.Line(geometry,new THREE.LineBasicMaterial({color:0xffdd65,depthTest:false,depthWrite:false}));
  for(const obj of [dots,line]){
    obj.visible=false;obj.renderOrder=12;obj.frustumCulled=false;scene.add(obj);
  }
  const position=new THREE.Float32BufferAttribute(new Float32Array(6),3);
  geometry.setAttribute('position',position);
  let points:THREE.Vector3[]=[];
  function clear(){dots.visible=line.visible=false;points=[]}
  return {clear,add(p:THREE.Vector3){
    if(points.length===2)clear();
    position.setXYZ(points.length,p.x,p.y,p.z);
    position.needsUpdate=true;
    points.push(p.clone());
    geometry.setDrawRange(0,points.length);
    dots.visible=true;
    line.visible=points.length===2;
    return points.length===2?points[1].clone().sub(points[0]):undefined;
  },dispose(){
    geometry.dispose();dots.material.dispose();line.material.dispose();
  }};
}

export type PatternCheck={part:string;feature:number;seed:number;verified:number;expected:number;diameter:number;centerZ:number;missing:number[][]};

export function patternMarks(patterns:PatternCheck[],name:string){
  const points:number[]=[];
  for(const row of patterns){
    if(row.part!==name)continue;
    const r=row.diameter/2,z=row.centerZ;
    for(const [x,y] of row.missing){
      for(let i=0;i<32;i++){
        for(const a of [i*Math.PI/16,(i+1)*Math.PI/16])points.push(x+r*Math.cos(a),y+r*Math.sin(a),z);
      }
      points.push(x-r,y-r,z,x+r,y+r,z,x+r,y-r,z,x-r,y+r,z);
    }
  }
  return new THREE.Float32BufferAttribute(points,3);
}
