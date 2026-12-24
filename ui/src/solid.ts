type Piece = {name:string; parent?:string; at:number[]; turn?:number; features:{kind:string}[]};
type Plan = {parts:Piece[]; clearance?:number};

export function solidPlan(text:string):Plan|undefined {
  try {
    const p=JSON.parse(text);
    if (!Array.isArray(p?.parts) || p.parts.length<1 || p.parts.length>8 ||
        (p.clearance!==undefined && !Number.isFinite(p.clearance))) return;
    for(const part of p.parts) {
      if(typeof part?.name!=='string' || !Array.isArray(part.at) || part.at.length!==3 ||
          !part.at.every(Number.isFinite) || (part.turn!==undefined && !Number.isFinite(part.turn)) ||
          (part.parent!==undefined && typeof part.parent!=='string') ||
          !Array.isArray(part.features) || !part.features.every((f:unknown)=>typeof (f as {kind?:unknown})?.kind==='string'))return;
    }
    return p;
  }catch{return;}
}

export function solidRequest(text:string, linked:boolean, path:string, revision?:string) {
  const plan=solidPlan(text);
  if(!plan || (linked && (!path || !revision))) return;
  return linked ? {action:'solid',plan,path,revision} : {action:'solid',plan};
}
