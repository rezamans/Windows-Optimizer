// The live map: every program is a glass block. Ground area is memory, height and warmth are processor use, bare ground is free memory.
// It draws only while something moves, so an idle map costs nothing.
window.liveMap=(cv,pick)=>{
const N=10,still=matchMedia('(prefers-reduced-motion: reduce)'),g=cv.getContext('2d');
let blocks=new Map(),sel=null,hover=null,raf=0,order=[],faces=[],placed=0,k=1,ox=0,oy=0,dead=false;
/* squarified treemap: fills a rectangle with areas that stay close to square */
const pack=(items,x,y,w,d)=>{const out=[],sum=items.reduce((a,i)=>a+i.v,0);let rest=items.map(i=>({...i,a:i.v/sum*w*d}));
 while(rest.length){const side=Math.min(w,d),worst=r=>{const s=r.reduce((a,i)=>a+i.a,0);return Math.max(...r.map(i=>Math.max(side*side*i.a/(s*s),s*s/(side*side*i.a))))};
  let row=[rest[0]],n=1;while(n<rest.length&&worst([...row,rest[n]])<=worst(row))row.push(rest[n++]);
  const s=row.reduce((a,i)=>a+i.a,0),t=s/side;let p=0;
  for(const i of row){const l=i.a/t;out.push(w>=d?{...i,x,y:y+p,w:t,d:l}:{...i,x:x+p,y,w:l,d:t});p+=l}
  if(w>=d){x+=t;w-=t}else{y+=t;d-=t}rest=rest.slice(n)}return out};
const tall=c=>.18+4.6*Math.sqrt(Math.min(100,Math.max(0,c))/100);
const STOPS=[[0,[101,226,220]],[8,[161,139,255]],[35,[255,150,120]],[100,[255,92,92]]];
const tint=c=>{let i=1;while(i<STOPS.length-1&&c>STOPS[i][0])i++;const [a,A]=STOPS[i-1],[b,B]=STOPS[i],t=Math.min(1,Math.max(0,(c-a)/(b-a)));return A.map((v,j)=>v+(B[j]-v)*t)};
const P=(x,y,z)=>[ox+(x-y)*.866*k,oy+(x+y)*.5*k-z*k];
const poly=p=>{const q=new Path2D;p.forEach((c,i)=>i?q.lineTo(...c):q.moveTo(...c));q.closePath();return q};
/* back to front: a block that ends before another begins, on either axis, stands behind it */
const sortBlocks=()=>{const v=[...blocks.values()],E=.02,behind=(a,b)=>{const p=a.x+a.w<=b.x+E||a.y+a.d<=b.y+E,q=b.x+b.w<=a.x+E||b.y+b.d<=a.y+E;return p&&!q},left=new Set(v),out=[];
 while(left.size){let n=null;for(const a of left){let ok=true;for(const b of left)if(b!==a&&behind(b,a)){ok=false;break}if(ok){n=a;break}}n??=[...left].sort((a,b)=>a.x+a.y-b.x-b.y)[0];left.delete(n);out.push(n)}return out};
const size=()=>{const r=cv.getBoundingClientRect(),s=devicePixelRatio||1;cv.width=Math.round(r.width*s);cv.height=Math.round(r.height*s);g.setTransform(s,0,0,s,0,0);k=Math.min((r.width-24)/(N*1.732),(r.height-28)/(N+2.7));ox=r.width/2;oy=(r.height-(N+.3-2.4)*k)/2;draw()};
const draw=()=>{if(dead)return;const r=cv.getBoundingClientRect();g.clearRect(0,0,r.width,r.height);faces=[];
 const slab=[[P(0,N,-.3),P(N,N,-.3),P(N,N,0),P(0,N,0)],[P(N,0,-.3),P(N,N,-.3),P(N,N,0),P(N,0,0)],[P(0,0,0),P(N,0,0),P(N,N,0),P(0,N,0)]];
 ['#1D2036','#171A2C','#23273F'].forEach((c,i)=>{g.fillStyle=c;g.fill(poly(slab[i]))});
 g.strokeStyle='#30355470';g.lineWidth=1;for(let i=1;i<N;i++){g.beginPath();g.moveTo(...P(i,0,0));g.lineTo(...P(i,N,0));g.moveTo(...P(0,i,0));g.lineTo(...P(N,i,0));g.stroke()}
 for(const b of order){const m=.07,x=b.x+m,y=b.y+m,w=Math.max(.02,b.w-2*m),d=Math.max(.02,b.d-2*m),on=b.id===sel||b.id===hover;
  if(b.free){g.setLineDash([4,4]);g.strokeStyle='#6C7092';g.stroke(poly([P(x,y,0),P(x+w,y,0),P(x+w,y+d,0),P(x,y+d,0)]));g.setLineDash([]);continue}
  const h=b.h,[R,G,B]=tint(b.c),rgb=(s,a)=>`rgba(${Math.min(255,R*s)|0},${Math.min(255,G*s)|0},${Math.min(255,B*s)|0},${a})`,
   /* lit from the top: each face fades from its first point to its last */
   f=(p,s,a)=>{const q=poly(p),l=g.createLinearGradient(...p[2],...p[0]);l.addColorStop(0,rgb(s*1.18,a));l.addColorStop(1,rgb(s*.72,a*.86));g.fillStyle=l;g.fill(q);return q},dim=sel&&!on?.45:.92;
  const L=f([P(x,y+d,0),P(x+w,y+d,0),P(x+w,y+d,h),P(x,y+d,h)],.55,dim),Q=f([P(x+w,y,0),P(x+w,y+d,0),P(x+w,y+d,h),P(x+w,y,h)],.38,dim),T=f([P(x,y,h),P(x+w,y,h),P(x+w,y+d,h),P(x,y+d,h)],.9,dim);
  g.strokeStyle=on?'#FFFFFF':`rgba(255,255,255,${sel?.12:.28})`;g.lineWidth=on?2:1;g.stroke(T);if(on){g.stroke(L);g.stroke(Q)}faces.push([b.id,[T,L,Q]])}
 /* names last, so no block hides one */
 g.textAlign='center';g.textBaseline='middle';g.lineJoin='round';
 const taken=[];for(const b of [...order].sort((a,b)=>(b.id===sel||b.id===hover)-(a.id===sel||a.id===hover)||b.w*b.d-a.w*a.d)){const c=P(b.x+b.w/2,b.y+b.d/2,b.free?0:b.h),on=b.id===sel||b.id===hover,room=(b.w+b.d)*.866*k*.62;g.font='600 13px "Segoe UI Variable Text","Segoe UI",Inter,sans-serif';
  let s=b.id;const fits=g.measureText(s).width<=room&&Math.min(b.w,b.d)*k>20;if(!fits&&!on)continue;const hw=g.measureText(s).width/2+3,bx=[c[0]-hw,c[1]-9,c[0]+hw,c[1]+9];if(taken.some(t=>bx[0]<t[2]&&bx[2]>t[0]&&bx[1]<t[3]&&bx[3]>t[1]))continue;taken.push(bx);if(sel&&!on)g.globalAlpha=.55;
  g.lineWidth=4;g.strokeStyle='#0C0D16';g.fillStyle='#F0F0F8';g.strokeText(s,...c);g.fillText(s,...c);g.globalAlpha=1}};
const step=()=>{raf=0;if(dead||!cv.isConnected)return;let moving=false;for(const [id,b] of blocks){for(const p of ['x','y','w','d','h','c']){const t=b.to[p],n=still.matches?t:b[p]+(t-b[p])*.14;if(Math.abs(t-n)>.004){b[p]=n;moving=true}else b[p]=t}if(b.gone&&b.h<.02)blocks.delete(id)}
 order=sortBlocks();draw();if(moving)raf=requestAnimationFrame(step)};
const wake=()=>{if(!raf)raf=requestAnimationFrame(step)};
const at=e=>{const r=cv.getBoundingClientRect(),s=devicePixelRatio||1,x=(e.clientX-r.left)*s,y=(e.clientY-r.top)*s;for(let i=faces.length-1;i>=0;i--)if(faces[i][1].some(q=>g.isPointInPath(q,x,y)))return faces[i][0];return null};
cv.onpointermove=e=>{const h=at(e);if(h!==hover){hover=h;cv.style.cursor=h?'pointer':'';draw()}};cv.onpointerleave=()=>{hover=null;draw()};cv.onclick=e=>pick(at(e));
const ro=new ResizeObserver(size);ro.observe(cv);
return {
 /* apps: [{app,cpu,mb}], free: MB. The ground plan is redone at most every 10 seconds, so blocks do not dance. */
 set(apps,free){const ids=new Set(apps.map(a=>a.app)),same=apps.every(a=>blocks.has(a.app))&&[...blocks.values()].every(b=>b.free||b.gone||ids.has(b.id));
  if(!same||Date.now()-placed>1e4){placed=Date.now();const plan=pack([...apps.map(a=>({id:a.app,v:Math.max(a.mb,1)})),{id:'Free memory',v:Math.max(free,1),free:true}].sort((a,b)=>b.v-a.v),0,0,N,N);
   for(const b of blocks.values())if(!plan.some(p=>p.id===b.id)){b.gone=true;b.to={...b.to,h:0}}
   for(const p of plan){const to={x:p.x,y:p.y,w:p.w,d:p.d,h:0,c:0},b=blocks.get(p.id);if(b){b.gone=false;b.to={...b.to,...to,h:b.to.h,c:b.to.c}}else blocks.set(p.id,{id:p.id,free:p.free,...to,to})}}
  for(const a of apps){const b=blocks.get(a.app);if(b){b.to.h=tall(a.cpu);b.to.c=a.cpu}}wake()},
 select(id){sel=id;draw()},stop(){dead=true;ro.disconnect();cancelAnimationFrame(raf)}}};
