// The live map: every program is a planet around the processor. Size is memory; closer, warmer and quicker is more processor use.
// Light runs from a program to the processor it is using. Teal arcs around a program are its file activity.
// It draws 30 times a second at most, and not at all while paused or out of sight.
window.liveMap=(cv,pick,icon)=>{
const g=cv.getContext('2d'),calm=matchMedia('(prefers-reduced-motion: reduce)'),TAU=Math.PI*2,FONT='"Segoe UI Variable Text","Segoe UI",Inter,sans-serif';
let W=0,H=0,D=1,cx=0,cy=0,R0=70,sky=null,orbs=new Map(),icons=new Map(),rings=[],sel=null,hover=null,drag=null,raf=0,last=0,time=0,paused=false,dead=false,
 core={cpu:0,mem:0,bars:[]},want={cpu:0,mem:0,bars:[]};
const clamp=(v,a,b)=>Math.min(b,Math.max(a,v)),mix=(a,b,t)=>a+(b-a)*t;
/* heat: 0 is asleep, 1 is a quarter of the whole processor or more */
const heat=c=>Math.sqrt(clamp(c,0,25)/25);
const RAMP=[[0,[74,110,214]],[.22,[104,112,240]],[.42,[161,120,255]],[.65,[244,112,176]],[.85,[255,138,92]],[1,[255,92,84]]];
const tone=t=>{let i=1;while(i<RAMP.length-1&&t>RAMP[i][0])i++;const [a,A]=RAMP[i-1],[b,B]=RAMP[i],k=clamp((t-a)/(b-a),0,1);return A.map((v,j)=>mix(v,B[j],k))};
const css=(c,a=1)=>`rgba(${c[0]|0},${c[1]|0},${c[2]|0},${a})`,lift=(c,k)=>c.map(v=>mix(v,255,k)),sink=(c,k)=>c.map(v=>v*k);
const sheet=(w,h,f)=>{const c=document.createElement('canvas');c.width=Math.ceil(w*D);c.height=Math.ceil(h*D);const q=c.getContext('2d');q.scale(D,D);f(q);return c};
const seed=s=>{let h=2166136261;for(const c of s)h=Math.imul(h^c.charCodeAt(),16777619);return (h>>>0)/4294967296};

/* the backdrop is painted once for each window size */
const backdrop=()=>sheet(W,H,q=>{
 const b=q.createRadialGradient(cx,cy,0,cx,cy,Math.hypot(W,H)*.55);b.addColorStop(0,'#1C2148');b.addColorStop(.42,'#131630');b.addColorStop(1,'#0A0B15');q.fillStyle=b;q.fillRect(0,0,W,H);
 for(const [x,y,r,c] of [[.16,.2,.5,[80,60,190]],[.88,.82,.55,[24,110,140]]]){const n=q.createRadialGradient(W*x,H*y,0,W*x,H*y,H*r);n.addColorStop(0,css(c,.2));n.addColorStop(1,css(c,0));q.fillStyle=n;q.fillRect(0,0,W,H)}
 q.lineWidth=1;for(const k of [.46,.72,.98]){const l=q.createLinearGradient(0,cy-H*k/2,W,cy+H*k/2);l.addColorStop(0,'rgba(140,160,255,.24)');l.addColorStop(.5,'rgba(140,160,255,.05)');l.addColorStop(1,'rgba(101,226,220,.22)');q.strokeStyle=l;q.beginPath();q.ellipse(cx,cy,(W/2-34)*k,(H/2-34)*k,0,0,TAU);q.stroke()}});

/* a glass sphere, lit from the upper left; painted once for each size and heat */
const sprite=o=>{const key=Math.round(o.r)+'|'+Math.round(o.t*24)+'|'+D;if(o.key===key)return o.img;o.key=key;
 const r=Math.round(o.r),t=Math.round(o.t*24)/24,c=tone(t),e=r*(1.3+.6*t)+8;o.e=e;
 return o.img=sheet(e*2,e*2,q=>{q.translate(e,e);
  let f=q.createRadialGradient(0,0,r*.8,0,0,e);f.addColorStop(0,css(c,.3+.4*t));f.addColorStop(.45,css(c,.09+.14*t));f.addColorStop(1,css(c,0));q.fillStyle=f;q.fillRect(-e,-e,e*2,e*2);
  q.beginPath();q.arc(0,0,r,0,TAU);f=q.createRadialGradient(-r*.36,-r*.42,r*.04,-r*.1,-r*.12,r*1.12);f.addColorStop(0,css(lift(c,.5)));f.addColorStop(.32,css(lift(c,.08)));f.addColorStop(.74,css(sink(c,.5)));f.addColorStop(1,css(sink(c,.24)));q.fillStyle=f;q.fill();
  q.save();q.clip();f=q.createRadialGradient(-r*.12,-r*.16,r*.72,0,0,r);f.addColorStop(0,css(lift(c,.3),0));f.addColorStop(.6,css(lift(c,.3),.1));f.addColorStop(1,css(lift(c,.45),.55));q.fillStyle=f;q.fillRect(-r,-r,r*2,r*2);
  q.translate(-r*.3,-r*.56);q.rotate(-.42);q.scale(1,.46);f=q.createRadialGradient(0,0,0,0,0,r*.52);f.addColorStop(0,'rgba(255,255,255,.5)');f.addColorStop(1,'rgba(255,255,255,0)');q.fillStyle=f;q.fillRect(-r*3,-r*3,r*6,r*6);q.restore();
  f=q.createLinearGradient(-r,-r,r,r);f.addColorStop(0,'rgba(255,255,255,.75)');f.addColorStop(.5,css(lift(c,.3),.25));f.addColorStop(1,css(lift(c,.5),.6));q.strokeStyle=f;q.lineWidth=1.2;q.beginPath();q.arc(0,0,r-.6,0,TAU);q.stroke()})};

/* --- movement --- */
const reach=o=>[W/2-o.r-14,H/2-o.r-26];
const sizes=()=>{const v=[...orbs.values()].filter(o=>!o.gone),top=Math.min(W,H)*.145,sum=v.reduce((a,o)=>a+Math.max(o.mb,1),0)||1,s=Math.sqrt(W*H*.17/Math.PI/sum);for(const o of v)o.R=clamp(Math.sqrt(Math.max(o.mb,1))*s,15,top)};
const move=dt=>{const v=[...orbs.values()];
 for(const o of v){const k=1-Math.exp(-dt*3.2);o.t+=(heat(o.cpu)-o.t)*k;o.s+=((o.gone?0:1)-o.s)*(1-Math.exp(-dt*(o.gone?7:4)));o.r=Math.max(1,mix(o.r,o.R,k));
  const on=!sel&&!hover||o.id===sel||o.id===hover;o.a+=((on?1:sel?.26:.62)-o.a)*(1-Math.exp(-dt*9));
  if(o===drag)continue;
  const [rx,ry]=reach(o),x=(o.x-cx)/rx,y=(o.y-cy)/ry,at=Math.hypot(x,y)||.01,goal=mix(o.far,.4,o.t),th=Math.atan2(y,x)+(still()?0:(.012+.13*o.t)*dt),q=at+(goal-at)*(1-Math.exp(-dt*1.1));
  o.vx*=Math.exp(-dt*3);o.vy*=Math.exp(-dt*3);o.x=cx+Math.cos(th)*q*rx+o.vx*dt;o.y=cy+Math.sin(th)*q*ry+o.vy*dt}
 /* nobody overlaps: planets, their names, and the processor in the middle push each other apart */
 for(let n=0;n<4;n++){for(let i=0;i<v.length;i++){const a=v[i];if(a.gone)continue;for(let j=i+1;j<v.length;j++){const b=v[j];if(b.gone)continue;let dx=b.x-a.x,dy=(b.y-a.y)*.84,d=Math.hypot(dx,dy)||.01,m=a.r+b.r+24;if(!n&&d<m+130&&!a.gone&&!b.gone){/* a gentle long push spreads them over the whole orbit */const p=(m+130-d)*.0016*clamp(dt*30,0,2);if(a!==drag){a.x-=dx/d*p*8;a.y-=dy/d*p*8}if(b!==drag){b.x+=dx/d*p*8;b.y+=dy/d*p*8}}if(d<m){const p=(m-d)/d*.5,A=a===drag?0:b===drag?2:2*b.r/(a.r+b.r),B=2-A;a.x-=dx*p*A*.5;a.y-=dy*p*A*.5;b.x+=dx*p*B*.5;b.y+=dy*p*B*.5}}}
  for(const o of v){if(o===drag)continue;const dx=o.x-cx,dy=o.y-cy,d=Math.hypot(dx,dy)||.01,m=R0+46+o.r;if(d<m){o.x=cx+dx/d*m;o.y=cy+dy/d*m}o.x=clamp(o.x,o.r+12,W-o.r-12);o.y=clamp(o.y,o.r+12,H-o.r-30)}}
 for(const o of v)if(o.gone&&o.s<.02)orbs.delete(o.id);
 const k=1-Math.exp(-dt*4);core.cpu+=(want.cpu-core.cpu)*k;core.mem+=(want.mem-core.mem)*k;core.bars=want.bars.map((b,i)=>mix(core.bars[i]??0,b,k));
 for(const r of rings)r.t+=dt;rings=rings.filter(r=>r.t<1.1)};

/* --- drawing --- */
const bow=(o,u)=>{const dx=cx-o.x,dy=cy-o.y,d=Math.hypot(dx,dy)||1,x0=o.x+dx/d*(o.r+4),y0=o.y+dy/d*(o.r+4),x2=cx-dx/d*(R0+30),y2=cy-dy/d*(R0+30),x1=(x0+x2)/2-dy*.13,y1=(y0+y2)/2+dx*.13,a=(1-u)*(1-u),b=2*u*(1-u),c=u*u;return [a*x0+b*x1+c*x2,a*y0+b*y1+c*y2,x0,y0,x1,y1,x2,y2]};
const links=()=>{g.lineCap='round';for(const o of orbs.values()){if(o.cpu<.4&&o.t<.12||o.s<.5)continue;const p=bow(o,0),c=lift(tone(o.t),.2),A=o.a*o.s,l=g.createLinearGradient(p[2],p[3],p[6],p[7]);l.addColorStop(0,css(c,(.1+.55*o.t)*A));l.addColorStop(1,css(c,.05*A));g.strokeStyle=l;g.lineWidth=1+1.6*o.t;g.beginPath();g.moveTo(p[2],p[3]);g.quadraticCurveTo(p[4],p[5],p[6],p[7]);g.stroke();
  const n=1+Math.round(o.t*5);for(let i=0;i<n;i++){const u=(time*(.16+.4*o.t)+i/n+o.k)%1,f=Math.sin(u*Math.PI)*A;for(let j=0;j<4;j++){const [x,y]=bow(o,Math.max(0,u-j*.018));g.fillStyle=css(lift(c,.45),f*(1-j*.24));g.beginPath();g.arc(x,y,(1.5+1.7*o.t)*(1-j*.17),0,TAU);g.fill()}}}};
const mark=(o,s)=>{const i=icons.get(o.id);if(i){g.drawImage(i,o.x-s/2,o.y-s/2,s,s);return}g.font=`600 ${Math.round(s*.72)}px ${FONT}`;g.fillStyle='rgba(255,255,255,.94)';g.fillText(o.id.replace(/[^\p{L}\p{N}]/gu,'').charAt(0).toUpperCase()||'?',o.x,o.y+s*.03)};
const planet=o=>{if(o.s<=0)return;const img=sprite(o),k=o.s*(o.id===hover&&!drag?1.04:1),e=o.e*k*o.r/Math.round(o.r||1);g.globalAlpha=o.a*clamp(o.s*1.6,0,1);g.drawImage(img,o.x-e,o.y-e,e*2,e*2);
 if(o.s>.4)mark(o,clamp(o.r*.68,15,50)*o.s);
 if(o.io>2e4){const w=clamp(Math.log10(o.io/2e4)/3,0,1),r=o.r+6,z=still()?0:o.spin;g.strokeStyle='#65E2DC';g.lineWidth=1.6+1.4*w;g.globalAlpha*=.55+.45*w;for(let i=0;i<3;i++){const a=z+i*TAU/3;g.beginPath();g.arc(o.x,o.y,r,a,a+.45+.9*w);g.stroke()}}
 if(o.id===sel){g.globalAlpha=1;g.strokeStyle='#FFFFFF';g.lineWidth=2;g.beginPath();g.arc(o.x,o.y,o.r+11,0,TAU);g.stroke()}g.globalAlpha=1};
const names=()=>{g.textBaseline='middle';g.lineJoin='round';const put=[];
 for(const o of [...orbs.values()].sort((a,b)=>(b.id===sel||b.id===hover)-(a.id===sel||a.id===hover)||b.r-a.r)){if(o.s<.6)continue;const on=o.id===sel||o.id===hover;g.font=`${on?600:500} 13px ${FONT}`;
  let n=o.id;const room=on?320:Math.max(104,o.r*2.1);if(g.measureText(n).width>room){while(n.length>3&&g.measureText(n+'…').width>room)n=n.slice(0,-1);n+='…'}
  if(o.cpu>=.1)n+=' '+o.cpu.toFixed(1)+'%';const w=g.measureText(n).width/2+4,x=clamp(o.x,w+4,W-w-4),y=o.y+o.r+(o.id===sel?25:o.io>2e4?20:17),b=[x-w,y-8,x+w,y+8];if(!on&&put.some(p=>b[0]<p[2]&&b[2]>p[0]&&b[1]<p[3]&&b[3]>p[1]))continue;put.push(b);
  g.globalAlpha=clamp(o.a*1.25,0,1)*o.s;g.lineWidth=4;g.strokeStyle='rgba(10,11,21,.82)';g.strokeText(n,x,y);g.fillStyle=on?'#FFFFFF':'#D5D8EE';g.fillText(n,x,y)}g.globalAlpha=1};
const heart=()=>{const t=heat(core.cpu/4*1.6),c=tone(t),r=R0,beat=still()?0:Math.sin(time*(1.4+3*t))*.5+.5;
 let f=g.createRadialGradient(cx,cy,r*.7,cx,cy,r*(2.3+.25*beat));f.addColorStop(0,css(c,.5));f.addColorStop(.4,css(c,.15));f.addColorStop(1,css(c,0));g.fillStyle=f;g.beginPath();g.arc(cx,cy,r*2.6,0,TAU);g.fill();
 f=g.createRadialGradient(cx-r*.3,cy-r*.4,r*.1,cx,cy,r);f.addColorStop(0,'#2A2F5C');f.addColorStop(.6,'#151831');f.addColorStop(1,'#0B0C18');g.fillStyle=f;g.beginPath();g.arc(cx,cy,r,0,TAU);g.fill();
 /* memory in use: the thin ring */
 g.lineCap='round';g.lineWidth=4;g.strokeStyle='rgba(255,255,255,.1)';g.beginPath();g.arc(cx,cy,r-7,0,TAU);g.stroke();g.strokeStyle=core.mem>90?'#FFB86B':'#65E2DC';g.beginPath();g.arc(cx,cy,r-7,-TAU/4,-TAU/4+TAU*clamp(core.mem,0,100)/100);g.stroke();
 /* one bar for each logical processor */
 const n=core.bars.length;if(n){const gap=n>24?.02:.05,w=TAU/n;core.bars.forEach((b,i)=>{const a=-TAU/4+i*w+gap,z=a+w-gap*2,h=3+25*clamp(b,0,100)/100;for(const [q,s] of [[28,'rgba(140,160,255,.09)'],[h,css(lift(tone(clamp(b/85,0,1)),.12))]]){g.beginPath();g.arc(cx,cy,r+6,a,z);g.arc(cx,cy,r+6+q,z,a,true);g.closePath();g.fillStyle=s;g.fill()}})}
 g.textAlign='center';g.textBaseline='middle';g.fillStyle='#FFFFFF';g.font=`600 ${Math.round(r*.52)}px "Segoe UI Variable Display",${FONT}`;g.fillText(Math.round(core.cpu)+'%',cx,cy-r*.12);
 g.font=`500 13px ${FONT}`;g.fillStyle='#C4C8E6';g.fillText('Processor',cx,cy+r*.24);g.fillStyle=core.mem>90?'#FFB86B':'#7FE6E1';g.font=`600 12px ${FONT}`;g.fillText('RAM '+Math.round(core.mem)+'%',cx,cy+r*.24+17)};
const draw=()=>{if(dead||!W)return;g.setTransform(1,0,0,1,0,0);g.drawImage(sky,0,0);g.setTransform(D,0,0,D,0,0);
 for(const r of rings){const u=r.t/1.1;g.strokeStyle=css(r.c,(1-u)*.7);g.lineWidth=2;g.beginPath();g.arc(r.x,r.y,r.r+u*46,0,TAU);g.stroke()}
 links();heart();g.textAlign='center';g.textBaseline='middle';for(const o of [...orbs.values()].sort((a,b)=>(a===drag)-(b===drag)))planet(o);names()};

/* --- time --- */
const still=()=>paused||calm.matches;
const tick=now=>{raf=0;if(dead||!cv.isConnected)return;const gone=now-last;
 if(gone>=30){last=now;const dt=Math.min(gone,60)/1000;time+=dt;for(const o of orbs.values())o.spin+=dt*(.5+clamp(Math.log10(Math.max(o.io,1)/2e4),0,3));move(dt);draw()}
 if(!still()&&!document.hidden)raf=requestAnimationFrame(tick)};
const run=()=>{if(!raf&&!dead&&!still()&&!document.hidden){last=performance.now();raf=requestAnimationFrame(tick)}};
const settle=()=>{for(let i=0;i<90;i++)move(.033);draw()};
const fresh=()=>still()?settle():run();
const size=()=>{const b=cv.getBoundingClientRect();if(!b.width||!b.height)return;const ox=cx,oy=cy,w=W,h=H;W=b.width;H=b.height;D=devicePixelRatio||1;cv.width=Math.round(W*D);cv.height=Math.round(H*D);cx=W/2;cy=H/2;R0=clamp(Math.min(W,H)*.115,54,86);
 for(const o of orbs.values()){if(w){o.x=cx+(o.x-ox)*W/w;o.y=cy+(o.y-oy)*H/h}}sky=backdrop();sizes();move(0);draw();fresh()};
const seen=()=>document.hidden?0:fresh();document.addEventListener('visibilitychange',seen);

/* --- pointer --- */
const spot=e=>{const b=cv.getBoundingClientRect();return [e.clientX-b.left,e.clientY-b.top]},at=(x,y)=>[...orbs.values()].filter(o=>!o.gone&&Math.hypot(o.x-x,o.y-y)<=o.r+6).sort((a,b)=>Math.hypot(a.x-x,a.y-y)-Math.hypot(b.x-x,b.y-y))[0]||null;
let down=null;
cv.onpointerdown=e=>{const [x,y]=spot(e),o=at(x,y);down={x,y,o,moved:false,t:performance.now()};if(o)cv.setPointerCapture(e.pointerId)};
cv.onpointermove=e=>{const [x,y]=spot(e);if(down?.o&&(down.moved||Math.hypot(x-down.x,y-down.y)>5)){down.moved=true;drag=down.o;const n=performance.now(),dt=Math.max(8,n-down.t)/1000;drag.vx=mix(drag.vx,(x-drag.x)/dt,.4);drag.vy=mix(drag.vy,(y-drag.y)/dt,.4);down.t=n;drag.x=x;drag.y=y;cv.style.cursor='grabbing';if(still()){move(.033);draw()}return}
 const h=at(x,y)?.id??null;if(h!==hover){hover=h;cv.style.cursor=h?'pointer':'';if(still())settle()}};
const drop=()=>{if(drag){const v=Math.hypot(drag.vx,drag.vy),k=v>900?900/v:1;drag.vx*=k;drag.vy*=k}drag=null;cv.style.cursor=''};
cv.onpointerup=()=>{const d=down;down=null;const was=d?.moved;drop();if(d&&!was)pick(d.o?.id??null);if(still())settle()};cv.onpointercancel=()=>{down=null;drop()};cv.onpointerleave=()=>{if(!down){hover=null;if(still())settle()}};
const ro=new ResizeObserver(size);ro.observe(cv);

const load=async id=>{if(!icon||icons.has(id))return;icons.set(id,null);try{const b=new Uint8ClampedArray(await icon(id));if(b.length!==16384)return;const c=document.createElement('canvas');c.width=c.height=64;c.getContext('2d').putImageData(new ImageData(b,64,64),0,0);icons.set(id,c);if(still())draw()}catch{/* the first letter stands in */}};
return {
 /* one reading: {cpu,cores,free_mb,total_mb,apps:[{app,cpu,mb,io}]} */
 set(d){if(!W)size();want={cpu:+d.cpu,mem:100*(1-d.free_mb/d.total_mb),bars:d.cores.map(Number)};const first=!orbs.size,ids=new Set;let i=0;
  for(const a of d.apps){if(a.app==='Other programs')continue;ids.add(a.app);const o=orbs.get(a.app);if(o){Object.assign(o,{cpu:+a.cpu,mb:+a.mb,io:+a.io,gone:false});continue}
   const k=seed(a.app),th=i++*2.39996+(first?0:k*TAU),far=.74+.24*k,n={id:a.app,cpu:+a.cpu,mb:+a.mb,io:+a.io,k,far,t:heat(+a.cpu)*(first?1:0),r:15,R:15,s:first?-.12*i:0,a:1,spin:k*TAU,vx:0,vy:0,x:cx+Math.cos(th)*W*.4*far,y:cy+Math.sin(th)*H*.4*far};orbs.set(a.app,n);load(a.app);if(!first)rings.push({x:n.x,y:n.y,r:15,t:0,c:[101,226,220]})}
  for(const o of orbs.values())if(!ids.has(o.id)&&!o.gone){o.gone=true;rings.push({x:o.x,y:o.y,r:o.r,t:0,c:[255,138,92]});if(sel===o.id)sel=null}
  if(W){sizes();if(first){const s=[...orbs.values()].map(o=>o.s);for(const o of orbs.values())o.r=o.R;for(let n=0;n<60;n++)move(.033);if(!still())[...orbs.values()].forEach((o,n)=>o.s=s[n])}fresh()}},
 select(id){sel=id;if(still())settle()},
 pause(on){paused=on;if(!on)fresh()},
 stop(){dead=true;ro.disconnect();document.removeEventListener('visibilitychange',seen);cancelAnimationFrame(raf)}}};
