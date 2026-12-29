// Notices when the PC stays overloaded, tells the person, and helps. Nothing is closed or slowed without a click.
const LIMIT={mem:85,cpu:90},WAIT={mem:60e3,cpu:120e3};
const load={mem:null,cpu:null,since:{},at:0,told:0,kind:'',busy:false};
const tellOn=()=>{try{return localStorage.getItem('tell-load')!=='0'}catch{return true}};
const keepTell=on=>{try{localStorage.setItem('tell-load',on?'1':'0')}catch{/* it stays on */}};
/* background apps the person chose to close before are ticked the next time */
const usual=()=>{try{const l=JSON.parse(localStorage.getItem('close-usual')||'[]');return Array.isArray(l)?l:[]}catch{return []}};
const keepUsual=l=>{try{localStorage.setItem('close-usual',JSON.stringify(l.slice(-40)))}catch{/* nothing is ticked next time */}};
const box=document.body.appendChild(Object.assign(document.createElement('aside'),{id:'load',hidden:true}));box.setAttribute('role','status');
const calm=()=>{load.kind='';box.hidden=true;box.innerHTML=''};
const LOADED={mem:v=>[`Memory is ${v}% full`,'The PC gets slow when it runs out. See which apps can go.'],cpu:v=>[`The processor is at ${v}%`,'It has been this busy for two minutes. See what uses it.']};
const notice=(kind,v)=>{load.kind=kind;load.told=Date.now();const [t,p]=LOADED[kind](v);
 box.innerHTML=`<h2>${t}</h2><p class="dim">${p}</p><div class="act"><button class="btn q" id="ln">Not now</button><button class="btn" id="lo">Help me</button></div>`;box.hidden=false;
 if(!document.hasFocus())call('warnLoad',{memory:kind==='mem',percent:v}).catch(()=>{/* the box is there when the person returns */})};
/* with every reading: an average over about half a minute, so a short peak does not count */
const watchLoad=(m,now=Date.now())=>{const dt=now-load.at;load.at=now;if(!(dt>0&&dt<18e4)){load.mem=m.mem;load.cpu=m.cpu;load.since={};return}
 for(const k of ['mem','cpu']){load[k]+=(m[k]-load[k])*(1-Math.exp(-dt/3e4));if(load[k]>=LIMIT[k])load.since[k]??=now;else{if(load.kind===k&&load[k]<LIMIT[k]-5)calm();delete load.since[k]}}
 if(ro||load.kind||load.busy||dlg.open||!tellOn()||load.told&&now-load.told<18e5)return;
 const k=['mem','cpu'].find(k=>load.since[k]&&now-load.since[k]>=WAIT[k]);if(k)notice(k,Math.round(load[k]))};
