export const petStyle = `
    .roomies .swatches button{padding:4px;flex:0;border-radius:50%}
    .roomies .swatches span{display:block;width:21px;height:21px;border-radius:50%}
.roomies .pet-garden{height:clamp(205px,32vh,292px);isolation:isolate;background:linear-gradient(160deg,#afdeda,#f5edcf 78%);user-select:none}
.roomies .pet-garden:before,.roomies .pet-garden:after{content:"";position:absolute;left:-25%;width:150%;height:55%;border-radius:50%;bottom:-29%;background:#98cab4;transform:rotate(7deg);z-index:-1}
.roomies .pet-garden:after{bottom:-36%;background:#75b99e;transform:rotate(-8deg)}
.roomies .pet-garden.night{background:radial-gradient(1.5px 1.5px at 10% 20%,#fff,transparent),radial-gradient(2px 2px at 73% 32%,#fff,transparent),linear-gradient(155deg,#2f3966,#947ca3)}
.roomies .night:before{background:#495979}
.roomies .night:after{background:#32445f}
.roomies .pet-orb{position:absolute;left:9%;top:12%;width:38px;height:38px;border-radius:50%;background:#fff2bd;box-shadow:0 0 26px #fff8d1}
.roomies .night .pet-orb{background:#fff6d8;box-shadow:0 0 22px #fff9cc44}
.roomies button.pet-light,.roomies button.pet-light[aria-pressed=true]{position:absolute;right:9px;top:9px;background:#1b23355c;color:white;border:0;border-radius:50%;padding:8px}
.roomies button.pet-light:hover{background:#1b23359f}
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
.roomies .pet-invisible,.roomies .pet-lids{opacity:0}
.roomies .pet-head{animation:roomiesBreathe 2.5s infinite ease-in-out}
.roomies .sleep .pet-head{transform:translateY(12px);animation:none}
.roomies .heart .pet-head{animation:roomiesNuzzle 1s infinite ease-in-out}
.roomies .pet-tail{transform-origin:140px 176px;animation:roomiesSwing 2s infinite alternate ease-in-out}
.roomies .pet-blink{animation:roomiesBlink 4.3s infinite steps(1)}
.roomies .pet-lids{animation:roomiesLids 4.3s infinite steps(1)}
.roomies .toy .pet-paw,.roomies .working .pet-paw{animation:roomiesTap .32s infinite alternate ease-in-out}
.roomies .pet-toy{animation:roomiesBall 1.05s infinite ease-in-out}
.roomies .still .kitten *{animation:none;transition:none}
@keyframes roomiesBreathe{50%{transform:translateY(3px)}}
@keyframes roomiesNuzzle{25%{transform:translateX(5px)}75%{transform:translateX(-5px)}}
@keyframes roomiesSwing{from{transform:rotate(-5deg)}to{transform:rotate(7deg)}}
@keyframes roomiesBlink{0%,100%{opacity:1}96%{opacity:0}}
@keyframes roomiesLids{0%,100%{opacity:0}96%{opacity:1}}
@keyframes roomiesTap{to{transform:translateY(-12px)}}
@keyframes roomiesBall{0%,100%{transform:translate(0,0)}25%{transform:translate(33px,-32px)}50%{transform:translate(8px,0)}75%{transform:translate(-32px,-22px)}}
`;
