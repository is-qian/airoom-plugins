export const names=(s:string)=>s.split(/[,，\s]+/).filter(Boolean);

export function addSearch(text:string, cost:string, zh:boolean) {
  const plan=JSON.parse(text);
  const local=plan?.optimizeLocal;
  if(!cost.trim() || !(Number(cost)>=0 && Number(cost)<=1000) || plan.create ||
    !(local || plan?.routePair?.detour || (plan?.board?.length===1 && plan.board[0]?.route && plan.board[0].atomic===true)))
    throw Error(zh?'在已有工程填写局部优化、差分避障或单条原子布线计划，并设置过孔代价。':'Set a via cost and prepare local, pair detour or atomic routing on an existing board.');
  return {...plan, search:{viaCostMm:Number(cost)}};
}