const helpLoad=async kind=>{if(dlg.open||load.busy||ro)return;calm();load.busy=true;try{await helpNow(kind)}catch(x){toast(String(x?.message||x),9000)}finally{load.busy=false}};
const helpNow=async kind=>{toast('Looking at what is running…',20000);const [s,p]=await Promise.all([call('memory'),call('procs')]);toast('');
 const use=new Map;for(const x of p)use.set(x.app,(use.get(x.app)||0)+x.cpu);
 const mine=s.apps.filter(a=>!a.lock),cpu=kind==='cpu',before=usual(),of=a=>use.get(a.app)||0,part=Math.round((1-s.free_mb/s.total_mb)*100);
 const l=(cpu?mine.filter(a=>of(a)>=2&&!held.some(h=>h.app===a.app)).sort((a,b)=>of(b)-of(a)):mine.filter(a=>a.mb>=100)).slice(0,8);
 const top=p.filter(x=>x.lock).sort((a,b)=>b.cpu-a.cpu)[0];
 const row=(a,i)=>`<label class="row"><input type="checkbox" data-l="${i}" ${cpu?a.windows?'':'checked':!a.windows&&before.includes(a.app)?'checked':''}>${ico(a.app)}<div><h3>${e(a.title||a.app)}</h3><p>${e(why(a))}</p></div><strong class="num">${cpu?pc(of(a),0):gb(a.mb)}</strong></label>`;
 const body=cpu?`<p class="dim">${l.length?'Ticked apps are slowed down, so the app you work in goes first. Nothing closes, and you can set them back on the Processes page.':'No app of yours keeps the processor busy now.'}</p>${top&&top.cpu>=10?`<p class="warn">${e(top.title||top.app)} uses ${pc(top.cpu)}. It belongs to Windows or a protected program, so it is left alone. That usually ends by itself.</p>`:''}`
  :`<p class="dim">Memory that idle apps do not use is freed. Tick the apps you do not need now, and they close too.</p>`;
 const note=cpu||!l.length?'':'<p class="dim">Apps with a window are asked to close and can offer to save. Background apps end at once.</p>';
 const go=ask(cpu?'Calm the processor':`Memory is ${part}% full`,body+`<div class="lds">${l.map(row).join('')}</div>`+note,cpu&&!l.length?'OK':cpu?'Slow down':'Optimize');dlg.className='wide';icons();if(!await go||cpu&&!l.length)return;
 const on=[...dlg.querySelectorAll('[data-l]:checked')].map(x=>l[+x.dataset.l]),open=[];let done=0;
 if(cpu){for(const a of on){toast('Slowing down '+(a.title||a.app)+'…',20000);try{await call('holdApp',{app:a.app,mode:'save'});done++}catch{open.push(a.title||a.app)}}held=await call('heldApps').catch(()=>held);
  toast(!on.length?'Nothing was ticked, so nothing changed':`${done} app${done===1?' is':'s are'} slowed down${open.length?'. Not possible for '+open.join(', '):''}`,9000);return}
 const bg=l.filter(a=>!a.windows),was=new Set(before);for(const a of bg)on.includes(a)?was.add(a.app):was.delete(a.app);keepUsual([...was]);
 for(const a of on){const n=a.title||a.app;toast('Closing '+n+'…',20000);try{if(a.windows){await call('closeApp',{app:a.app})?done++:open.push(n)}else{const t=p.filter(x=>x.app===a.app).map(x=>({pid:x.pid,started:x.started})),r=await call('end',{targets:t,admin:false});r.refused.length?open.push(n):done++}}catch{open.push(n)}}
 toast('Freeing memory…',20000);await call('free',{auto:false});const now=await call('memory');
 toast(`${gb(now.free_mb)} is available now, before it was ${gb(s.free_mb)}.${done?` ${done} app${done>1?'s':''} closed.`:''}${open.length?` Still open: ${open.join(', ')}.`:''}`,12000);await loadMemory(true)};
const loadCard=()=>`<section class="card gap" id="lc"><div class="row"><div><h3>Tell me when the PC is overloaded</h3><p>When memory stays above ${LIMIT.mem}% for a minute, or the processor above ${LIMIT.cpu}% for two. At most every 30 minutes, while this app is open or minimized. It always asks before it closes or slows anything.</p></div><input class="sw" type="checkbox" id="lt" aria-label="Tell me when the PC is overloaded" ${tellOn()&&!ro?'checked':''} ${ro?'disabled':''}></div>${ro?'':'<div class="act2"><button class="btn q" id="lm">Optimize memory now</button><button class="btn q" id="lp">Calm the processor now</button></div>'}</section>`;
document.addEventListener('click',v=>{const b=v.target.closest('#ln,#lo,#lm,#lp');if(!b)return;if(b.id==='ln'){load.told=Date.now()+54e5;calm();toast('It stays quiet for two hours')}else helpLoad(b.id==='lo'?load.kind:b.id==='lp'?'cpu':'mem')});
document.addEventListener('change',v=>{if(v.target.id==='lt'){keepTell(v.target.checked);if(!v.target.checked)calm()}});
