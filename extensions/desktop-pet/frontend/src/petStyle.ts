export const petStyle = `
.roomies .pet-settings .pet-styles{margin-bottom:12px}
.roomies .pet-cats span{display:block;width:12px;height:12px;border-radius:50%}
.roomies .pet-garden{height:clamp(205px,32vh,292px);isolation:isolate;user-select:none;
  --sky:#89d1ef;--horizon:#fff8da;--far:#92cfbc;--hill:#65b29e;--grass:#439787;--bloom:#ffefb6;
  --sun:#fff4c1;--light:#fff8c8;--x:17%;--y:20%;--cloud:#fffcf2}
.roomies .pet-garden[data-sky=dawn]{
  --sky:#b0b7e7;--horizon:#ffe0af;--far:#d3a5ae;--hill:#968faa;--grass:#6e8093;--bloom:#ffdbcc;
  --sun:#ffedb8;--light:#ffddae;--x:20%;--y:44%;--cloud:#fff4dd}
.roomies .pet-garden[data-sky=dusk]{
  --sky:#b084bf;--horizon:#ffa66a;--far:#dd7974;--hill:#9e556e;--grass:#653f69;--bloom:#ffbe84;
  --sun:#ffdb85;--light:#ffb450;--x:78%;--y:43%;--cloud:#ffd6ab}
.roomies .pet-garden[data-sky=night]{
  --sky:#192550;--horizon:#796ba7;--far:#514f88;--hill:#353465;--grass:#24254c;--bloom:#d2c7ff;
  --sun:#fff3ca;--light:#fff1d344;--x:18%;--y:23%;--cloud:#9d99db}
.roomies .pet-view,.roomies .pet-view>svg{position:absolute;inset:0;width:100%;height:100%;pointer-events:none}
.roomies .pet-view{background:linear-gradient(transparent,var(--horizon) 68%),var(--sky)}
.roomies .pet-orb{position:absolute;left:var(--x);top:var(--y);transform:translate(-50%,-50%);width:40px;height:40px;border-radius:50%;background:var(--sun);box-shadow:0 0 28px 5px var(--light)}
.roomies .pet-clouds{color:var(--cloud);opacity:.82}
.roomies .pet-stars{opacity:0}
.roomies [data-sky=night] .pet-orb{background:transparent;box-shadow:inset 12px -5px var(--sun);filter:drop-shadow(0 0 10px var(--light))}
.roomies [data-sky=night] .pet-clouds{opacity:.13}
.roomies [data-sky=night] .pet-stars{opacity:1}
@media (prefers-reduced-motion:no-preference){
  .roomies .pet-garden:not(.still) .pet-view,.roomies .pet-garden:not(.still) .pet-view *{
    transition:background-color 1.2s,fill 1.2s,color 1.2s,opacity 1.2s,left 1.2s,top 1.2s,box-shadow 1.2s}
}
.roomies button.pet-light{position:absolute;right:9px;top:9px;background:#162137ad;color:white;border:0;border-radius:16px;gap:4px;padding:5px 9px;font-size:12px}
.roomies button.pet-light:hover{background:#162137df}
.roomies .pet-fallback{color:#ffce7e}
.roomies button.kitten,.roomies button.kitten:hover {position:absolute;max-width:100%;max-height:100%;aspect-ratio:1;display:block;background:none;padding:0;cursor:grab;touch-action:none;border:none}
.roomies button.kitten.held{cursor:grabbing}
.roomies .kitten svg{display:block;width:100%;height:100%;pointer-events:none;filter:drop-shadow(0 5px 3px #354e5626)}
.roomies .kitten.held svg{filter:drop-shadow(0 11px 5px #283a5340)}
.roomies .pet-actions button,.roomies .pet-styles button{padding:8px 5px;font-size:12px;gap:4px}
.roomies .pet-actions,.roomies .pet-styles{gap:5px}
.roomies .pet-settings label{display:flex;align-items:center;gap:6px;cursor:pointer}
.roomies .pet-settings input{margin:0;accent-color:#89e5ca;min-width:0}
.roomies .pet-settings input[type=range]{flex:1;width:80px}
.roomies .pet-options{display:flex;flex-wrap:wrap;gap:10px 14px;margin:14px 0;font-size:12px}
.roomies .pet-look{transform:translate(var(--look-x,0),var(--look-y,0));transition:transform .12s}
.roomies .still .kitten *{transition:none}
.roomies .line.pet-actions,.roomies .pet-demo .line{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:5px}
.roomies .pet-demo{margin:10px 0;color:#a5dcdb;font-size:12px}
.roomies .pet-demo summary{cursor:pointer}
.roomies .pet-demo .line{grid-template-columns:repeat(3,minmax(0,1fr))}
.roomies .pet-demo button{padding:6px 3px}
.roomies .pet-actions button{flex-wrap:wrap;white-space:normal;line-height:1.25}
`;
