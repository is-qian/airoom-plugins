export type FirmwareInput = {ref:string; ioc:string; expected:Record<string,string>};
export type FirmwareReport = {
  ref:string; device:string; part:string; package:string;
  pins:{pin:string; number:string; net:string; signal:string; expected:string; label:string; status:string}[];
};

export function pinSnapshot(text:string) {
  return text.replace(/^\uFEFF/, '').split(/\r?\n/).map(s=>s.trim()).filter(line=>
    /^(?:Mcu\.(?:Name|CPN|Package)|P[A-K]\d{1,2}[^.=]*\.(?:Signal|GPIO_Label))\s*=/.test(line)
  ).join('\n');
}

export function firmwareInput(ref:string, text:string, mapping:string, zh:boolean):FirmwareInput {
  const expected:Record<string,string>=Object.create(null);
  for (const row of mapping.split('\n').filter(x=>x.trim())) {
    const [net,sig,extra]=row.split('=').map(x=>x.trim());
    if (!net || !sig || extra!==undefined || expected[net]) throw Error(zh?'每行填写唯一的 网络=Signal':'Use one unique net=Signal per line');
    expected[net]=sig;
  }
  const ioc=pinSnapshot(text);
  if(!ref.trim() || !/\.Signal\s*=/.test(ioc)) throw Error(zh?'需要 MCU 位号和 .ioc 引脚配置':'Provide an MCU reference and .ioc pin assignments');
  return {ref:ref.trim(),expected,ioc};
}

export const names=(s:string)=>s.split(/[,，\s]+/).filter(Boolean);

export function addSearch(text:string, cost:string, zh:boolean) {
  const plan=JSON.parse(text);
  const local=plan?.optimizeLocal;
  if(!cost.trim() || !(Number(cost)>=0 && Number(cost)<=1000) || plan.create ||
    !(local || plan?.routePair?.detour || (plan?.board?.length===1 && plan.board[0]?.route && plan.board[0].atomic===true)))
    throw Error(zh?'在已有工程填写局部优化、差分避障或单条原子布线计划，并设置过孔代价。':'Set a via cost and prepare local, pair detour or atomic routing on an existing board.');
  return {...plan, search:{viaCostMm:Number(cost)}};
}
