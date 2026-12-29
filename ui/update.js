// Asks GitHub which version is the newest, at most once a day. Nothing about this PC is part of the question.
// It only tells: the download page opens in the browser, and nothing is downloaded or installed by itself.
const FEED='https://api.github.com/repos/rezamans/Windows-Optimizer/releases?per_page=10';
const kept=()=>{try{return JSON.parse(localStorage.getItem('update')||'{}')||{}}catch{return {}}};
const keepUpd=o=>{try{localStorage.setItem('update',JSON.stringify({...kept(),...o}))}catch{/* asked again next time */}};
const updOn=()=>kept().off!==true;
const parts=v=>/^v?(\d{1,4})\.(\d{1,4})\.(\d{1,4})$/.exec(String(v))?.slice(1).map(Number);
const newer=(a,b)=>{const x=parts(a),y=parts(b);if(!x||!y)return false;for(let i=0;i<3;i++)if(x[i]!==y[i])return x[i]>y[i];return false};
const newest=l=>(Array.isArray(l)?l:[]).filter(r=>r&&!r.draft&&parts(r.tag_name)).map(r=>r.tag_name.replace(/^v/,'')).reduce((a,b)=>!a||newer(b,a)?b:a,'');
const feed=async()=>{if(!T&&!window.TEST_FEED)return SAMPLE.releases();
 const r=await fetch(FEED,{cache:'no-store',credentials:'omit',referrerPolicy:'no-referrer',headers:{Accept:'application/vnd.github+json'},signal:AbortSignal.timeout(10000)});
 if(!r.ok)throw Error(r.status===403||r.status===429?'GitHub allows only a number of questions an hour from one network. Try again later':'GitHub answered with error '+r.status);return r.json()};
/* the newer version, or '' */
const lookUpd=async force=>{const k=kept();if(!force&&(!updOn()||ro))return '';
 if(force||!(Date.now()-k.at<864e5)||k.at>Date.now()){keepUpd({at:Date.now()});const v=newest(await feed());if(!v)throw Error('GitHub lists no version');keepUpd({v})}
 const v=kept().v;return newer(v,ver)?v:''};
const updCard=()=>{const v=kept().v,n=newer(v,ver);return `<section class="card gap" id="up"><div class="top"><div><h2>${n?`Version ${e(v)} is available`:'Updates'}</h2><p class="dim">${n?`You have ${e(ver)}. Download the installer from the page, open it and click Update. There is no need to uninstall first, and your settings stay.`:'New versions come from GitHub.'}</p></div>${n?'<button class="btn" data-w="release">Get the update</button>':'<button class="btn q" id="un">Check now</button>'}</div><label class="opt"><input type="checkbox" id="ua" ${updOn()&&!ro?'checked':''} ${ro?'disabled':''}><span>Tell me when there is a new version<br><small class="dim">${ro?'Your organization manages this app, so it does not check by itself.':'Asks GitHub once a day. Nothing is downloaded or installed by itself.'}</small></span></label></section>`};
const drawUpd=()=>{const o=$('#up');if(o)o.outerHTML=updCard()};
document.addEventListener('click',async ev=>{const b=ev.target.closest('#un');if(!b)return;b.disabled=true;b.textContent='Checking…';
 try{const v=await lookUpd(true);toast(v?'Version '+v+' is available':'You have the newest version')}catch(x){toast('The check did not work: '+(x?.name==='TimeoutError'||x instanceof TypeError?'GitHub could not be reached':x.message),9000)}drawUpd()});
document.addEventListener('change',ev=>{if(ev.target.id==='ua'){keepUpd({off:!ev.target.checked});toast(ev.target.checked?'You will be told about new versions':'It no longer checks by itself')}});
