import type {Formulas,Plan} from './solid';

type Slot={id:string;label:string;key:string;value:number;owner:Formulas};

export function dimensionsOf(plan:Plan):Slot[]{
  const slots:Slot[]=[];
  function collect(owner:Formulas,id:string,name:string,keys:string[]){
    for(const key of keys){
      let value:unknown=owner;
      for(const part of key.split('.'))value=(value as Record<string,unknown>)?.[part];
      if(typeof value!=='number'||!Number.isFinite(value))continue;
      const label=name+' · '+key.replace(/^(size|at)\.([012])$/,(_,k,i)=>k+' '+'XYZ'[+i])
        .replace(/^points\.(\d+)\.([012])$/,(_,n,i)=>'P'+(+n+1)+' '+'XYZ'[+i]);
      slots.push({id:id+'/'+key,label,key,value,owner});
    }
  }
  const at=['at.0','at.1','at.2'];
  plan.parts.forEach((p,i)=>{
    collect(p,String(i),p.name,at);
    p.features.forEach((f,j)=>{
      if(f.kind==='fastener')return;
      const keys=[...at,'size.0','size.1','size.2','height','radius','distance','diameter','end_diameter','thickness','dx','dy','angle','count','columns','rows','pitch_x','pitch_y','cx','cy'];
      const points=(f as {points?:unknown}).points;
      if(Array.isArray(points))for(let k=0;k<Math.min(64,points.length);k++)keys.push('points.'+k+'.0','points.'+k+'.1');
      collect(f,i+'.'+j,p.name+' #'+(j+1),keys);
    });
  });
  plan.cables?.forEach((c,i)=>{
    const keys=['diameter','radius','minRadius','allowance','available'];
    c.points.forEach((_,j)=>keys.push(...[0,1,2].map(k=>'points.'+j+'.'+k)));
    collect(c,'cable'+i,'Cable#'+(i+1),keys);
  });
  if(plan.enclosure)collect(plan.enclosure,'shell','PCB + Case',['wall','gap','bottom','headroom','postDiameter','bore','radius']);
  return slots;
}

export function withFormulas(plan:Plan,rows:string[][],bindings:Record<string,string>){
  if(rows.some(([key])=>!/^[a-zA-Z_][a-zA-Z_0-9]{0,31}$/.test(key))||
      new Set(rows.map(([name])=>name)).size!==rows.length)return;
  const out=structuredClone(plan);
  if(rows.length)out.parameters=Object.fromEntries(rows);
  else delete out.parameters;
  for(const {owner,id,key} of dimensionsOf(out)){
    if(Object.prototype.hasOwnProperty.call(bindings,id)){
      owner.formulas={...owner.formulas,[key]:bindings[id]};
    }else if(owner.formulas){
      delete owner.formulas[key];
      if(!Object.keys(owner.formulas).length)delete owner.formulas;
    }
  }
  return out;
}
