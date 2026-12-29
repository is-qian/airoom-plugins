import {useState} from 'react';
import {addFastener,families,sizes,lengths,type Family,type Plan} from '../solid';

const field='rounded border border-slate-700 bg-slate-950 text-slate-100 p-1.5 min-w-0 w-full';
const button='rounded border border-slate-700 px-2 py-1.5 hover:border-teal-400 cursor-pointer disabled:opacity-40';
export function SolidHardware({plan,zh,write,load}:{plan?:Plan;zh:boolean;write:(v:Plan)=>void;load:(index:number)=>void}){
  const [family,pick]=useState<Family>('socket_head_cap_screw');
  const [size,set]=useState('M3');
  const [length,resize]=useState(8);
  const [base,select]=useState('');
  const parts=plan?.parts??[];
  const parent=parts.some(p=>p.name===base)?base:'';
  const next=addFastener(plan,family,size,length,parent);
  const post=family==='brass_standoff';
  const names=zh?['内六角圆柱头螺钉','六角螺母','平垫圈','六角铜柱']:['Socket cap screw','Hex nut','Washer','Brass standoff'];
  return <details className="rounded border border-slate-700 p-2">
    <summary className="font-semibold cursor-pointer text-teal-300">{zh?'紧固件库':'Fastener library'}</summary>
    <div className="mt-2 space-y-2">
      <div className="flex flex-wrap gap-2">
        <button className={button} onClick={()=>load(1)}>{zh?'载入 M3 螺母示例':'Load M3 nut example'}</button>
        <button className={button} onClick={()=>load(2)}>{zh?'载入 M3 铜柱示例':'Load M3 post example'}</button>
      </div>
      <div className="grid grid-cols-2 gap-2">
        <label>{zh?'类型':'Type'}<select className={field} value={family} onChange={e=>pick(e.target.value as Family)}>
          {families.map((v,i)=><option key={v} value={v}>{names[i]}</option>)}
        </select></label>
        <label>{zh?'规格':'Size'}<select className={field} value={post?'M3':size} disabled={post} onChange={e=>set(e.target.value)}>
          {sizes.map(s=><option key={s}>{s}</option>)}
        </select></label>
        {(post||family==='socket_head_cap_screw')&&<label>{zh?'长度 mm':'Length mm'}<select className={field} value={post?10:length} disabled={post} onChange={e=>resize(Number(e.target.value))}>
          {lengths.map(n=><option key={n}>{n}</option>)}
        </select></label>}
        <label>{zh?'相对基准':'Relative to'}<select className={field} value={parent} onChange={e=>select(e.target.value)}>
          <option value="">{zh?'全局原点':'World origin'}</option>
          {parts.map(p=><option key={p.name}>{p.name}</option>)}
        </select></label>
      </div>
      <button className={button} disabled={!next} onClick={()=>next&&write(next)}>{zh?'添加紧固件':'Add fastener'} · {parts.length}/8</button>
      <p className="text-slate-400">{zh?'添加到所选原点后调整位置或同轴约束。螺钉从头下沿 −Z 伸出，其他件从底面沿 +Z 延伸。简化模型不核验螺纹啮合。':'Adjust position or mates after insertion. Screws extend down from the seat. Other parts extend up from the base. Thread engagement is unchecked.'}</p>
    </div>
  </details>;
}
