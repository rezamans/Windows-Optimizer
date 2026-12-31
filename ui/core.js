// The shell around every page: commands, live strip, navigation, quick search, status line.
// Each name is a Rust command in src-tauri/src/main.rs. In a plain browser sample.js answers instead.
// A failed command shows an error, never sample numbers.
const CMD={metrics:'get_metrics',tweaks:'list_tweaks',apply:'apply_tweaks',junk:'scan_junk',clean:'clean_junk',startup:'list_startup',setStartup:'set_startup',procs:'list_processes',detail:'process_detail',version:'get_version',reset:'reset_tweak',end:'end_process',drivers:'list_drivers',offered:'check_drivers',open:'open_page',facts:'get_facts',service:'run_service',explorer:'restart_explorer',uninstall:'uninstall_app',userStep:'user_step',addUser:'add_user',dropProfile:'remove_profile',backup:'backup_profile',folder:'pick_folder',getDrivers:'install_drivers',catalog:'search_catalog',tool:'open_tool',sysTool:'open_sysinternals',memory:'get_memory',decrypt:'turn_off_encryption',recoveryKey:'find_recovery_key',defender:'run_defender',windowsFiles:'check_windows',point:'make_restore_point',searchOn:'turn_on_search',free:'free_memory',warnLoad:'warn_load',heldApps:'held_apps',holdApp:'hold_app',measureDisk:'measure_disk',followHeld:'follow_held',switchTask:'switch_task',pickIso:'pick_iso',closeApp:'close_app',history:'list_history',undo:'undo_action',locked:'is_read_only',live:'get_live',icon:'get_icon',ports:'list_ports',holders:'file_holders',pick:'pick_file'};
const T=window.__TAURI__?.core;
const call=async(k,a={})=>{if(!T)return structuredClone(await window.SAMPLE[k](a));return T.invoke(CMD[k],a)};
const $=s=>document.querySelector(s),$$=s=>[...document.querySelectorAll(s)],view=$('#view'),dlg=$('#dlg');
const e=s=>String(s??'').replace(/[&<>"']/g,c=>'&#'+c.charCodeAt()+';');
/* sizes follow Windows: 1 KB is 1024 bytes */
const gb=mb=>mb>=1000?(mb/1024).toFixed(1)+' GB':mb>=10||!mb?Math.round(mb)+' MB':(+mb).toFixed(1)+' MB';
const bytes=b=>{let i=0;while(b>=1000&&i<4){b/=1024;i++}return (i<2||b>=100?Math.round(b):b.toFixed(1))+' '+['B','KB','MB','GB','TB'][i]};
const rate=b=>bytes(+b||0)+'/s',bits=b=>{b=(+b||0)*8;return b>=1e9?(b/1e9).toFixed(2)+' Gbps':b>=1e5?(b/1e6).toFixed(b>=1e8?0:1)+' Mbps':Math.round(b/1e3)+' Kbps'},pc=(v,d=0)=>(+v).toFixed(d)+'%';
const clock=t=>new Date(t).toLocaleTimeString([],{hour:'2-digit',minute:'2-digit',second:'2-digit'});
const lasted=s=>{const d=Math.floor(s/86400),h=Math.floor(s%86400/3600),m=Math.floor(s%3600/60);return d?`${d} d ${h} h`:h?`${h} h ${m} min`:`${m} min`};
let tt;const toast=(m,ms=3500)=>{$('#toast').textContent=m;clearTimeout(tt);tt=setTimeout(()=>$('#toast').textContent='',ms)};
const ask=(title,body,yes)=>new Promise(r=>{dlg.className='';dlg.innerHTML=`<h2>${e(title)}</h2>${body}<div class="act">${yes==='OK'?'':'<button class="btn q" value="">Cancel</button>'}<button class="btn" value="1">${e(yes)}</button></div>`;dlg.returnValue='';dlg.querySelectorAll('button').forEach(b=>b.onclick=()=>dlg.close(b.value));dlg.onclose=()=>r(!!dlg.returnValue);dlg.showModal()});
/* asks for a line of text; with `must` the button works only when exactly that was typed */
const askText=(title,body,label,yes,must='')=>new Promise(r=>{dlg.className='';dlg.innerHTML=`<form><h2>${e(title)}</h2>${body}<label class="lbl">${e(label)}<input class="in" id="dt" autocomplete="off" spellcheck="false" maxlength="260"></label><div class="act"><button type="button" class="btn q">Cancel</button><button class="btn" disabled>${e(yes)}</button></div></form>`;const i=dlg.querySelector('input'),ok=dlg.querySelector('.btn:not(.q)');dlg.returnValue='';i.oninput=()=>ok.disabled=must?i.value.trim()!==must:!i.value.trim();dlg.querySelector('.q').onclick=()=>dlg.close('');dlg.querySelector('form').onsubmit=v=>{v.preventDefault();if(!ok.disabled)dlg.close(i.value.trim())};dlg.onclose=()=>r(dlg.returnValue||null);dlg.showModal();i.focus()});
const head=(t,p,x='')=>`<header><div><h1>${t}</h1>${p?`<p>${p}</p>`:''}</div>${x?`<div class="tools">${x}</div>`:''}</header>`;
const svg=d=>`<svg viewBox="0 0 24 24" aria-hidden="true"><path d="${d}"/></svg>`;

/* --- pages --- */
const I={home:'M4 4h7v7H4zM13 4h7v4h-7zM13 11h7v9h-7zM4 14h7v6H4z',map:'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6M19.5 6.5C22 9 17 14.5 12 17S2.5 20 4.5 17.5 7 9.5 12 7s6-2 7.500-.5'.replace('.500','.5'),processes:'M4 6h16M4 12h16M4 18h10',performance:'M3 13h4l3-8 4 14 3-6h4',
 disks:'M4 6h16v12H4zM4 13h16M16.500 15.5h.01'.replace('.500','.5'),cpu:'M7 7h10v10H7zM10 3v4M14 3v4M10 17v4M14 17v4M3 10h4M3 14h4M17 10h4M17 14h4',hardware:'M4 5h16v11H4zM9 20h6M12 16v4',drivers:'M12 3v11M8 10l4 4 4-4M5 20h14',
 apps:'M5 5h5v5H5zM14 5h5v5h-5zM5 14h5v5H5zM14 14h5v5h-5z',startup:'M12 3v9M7 6a8 8 0 1 0 10 0',tasks:'M5 6h14v14H5zM5 10h14M9 4v4M15 4v4M12 13v2.5l2 1',services:'M4 5h16v5H4zM4 14h16v5H4zM7 7.500h.01M7 16.500h.01'.replaceAll('.500','.5'),
 network:'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M4 12h16M12 4c5 5 5 11 0 16M12 4c-5 5-5 11 0 16',who:'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M15.5 15.5L21 21M8 10.5h5',users:'M12 4a4 4 0 1 0 0 8 4 4 0 0 0 0-8M4.5 20c1-4 4-6 7.500-6s6.500 2 7.500 6'.replaceAll('.500','.5'),events:'M12 4l9 16H3zM12 10v4M12 17h.01',
 optimize:'M13 3L5 14h6l-1 7 8-11h-6z',about:'M12 4a8 8 0 1 0 0 16 8 8 0 0 0 0-16M12 11v5M12 8h.01',security:'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6zM9 12l2 2 4-4',search:'M4 5h10M4 10h6M4 15h5M15 11a4 4 0 1 0 0 8 4 4 0 0 0 0-8M18 18l3 3',repair:'M14 6a4 4 0 0 0 5 5l-8.5 8.5a2.1 2.1 0 0 1-3-3L16 8M14 6l3-2 3 3-1 4',memory:'M4 8h16v8H4zM8 11v2M12 11v2M16 11v2M7 16v3M12 16v3M17 16v3',cleanup:'M5 7h14M9 7V4h6v3M7 7l1 13h8l1-13',history:'M4 12a8 8 0 1 0 3-6L4 8M4 4v4h4M12 8v4l3 2',find:'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13M15.5 15.5L21 21',close:'M6 6l12 12M18 6L6 18'};
/* [name in the menu, icon, [page, its tab]...]; a click opens the first page */
const NAV=[['Overview','home',['home','Overview']],['Speed up','optimize',['optimize','Optimize'],['memory','Memory']],['Processes','processes',['processes','List'],['map','Live map']],['Performance','performance',['performance','Performance']],['Storage','disks',['disks','Disks'],['cleanup','Cleanup']],['Apps','apps',['apps','Installed'],['startup','Startup'],['services','Services'],['tasks','Scheduled tasks']],['This PC','hardware',['hardware','Specifications'],['drivers','Drivers'],['network','Network']],['Repair','repair',['repair','Repair Windows'],['security','Security']],['IT tools','services',['users','Users'],['who','File or port in use'],['search','Search index'],['events','Events'],['sysinternals','Sysinternals']],['History','history',['history','History']],['About','about',['about','About']]];
const PAGES=NAV.flatMap(([g,,...p])=>p.map(([k,l])=>[k,p.length>1?l:g,p.length>1?g:'']));
const groupOf=k=>NAV.find(([,,...p])=>p.some(([x])=>x===k));
const markMenu=k=>{const [g,,...p]=groupOf(k),t=$('#tabs');$$('nav [data-v]').forEach(b=>b.dataset.v===p[0][0]?b.setAttribute('aria-current','page'):b.removeAttribute('aria-current'));$('nav [aria-current]').scrollIntoView({block:'nearest',inline:'nearest'});
 if(t.dataset.g!==g){t.dataset.g=g;t.hidden=p.length<2;t.innerHTML=p.length<2?'':p.map(([k,l])=>`<button data-v="${k}">${l}</button>`).join('')}for(const b of t.children)b.dataset.v===k?b.setAttribute('aria-current','page'):b.removeAttribute('aria-current')};
$('nav').innerHTML=`<div class="brand"><svg viewBox="0 0 32 32" aria-hidden="true"><circle cx="16" cy="16" r="5.5" fill="#A18BFF"/><ellipse cx="16" cy="16" rx="14" ry="6.5" transform="rotate(-28 16 16)" fill="none" stroke="#65E2DC" stroke-width="2"/><circle cx="27" cy="8.5" r="2.5" fill="#FF9E7A"/></svg><b>Windows Optimizer</b></div><button id="quick">${svg(I.find)}<span>Go to</span><kbd>Ctrl K</kbd></button>`+NAV.map(([g,i,[k]])=>`<button data-v="${k}">${svg(I[i])}${g}</button>`).join('');

/* --- live readings --- */
const N=90,hist=[];let M=null,ro=false,cur='home',ver='';
const C={cpu:'#8296FF',mem:'#B690FF',disk:'#FF9E7A',net:'#65E2DC',gpu:'#92E58A'};
const PART={
 cpu:{n:'Processor',big:m=>[Math.round(m.cpu),'%'],sub:m=>m.cores.length+' logical processors',of:[m=>m.cpu],max:100},
 mem:{n:'Memory',big:m=>[m.memUsed.toFixed(1),'GB'],sub:m=>`${Math.round(m.mem)}% of ${m.memTotal} GB`,of:[m=>m.mem],max:100},
 disk:{n:'Disks',big:m=>rate(m.read+m.write).split(' '),sub:m=>`Read ${rate(m.read)}, write ${rate(m.write)}`,of:[m=>m.read+m.write,m=>m.write],least:1e6},
 net:{n:'Network',big:m=>bits(Math.max(m.down,m.up)).split(' '),sub:m=>`In ${bits(m.down)}, out ${bits(m.up)}`,of:[m=>m.down,m=>m.up],least:1.25e5},
 gpu:{n:'Graphics',big:m=>m.gpu==null?['–','']:[Math.round(m.gpu),'%'],sub:m=>m.gpu==null?'Not reported by Windows':'Busiest engine',of:[m=>m.gpu??0],max:100}};
/* the highest reading in view, so a chart without a fixed scale can be read */
const peak=(k,f)=>{const m=i=>Math.max(0,...hist.map(PART[k].of[i]));return k==='net'?`Highest shown: in ${f(m(0))}, out ${f(m(1))}. Solid is receiving, dashed is sending.`:`Highest shown: ${f(m(0))}, writing ${f(m(1))}. Solid is both directions, dashed is writing.`};
/* one chart shape for the whole app: newest reading at the right edge */
const chart=(fs,c,max,least,w=300,h=60,src=hist)=>{const top=max||Math.max(least||1,...src.flatMap(m=>fs.map(f=>f(m))))*1.1;return fs.map((f,i)=>{const p=src.map((m,j)=>`${((N-src.length+j)/(N-1)*w).toFixed(1)},${(h-1-Math.min(1,Math.max(0,f(m))/top)*(h-4)).toFixed(1)}`);return p.length<2?'':i?`<polyline points="${p.join(' ')}" fill="none" stroke="${c}" stroke-opacity=".55" stroke-width="1.5" stroke-dasharray="3 3" vector-effect="non-scaling-stroke"/>`:`<polygon points="${p[0].split(',')[0]},${h} ${p.join(' ')} ${w},${h}" fill="${c}" fill-opacity=".14"/><polyline points="${p.join(' ')}" fill="none" stroke="${c}" stroke-width="1.8" stroke-linejoin="round" vector-effect="non-scaling-stroke"/>`}).join('')};
$('#strip').innerHTML=Object.keys(PART).map(k=>`<button data-v="performance" id="s-${k}"><span class="l"><i style="background:${C[k]}"></i>${PART[k].n}</span><strong></strong><small></small><svg viewBox="0 0 300 60" preserveAspectRatio="none" aria-hidden="true"></svg></button>`).join('');
const big=(k,m)=>{const [a,b]=PART[k].big(m);return `${e(a)}<em>${e(b)}</em>`};
const strip=()=>{for(const k in PART){const b=$('#s-'+k),p=PART[k];b.querySelector('strong').innerHTML=big(k,M);b.querySelector('small').textContent=p.sub(M);b.querySelector('svg').innerHTML=chart(p.of,C[k],p.max,p.least)}
 $('#stat').innerHTML=`<span><i class="dot"></i>${T?'Live':'Sample data'}</span><span>Processor <b>${pc(M.cpu)}</b></span><span>Memory <b${M.mem>90?' class="warn"':''}>${M.memUsed.toFixed(1)} of ${M.memTotal} GB</b></span><span>Drive C: <b>${M.diskFree} GB free</b></span><span class="end">Windows on for ${lasted(M.uptime)}</span>${ver?`<span>Version ${e(ver)}</span>`:''}${ro?'<span class="warn" title="An administrator set ReadOnly in HKLM\\Software\\Policies\\WindowsOptimizer">Read-only, set by your organization</span>':''}`};

/* --- program icons, asked for once each --- */
const ICONS=new Map();
const hue=s=>{let h=0;for(const c of s)h=(h*31+c.charCodeAt())%360;return h};
const ico=app=>{const i=ICONS.get(app);return i?`<i class="ic"><img src="${i}" alt=""></i>`:`<i class="ic no" data-ic="${e(app)}" style="--h:${hue(app)}">${e(app.charAt(0).toUpperCase())}</i>`};
const pixels=async app=>new Uint8ClampedArray(await call('icon',{app}));
let busyIcons=false;
const icons=async()=>{if(busyIcons)return;busyIcons=true;try{for(;;){const n=$$('[data-ic]').find(x=>!ICONS.has(x.dataset.ic));if(!n)break;const app=n.dataset.ic;ICONS.set(app,'');try{const b=await pixels(app);if(b.length===16384){const c=document.createElement('canvas');c.width=c.height=64;c.getContext('2d').putImageData(new ImageData(b,64,64),0,0);const u=c.toDataURL();ICONS.set(app,u);$$('[data-ic]').filter(x=>x.dataset.ic===app).forEach(x=>{x.outerHTML=`<i class="ic"><img src="${u}" alt=""></i>`})}}catch{/* the letter stays */}}}finally{busyIcons=false}};

/* --- a table that sorts, filters and keeps its place --- */
const tables={};
/* cols: [key, title, cell(row), {n: number column, sort: value(row), hide: on narrow windows}] */
const table=(id,cols,rows,o={})=>{const s=tables[id]??={by:o.by??cols[0][0],down:!!o.down},c=cols.find(c=>c[0]===s.by)||cols[0],v=c[3]?.sort||(r=>r[c[0]]);
 const r=[...rows].sort((a,b)=>{const x=v(a),y=v(b),d=typeof x==='number'?x-y:String(x).localeCompare(String(y),undefined,{numeric:true,sensitivity:'base'});return s.down?-d:d});if(o.keep)r.sort((a,b)=>(o.keep.get(a.id)??1e9)-(o.keep.get(b.id)??1e9));
 return `<table><thead><tr>${cols.map(([k,t,,p={}])=>`<th class="${p.n?'n':''} ${p.hide?'hide':''}" ${k===s.by?`aria-sort="${s.down?'descending':'ascending'}"`:''}><button data-sort="${id}|${k}|${p.n?1:0}">${t}</button>`).join('')}</thead><tbody>${r.slice(0,o.most||600).map(x=>`<tr${o.attr?' '+o.attr(x):''}>${cols.map(([,,f,p={}])=>`<td class="${p.n?'n':''} ${p.hide?'hide':''}">${f(x)}`).join('')}`).join('')||`<tr><td colspan="${cols.length}" class="dim">${o.none||'Nothing matches that search.'}`}</tbody></table>`};
const search=(id,label,v='')=>`<input id="${id}" class="in" type="search" placeholder="${label}" aria-label="${label}" value="${e(v)}">`;
const seg=(name,on,items)=>`<div class="seg" role="group">${items.map(([k,l])=>`<button data-seg="${name}|${k}" aria-pressed="${k===on}">${l}</button>`).join('')}</div>`;
const meter=(v,c,warn=90)=>`<span class="bar"><i style="width:${Math.min(100,Math.max(0,v)).toFixed(1)}%;background:${v>warn?'var(--warn)':c}"></i></span>`;

/* --- go to anything --- */
const palette=()=>{if(dlg.open)return;let at=0,hits=[];dlg.className='pal';dlg.innerHTML=`<input id="gq" type="search" placeholder="Page or running program" aria-label="Go to a page or a running program" autocomplete="off" spellcheck="false"><div id="gl"></div>`;
 const q=$('#gq'),l=$('#gl'),names=[...new Set((PROCS||[]).map(p=>p.app))];
 const draw=()=>{const s=q.value.trim().toLowerCase();hits=[...PAGES.filter(p=>(p[1]+' '+p[2]).toLowerCase().includes(s)).map(p=>({t:p[1],s:p[2],i:svg(I[p[0]]||I.home),go:()=>show(p[0])})),...(s?names.filter(n=>n.toLowerCase().includes(s)).slice(0,8).map(n=>({t:n,s:'Running program',i:ico(n),go:()=>{F.q=n;show('processes')}})):[])].slice(0,s?14:PAGES.length);at=Math.min(at,Math.max(0,hits.length-1));l.innerHTML=hits.map((h,i)=>`<button data-g="${i}" ${i===at?'aria-current="true"':''}>${h.i}<span>${e(h.t)}</span><small>${e(h.s)}</small></button>`).join('')||'<p class="dim">No page or program has that name.</p>';l.querySelector('[aria-current]')?.scrollIntoView({block:'nearest'})};
 const go=i=>{const h=hits[i];if(h){dlg.close();h.go();scrollTo(0,0)}};
 q.oninput=()=>{at=0;draw()};q.onkeydown=v=>{if(v.key==='ArrowDown'||v.key==='ArrowUp'){v.preventDefault();at=(at+(v.key==='ArrowDown'?1:-1)+hits.length)%(hits.length||1);draw()}if(v.key==='Enter'){v.preventDefault();go(at)}};
 l.onclick=v=>{const b=v.target.closest('[data-g]');if(b)go(+b.dataset.g)};dlg.onclose=null;draw();dlg.showModal();q.focus();if(!PROCS)call('procs').then(p=>{PROCS=p;for(const x of p)if(!names.includes(x.app))names.push(x.app)}).catch(()=>{})};
dlg.addEventListener('click',v=>{if(v.target===dlg)dlg.close()});
document.addEventListener('keydown',v=>{if((v.ctrlKey||v.metaKey)&&v.key.toLowerCase()==='k'){v.preventDefault();palette()}});
let PROCS=null;
/* page name -> html; ON: after it is shown; LIVE: with every reading */
const V={},ON={},LIVE={};
