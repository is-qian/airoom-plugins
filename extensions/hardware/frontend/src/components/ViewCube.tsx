import {views} from '../views';

export function ViewCube({zh,quad,orient}:{zh:boolean;quad:boolean;orient:(i:number)=>void}){
  const labels=zh?['自由','顶','前','右']:['Orbit','Top','Front','Right'];
  return <>
    {labels.map((label,i)=><div key={i} data-pane={i} className="absolute z-10" style={{
      display:i&&!quad?'none':'block',left:i%2?'50%':0,top:i>=2?'50%':0,
      width:quad?'50%':'100%',height:quad?'50%':'100%',boxSizing:'border-box',
      border:quad?'1px solid #273952':'none'
    }}>
      {quad&&<span className="absolute left-2 top-2 text-xs text-slate-300 pointer-events-none">{label}</span>}
    </div>)}
    <svg viewBox="0 0 100 100" aria-label={zh?'视角立方体':'View cube'}
      className="absolute top-0 z-20 pointer-events-none" style={{right:quad?'50%':0,width:quad?'min(18%,86px)':'min(23%,104px)'}}>
      {views.map(({en,zh:cn},i)=><g key={en} data-cube={i} className="cursor-pointer pointer-events-auto"
        onClick={()=>orient(i)} fill={['#205872','#1a374e','#317e87'][i%3]}>
        <title>{zh?cn:en}</title>
        <polygon stroke="#91c8d8" strokeWidth="1.2" className="hover:fill-teal-600"/>
        <text fill="#ecfeff" textAnchor="middle" dominantBaseline="central" fontSize={zh?13:9} className="pointer-events-none">{zh?cn:en}</text>
      </g>)}
    </svg>
  </>;
}
