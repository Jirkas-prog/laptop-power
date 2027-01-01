'use strict';
const bridge = window.chrome.webview;
const send = id => bridge.postMessage(String(id));
let state, metric = 0, plot, pin, manualMetric = false, expanded = null;
const t = (cs,en) => state.cs ? cs : en;
const valid = Number.isFinite;
const num = (n,digits=2) => valid(n) ? n.toFixed(digits).replace('.',t(',','.')) : '—';
const unit = (n,u,digits=2) => valid(n) ? num(n,digits)+' '+u : '—';
const clamp = (n,a,b) => Math.max(a,Math.min(n,b));
const empty = text => `<div class="empty">${text}</div>`;
const stack = text => `<div class="stack">${text}</div>`;
const block = text => `<section class="card">${text}</section>`;
const download = () => B(14,'Export CSV','down');
const colors = ['var(--brand)','var(--good)','var(--warn)','var(--violet)'];
const labels = () => [
  [10,'pulse',t('Přehled spotřeby','Power overview')],
  [11,'chart',t('Historie měření','Measurement history')],
  [61,'compare',t('Porovnání testů','Compare tests')],
  [42,'all',t('Aplikace','Applications')],
  [12,'disk',t('Disky a úsporné stavy','Drives and power states')],
  [13,'gear',t('Nastavení','Settings')],
  [15,'help',t('Nápověda','User guide')]
];
const searchText = () => t('Hledat funkce a měření','Search features and readings');

// Preserve focus, scrolling, pointer state and CSS transitions across measurements.
function patch(old, next) {
  if (old.nodeName !== next.nodeName) { old.replaceWith(next); return; }
  if (old.nodeType === 3) {
    if (old.data !== next.data) old.data = next.data;
    return;
  }
  if (old.matches('.vline')) return;
  for (const a of [...old.attributes]) if (!next.hasAttribute(a.name)) old.removeAttribute(a.name);
  for (const a of next.attributes) if (old.getAttribute(a.name)!==a.value) old.setAttribute(a.name,a.value);
  const children = [...next.childNodes];
  for (const [i,n] of children.entries()) {
    if (old.childNodes[i]) patch(old.childNodes[i],n);
    else old.append(n);
  }
  while (old.childNodes.length>children.length) old.lastChild.remove();
}

function mount() {
  const name=t('Spotřeba notebooku','Laptop Power');
  $('#root').innerHTML=`<div class="app">
    <div class="navlogo"><img class="ic" src="data:image/png;base64,ICON_BYTES" alt=""><strong>${name}</strong></div>
    <div class="bar"><button class="mnav" data-a="menu" aria-label="${t('Navigace','Navigation')}">${icon('menu')}</button>
      <h2 class="toolname">${name}</h2><button class="search" data-a="search">${icon('search')}<span class="grow ellipsis">${searchText()}</span><kbd>Ctrl K</kbd></button>
      <span class="row state"></span>${I('menu',t('Všechny sekce','All sections'),'menu','ghost')}</div>
    <nav aria-label="${t('Hlavní navigace','Main navigation')}">${labels().map(([id,k,label],i)=>
      (i===3?'<div class="kicker"></div>':i===5?'<div class="spacer"></div>':'')+
      `<button data-a="${id}" class="navitem" title="${label}" aria-label="${label}">${icon(k)}<span class="navtitle">${label}</span></button>`).join('')}</nav>
    <main></main></div>`;
}

// Compute a time-weighted discharge average, resetting at any break in sampling.
function estimates(rows) {
  let first=0, area=0;
  return rows.map(([time,,gap,,,wh,,draw],i)=>{
    const prev=rows[i-1];
    if (!prev || gap || !valid(draw) || !valid(prev[7]) || time<=prev[0]) {
      first=i; area=0; return null;
    }
    area+=(time-prev[0])*(prev[7]+draw)/2;
    const start=time-180;
    while(first<i && rows[first+1][0]<=start){
      const a=rows[first++], b=rows[first];
      area-=(b[0]-a[0])*(a[7]+b[7])/2;
    }
    const a=rows[first], b=rows[first+1], clip=Math.max(0,start-a[0]);
    const sum=area-clip*(a[7]+(b[7]-a[7])*clip/(b[0]-a[0])/2);
    const dt=time-a[0]-clip;
    return dt>=30 && valid(wh) && sum>0 ? wh*dt/sum : null;
  });
}

// Keep peaks and troughs in long runs. Never join separate runs across a gap.
function spark(id,values,color,rows=[],scale=null) {
  const big=!!scale;
  let max=0, min=Infinity, first, last;
  values.forEach((v,i)=>{ if(valid(v)){ max=Math.max(max,v); min=Math.min(min,v); first??=i; last=i; } });
  if (!big && first===undefined) return '';
  const bottom=big?0:Math.min(min*.95,max*.85), top=big?scale.top:Math.max(max*1.05,.001);
  const x=i=>big ? 960*(1+rows[i][0]/scale.seconds) : rows.length ? 960*(rows[i][0]-rows[first][0])/Math.max(.001,rows[last][0]-rows[first][0]) : 960*(i-first)/Math.max(1,last-first);
  const y=v=>clamp(200*(top-v)/(top-bottom),0,200);
  let fill='',line='',dots='',start,end,count=0,bin,lo,hi,cy;
  function point(i) {
    const px=x(i).toFixed(1), py=y(values[i]).toFixed(1);
    if(!count) start=px;
    end=px; cy=py;
    const cmd=(count++?'L':'M')+px+' '+py;
    fill+=cmd; line+=cmd;
  }
  function flush() {
    if(bin===undefined) return;
    point(Math.min(lo,hi));
    if(lo!==hi) point(Math.max(lo,hi));
    bin=undefined;
  }
  function cut() {
    flush();
    if(count) fill+=`L${end} 200H${start}Z`;
    if(count===1) dots+=`<circle cx="${start}" cy="${cy}" r="2" fill="currentColor"/>`;
    count=0;
  }
  values.forEach((v,i)=>{
    if(rows[i]?.[2] || !valid(v)) cut();
    if(!valid(v)) return;
    const col=Math.floor(x(i)/(big?1:7));
    if(col!==bin) { flush(); bin=col; lo=hi=i; }
    if(v<values[lo]) lo=i;
    if(v>values[hi]) hi=i;
  });
  cut();
  const guides=big?[0,50,100,150,200].map(y=>`<path d="M0 ${y}H960" stroke="var(--line)" stroke-width="1" vector-effect="non-scaling-stroke" stroke-dasharray="4 4"/>`).join(''):'';
  const sleepBands=big?scale.sleeps.map(s=>{
    const left=960*s.left, right=960*s.right;
    return `<g class="sleep-band" fill="var(--violet)">
      <rect x="${left}" y="0" width="${right-left}" height="200" opacity=".085"/>
      <path d="M${left} ${Math.min(198,y(s.watts))}H${right}" stroke="var(--violet)" stroke-width="2.25" stroke-dasharray="6 4" vector-effect="non-scaling-stroke"/>
    </g>`;
  }).join(''):'';
  return `<svg class="spark" preserveAspectRatio="none" viewBox="0 0 960 200" style="color:${color}" aria-hidden="true">
    <defs><linearGradient id="${id}" x2="0" y2="1"><stop stop-color="currentColor" stop-opacity=".33"/><stop offset="1" stop-color="currentColor" stop-opacity="0"/></linearGradient></defs>
    ${guides}${sleepBands}<path fill="url(#${id})" d="${fill}"/><path fill="none" d="${line}" stroke="currentColor" vector-effect="non-scaling-stroke" stroke-width="${big?2.45:1.55}" stroke-linejoin="round" stroke-linecap="round"/>${dots}</svg>`;
}
function sleepPower(s) {
  if(!s.wh) return t('Bez měřitelného úbytku','No measurable drop');
  return s.watts<.005 ? t('< 0,01 W','< 0.01 W') : '≈ '+unit(s.watts,'W');
}
function sleepInfo(s,last) {
  const minutes=Math.floor(s.seconds/60), hours=Math.floor(minutes/60);
  const elapsed=hours?hours+' h '+minutes%60+' min':minutes?minutes+' min':unit(s.seconds,'s',0);
  const label=last?t('Poslední spánek','Last sleep'):t('Spánek','Sleep');
  return `<div class="sleep-info">${icon('moon')}<strong>${label} · ${t('odhad','estimate')}</strong>
    <b>${esc(sleepPower(s))}</b><span>${elapsed} · ${unit(s.wh,'Wh',3)}</span></div>`;
}
function graph(d,label,u,color,values) {
  const ranges=['3 min','15 min',t('1 hod','1 h'),t('6 hod','6 h')];
  if(state.page===11 && state.file) ranges.push(t('Celý záznam','Full recording'));
  const rows=d.points, seconds=Math.max(1,d.seconds);
  const sleeps=[];
  // Only the battery draw series has an interval estimate. The overview
  // also reuses these rows to plot other metrics, including chip power.
  if(state.page===11 || (state.page===10 && metric===0)) {
    for(const row of rows) {
      const span=row[8];
      if(!span || row[0]<=-seconds) continue;
      const right=1+row[0]/seconds;
      sleeps.push({...span,key:'sleep:'+row[1],right,left:Math.max(0,right-span.seconds/seconds)});
    }
  }
  const selected=sleeps.find(s=>s.key===pin);
  const max=values.reduce((a,b)=>valid(b)?Math.max(a,b):a,sleeps.reduce((m,s)=>Math.max(m,s.watts),0));
  const step=[.01,.02,.05,.1,.2,.25,.5,1,2,2.5,5,10,15,20,25,50,100,250,500,1000,2500].find(v=>v*4>=max*1.04) || Math.ceil(max/4);
  const top=u==='%' ? 100 : step*4;
  const ticks=[4,3,2,1,0].map(n=>Number((top*n/4).toFixed(2)).toString().replace('.',t(',','.')));
  const end=Date.parse((rows.at(-1)?.[1]||'').replace(' ','T')+'Z');
  const at=f=>d.elapsedAxis?duration(seconds*f):valid(end)?new Date(end-seconds*1000*(1-f)).toISOString().slice(11,seconds<=180?19:16):'—';
  plot={rows,values,u,seconds,sleeps};
  return block(`<div class="trackhead"><h2>${label} <small> · ${u}</small></h2>${d.elapsedAxis?I('collapse',t('Zavřít','Close'),'x','ghost'):seg('range',ranges,d.range)}</div>
  <div class="chart" role="img" aria-label="${label}">
  ${spark('history',values,color,rows,{top,seconds,sleeps})}<div class="yt">${ticks.map(n=>`<span>${n}</span>`).join('')}</div>
  <div class="ticks">${[0,.25,.5,.75,1].map(f=>`<span>${at(f)}</span>`).join('')}</div>
  <div class="vline" hidden><span></span></div>${values.some(valid)||sleeps.length?'':empty(t('Zatím bez údajů','No readings yet'))}</div>
  ${sleeps.length?sleepInfo(selected??sleeps.at(-1),!selected && sleeps.length>1):''}`);
}
function row(name,value,c='var(--brand)',detail=unit(value,'%',1)) {
  return `<div class="breakdown"><div class="meterlabel"><span>${name}</span><b>${detail}</b></div>${meter(clamp(value||0,0,100),c)}</div>`;
}

function overview(d) {
  const s=d.sample, r=d.points;
  const heading=title(t('Přehled spotřeby','Power overview'),state.mode+' · '+t('Interval měření','Sample interval')+` ${state.interval} s`,
    download()+B(61,t('Porovnat testy','Compare tests'),'compare','primary'));
  const series=[r.map(p=>p[3]),r.map(p=>p[4]),estimates(r),r.map(p=>p[6])];
  const stats=[
    ['pulse',esc(d.metric),num(d.charging?s.charge:s.discharge),'W',d.external?state.mode:t('Průměr ','Average ')+unit(d.mean,'W')],
    ['battery',t('Stav baterie','Battery level'),num(s.percent,0),'%',num(s.remaining,1)+t(' z ',' of ')+unit(s.capacity,'Wh',Number.isInteger(s.capacity)?0:1)],
    ['time',t('Odhad výdrže','Estimated runtime'),(d.runtime||'—').replace(/ min$/,''),'min',t('Podle posledních 3 min','Based on the last 3 min')],
    ['cpu',t('Příkon čipu','Chip power'),num(s.apu),'W',t('Procesor a grafika','Processor and graphics')]
  ];
  const cards=`<div class="tiles four compact">${stats.map(([k,label,value,u,note],i)=>
    `<button class="card stat ${i===metric?'chosen':''}" aria-pressed="${i===metric}" style="--stat:${colors[i]}" data-a="stat:${i}">
      <div class="smallrow">${icon(k)}${label}</div><div class="metric">${value} <em>${value==='—'?'':u}</em></div>
      ${i===1?meter(clamp(s.percent||0,0,100),colors[i]):spark('stat'+i,series[i],colors[i],r)}<small>${note}</small></button>`).join('')}</div>`;
  const utilization=block(head('cpu',t('Vytížení','Utilization'),I(42,t('Zobrazit aplikace','View apps'),'chev','mini'))+
    row(t('Procesor','Processor'),s.cpu)+row(t('Grafika','Graphics'),s.gpu,colors[3])+
    s.disks.map(disk=>row(t('Aktivita ','Activity ')+esc(disk.letter),disk.active,colors[2])).join('')+
    `<p class="note">${t('Aktivita disku nevypovídá o jeho příkonu.','Disk activity does not measure drive power.')}</p>`);
  const chart=graph(d,stats[metric][1],metric===2?'h':stats[metric][3],colors[metric],series[metric]);
  const ref=d.base;
  const details=block(head('battery',t('Baterie a měření','Battery and readings'))+
    spec(t('Původní kapacita','Design capacity'),'',unit(s.design,'Wh',1))+
    spec(t('Nabíjecí cykly','Charge cycles'),'',num(s.cycles,0))+
    spec(t('Rychlé srovnání','Quick comparison'),ref?
      esc(ref.name)+' · '+unit(ref.watts,'W')+' → '+unit(ref.current,'W')+(valid(ref.current)?' ('+unit(ref.current-ref.watts,'W')+')':''):t('Uloží průměr za poslední 3 minuty pro porovnání.','Use the last 3 minutes as a baseline.'),
      !ref&&!d.canCompare?tag(t('Čekám na 3 min měření','Waiting for 3 min of readings')):B(16,ref?t('Zrušit','Clear'):t('Uložit průměr','Set baseline'),'compare')));
  return heading+stack(cards+`<div class="powergrid">${chart}${utilization}</div>`+details);
}
function historyPage(d) {
  const heading=title(t('Historie měření','Measurement history'),state.file?esc(state.file):t('Procházejte měření v čase.','Explore readings over time.'),
    (state.file&&!state.review?'':download())+B(57,t('Otevřít CSV','Open CSV'),'up','primary'));
  const controls=(state.file?B(58,t('Živá data','Live readings'),'pulse'):'')+
    (state.previous?B(69,t('Předchozí relace','Previous session'),'undo'):'');
  const selected=d.points.find(p=>p[1]===pin);
  const pinnedSleep=pin && d.points.some(p=>p[8] && p[0]>-d.seconds && 'sleep:'+p[1]===pin);
  if(!selected && !pinnedSleep) pin=null;
  const source={Ac:t('Ze sítě','Plugged in'),Charging:t('Nabíjení','Charging'),Battery:t('Na baterii','On battery'),Unknown:'—'};
  const detail=selected?info('pin',esc(selected[1])+' · '+unit(selected[3],d.unit)+' · '+source[selected[7]]+
    ' · CPU '+unit(selected[4],'%',1)+' · GPU '+unit(selected[5],'%',1)+' · '+t('Čip ','Chip ')+unit(selected[6],'W')):'';
  const peak=valid(d.peak)||pin?B('peak',pin?t('Zrušit výběr','Clear selection'):t('Najít maximum','Find peak'),pin?'x':'pin'):'';
  const summary=[
    [t('Průměr','Average'),d.mean],[t('Minimum','Minimum'),d.low],[t('Maximum','Maximum'),d.peak],[t('Doba měření','Observed'),unit(d.elapsed,'s',0)]
  ].map(([label,v])=>sub(label,typeof v==='string'?v:unit(v,d.unit))).join('')+(d.unit==='W'?sub(t('Energie','Energy'),unit(d.energy,'Wh',3)):'');
  return heading+chips('series',d.metrics.map(esc),d.index)+stack(
    (controls?`<div class="actions">${controls}</div>`:'')+
    graph(d,esc(d.metric),d.unit,d.index===2?colors[3]:colors[0],d.points.map(p=>p[3]))+
    block(`<div class="actions between">${summary}${peak}</div>`)+detail+info('clock',t('Pohybem po grafu zobrazíte čas a hodnotu. Kliknutím bod připnete.','Hover for time and value. Click to pin a reading.')));
}
function duration(seconds) {
  return new Date(Math.round(seconds)*1000).toISOString().slice(11,19);
}
function trialGraph(d) {
  const trial=d.slots[expanded]?.trial;
  if(!trial?.samples?.length) return '';
  const points=trial.samples.map(([ms,w])=>[ms/1000-trial.seconds,duration(ms/1000)+'.'+String(ms%1000).padStart(3,'0'),false,w]);
  const data={points,seconds:trial.seconds,elapsedAxis:true};
  return graph(data,esc(trial.name),'W',colors[expanded*3],points.map(p=>p[3]));
}
function tests(d) {
  const go=d.running?t('Zrušit test','Cancel test'):t('Spustit test','Start test');
  const heading=title(t('Porovnání testů','Compare tests'),t('Měřte stejnou zátěž při různém nastavení.','Measure the same workload with different settings.'),
    d.locked?'':B(63,go,d.running?'x':'play','primary'));
  const cards=d.slots.map((slot,i)=>{
    const a=slot?.trial;
    const label=a?esc(a.name):t('Vybrat test','Select a test');
    const link=`<button data-a="${66+i}" class="row cell">${label}${icon('v')}</button>`;
    const top=head('sun',link,tag(i?'B':'A'));
    const value=a?`<div class="metric">${num(a.watts)} <em>W</em></div>
      <p>${slot.source} · ${unit(a.seconds/60,'min',a.seconds%60?1:0)}</p>
      ${a.samples?.length?`<button class="inspect" data-a="expand:${i}" aria-label="${t('Zvětšit graf','Expand chart')} ${i?'B':'A'}" aria-expanded="${expanded===i}">${spark('trial'+i,a.samples.map(p=>p[1]),colors[i*3],a.samples)}${icon('expand')}</button>`:`<small>${t('Průběh nebyl uložen','No saved curve')} · ${esc(a.end)}</small>`}`:
      empty(t('Spusťte test nebo vyberte uložené měření.','Run a test or choose a saved reading.'));
    return `<section class="card past">${top}${value}</section>`;
  }).join('');
  const [a,b]=d.slots.map(x=>x?.trial);
  const diff=valid(d.difference)?info('bolt',`B − A &nbsp; ${unit(b.watts-a.watts,'W')} (${unit(d.difference,'%',1)})`):
    a&&b?info('bolt',t('Testy měří různé zdroje, jejich příkony nelze srovnat.','The tests measure different sources and cannot be compared.')):'';
  const notice=d.running?info('pulse',esc(d.running.name)+' · '+num(Math.ceil(d.running.left),0)+' s'):d.notice?info('help',esc(d.notice)):'';
  const actions=`<div class="actions">${B(62,num(d.duration/60,0)+' min','time')+B(64,t('Uložit poslední měření','Save recent readings'),'save')+
    B(65,t('Test z CSV','Test from CSV'),'up')+B(68,t('Prohodit A a B','Swap A and B'),'compare')+download()}</div>`;
  const extras=(!a&&!b)?'':block(head('list',t('Podrobnosti měření','Test details'))+
    [[t('Čas','Time'),x=>esc(x.end)],[t('Energie','Energy'),x=>unit(x.watts*x.seconds/3600,'Wh',3)],
     [t('Čip','Chip'),x=>unit(x.chip,'W')],[t('Jádra CPU','CPU cores'),x=>unit(x.cores,'W')],['CPU',x=>unit(x.cpu,'%',1)],['GPU',x=>unit(x.gpu,'%',1)]]
     .map(([l,f])=>spec(l,'',`A &nbsp;${a?f(a):'—'} &nbsp; · &nbsp; B &nbsp;${b?f(b):'—'}`)).join(''));
  const runtime=d.runtime?spec(t('Výdrž při stejné kapacitě','Runtime at equal capacity'),unit(d.runtime[0],'Wh',1),
    'A '+num(d.runtime[1],0)+' min · B '+num(d.runtime[2],0)+' min'):'';
  return heading+stack(notice+`<div class="tiles">${cards}</div>`+diff+trialGraph(d)+(d.locked?'':actions)+extras+(runtime?block(runtime):''));
}

function applications(d) {
  const scale=d.sort===2?Math.max(.01,...d.rows.map(r=>r[2][2]||0)):100;
  const labels=[t('Procesor','Processor'),t('Grafika','Graphics'),'I/O'];
  const rows=d.rows.map(([name,count,values])=>{
    const v=values[d.sort], c=[colors[0],colors[3],colors[2]][d.sort];
    return `<div class="appmeter"><span class="cell">${esc(name)}${count>1?' × '+count:''}</span>
      ${meter(clamp(100*(v||0)/scale,0,100),c)}<b>${unit(v,d.sort===2?'MB/s':'%',2)}</b></div>`;
  }).join('');
  return title(t('Aplikace','Applications'),t('Vytížení jednotlivých procesů.','Resource use by process.'),state.demo?'':B(39,t('Sledování prostředků','Resource Monitor'),'cpu'))+
    chips('sort',labels,d.sort)+block(head('all',unit(d.duration,'s',0),seg('live',[t('Živě','Live'),t('Průměr','Average')],+d.average))+
    (rows||empty(t('Čekám na měření…','Waiting for measurements…'))));
}
function drives(d) {
  const drive=d.drives.find(x=>x.index===d.selected);
  let page=title(t('Disky a úsporné stavy','Drives and power states'),t('Aktivita disku nevypovídá o jeho příkonu.','Disk activity does not measure drive power.'),download());
  if(!drive) return page+block(empty(t('Zatím žádné disky','No drives detected yet')));
  page+=chips('drive',d.drives.map(x=>esc(x.letter||'#'+x.index)),d.drives.indexOf(drive));
  function states(name,list,prefix) {
    return block(head('clock',name)+(list?.length?list.map(([n,s,p])=>
      row(n===null?t('Neznámý','Unknown'):prefix+n,p,colors[0],unit(s,'s',1)+' · '+unit(p,'%',1))).join(''):empty(t('Zatím bez údajů','No readings yet'))));
  }
  const track=!state.demo && (d.trace||drive.port!==null);
  const actions=(track?B(24,d.trace?t('Zastavit měření','Stop tracking'):t('Spustit měření','Start tracking'),d.trace?'pause':'play','primary'):'')+B(25,t('Vynulovat','Reset'),'refresh');
  return page+stack(block(head('disk',esc(drive.name),tag(drive.state===null?'—':'D'+drive.state))+
    row(t('Aktivita','Activity'),drive.active)+spec(t('Čtení','Read'),'',unit(drive.read,'MB/s'))+spec(t('Zápis','Write'),'',unit(drive.write,'MB/s')))+
    `<div class="actions">${actions}</div>`+
    (d.lost?info('help',t('Při měření došlo ke ztrátě událostí.','Some tracking events were lost.')):'')+
    (!track?info('help',state.demo?t('V náhledu je sledování StorPort vypnuté.','StorPort tracking is disabled in this preview.'):t('Měření StorPort není pro tento disk dostupné.','StorPort tracking is unavailable for this drive.')):'')+
    `<div class="tiles">${states(t('Stavy zařízení','Device states'),d.device,'D')}${states(d.adapter?t('Stavy adaptéru','Adapter states'):t('Funkční stavy','Functional states'),d.functional,'F')}</div>`);
}
function settings(d) {
  const launch=t('Spouštět s Windows','Start with Windows'), tray=t('Při zavření skrýt do lišty','Close to the system tray');
  return title(t('Nastavení','Settings'))+stack(
    block(head('sliders',t('Vzhled a jazyk','Appearance and language'))+
      spec(t('Motiv','Theme'),'',seg('theme',[t('Podle systému','System'),t('Světlý','Light'),t('Tmavý','Dark'),t('Modrý','Blue')],['System','Light','Dark','Blue'].indexOf(d.prefs.theme)))+
      spec(t('Jazyk','Language'),'',seg('language',['Čeština','English'],state.cs?0:1)))+
    block(head('pulse',t('Měření','Measurements'))+
      spec(t('Interval měření','Sample interval'),t('Automaticky každých 5 s v okně a 10 s na pozadí.','Auto samples every 5 s in the window and every 10 s in the tray.'),seg('speed',['Auto','2 s','5 s','10 s'],d.prefs.interval))+
      (state.demo?info('eye',t('Náhled neukládá nastavení, historii ani testy. Po zavření okna se ukončí.','Preview settings, history and tests stay in memory. Closing the window exits the preview.')):spec(launch,'',sw(29,d.startup,launch))+spec(tray,'',sw(30,d.prefs.hide,tray))))+
    block(head('gear',t('Nástroje','Tools'))+`<div class="actions">${B(39,t('Sledování prostředků','Resource Monitor'),'cpu')+(d.hardware?B(40,'HWiNFO','cpu'):'')+B(15,t('Návod','User guide'),'help')}</div>`));
}
const pages={10:overview,11:historyPage,61:tests,42:applications,12:drives,13:settings};
function render(next) {
  const langChange=!state||next.cs!==state.cs;
  const changed=langChange||state.page!==next.page;
  if(changed||next.file!==state.file||next.data?.index!==state.data?.index||next.data?.range!==state.data?.range) pin=pointer=null;
  if(changed) expanded=null;
  if(!manualMetric && next.page===10) metric=next.data.external?3:0;
  state=next;
  document.documentElement.lang=t('cs','en');
  document.documentElement.classList.toggle('light',!state.dark);
  document.body.classList.toggle('blue',state.data?.prefs?.theme==='Blue'||state.blue);
  if(langChange) mount();
  $('.state').innerHTML=dot()+esc(state.mode);
  for(const el of $$('.navitem')){
    const selected=Number(el.dataset.a)===state.page;
    el.classList.toggle('on',selected);
    if(selected) el.setAttribute('aria-current','page'); else el.removeAttribute('aria-current');
  }
  plot=null;
  const content=document.createElement('div');
  content.className='content';
  content.innerHTML=
    (!state.storage?info('disk',t('Historii se nepodařilo uložit.','History could not be saved.')):'')+pages[state.page](state.data);
  if(changed) {
    $('main').replaceChildren(content);
    $('main').scrollTop=0;
  } else patch($('.content'),content);
  if(plot) locate(pin??pointer);
}
const normalize=s=>s.toLowerCase().normalize('NFD').replace(/\p{M}/gu,'');
function find(value) {
  const q=normalize(value);
  const items=labels().concat([[14,'down','Export CSV'],[11,'up',t('Otevřít CSV','Open CSV')],[61,'play',t('Spustit test','Start test')],
    [13,'sun',t('Motiv a jazyk','Theme and language')],[13,'clock',t('Interval měření','Sample interval')],[13,'power',t('Spouštět s Windows','Start with Windows')]]);
  const list=items.filter(([,k,l])=>normalize(l+' '+k).includes(q));
  $('dialog .tools-menu').innerHTML=list.map(([id,k,l])=>B(id,l,k)).join('')||empty(t('Nic nenalezeno','No matches'));
}
function openMenu(search){
  const dlg=$('dialog');
  dlg.innerHTML=head(search?'search':'menu',search?searchText():t('Všechny sekce','All sections'),I('close',t('Zavřít','Close'),'x','ghost'))+
    (search?`<input type="search" aria-label="${searchText()}" placeholder="${searchText()}">`:'')+'<div class="tools-menu"></div>';
  if(search) {
    find('');
    dlg.querySelector('input').oninput=e=>find(e.target.value);
  } else $('dialog .tools-menu').innerHTML=labels().map(([id,k,l])=>B(id,l,k)).join('')+(state.demo?'':B(41,t('Skrýt do lišty','Hide to tray'),'down'));
  dlg.showModal();
  if(search) $('dialog input').focus();
}
let pointer=null;
function locate(stamp) {
  const cursor=$('.vline');
  if(!cursor || !plot) return;
  const {rows,values,u,seconds,sleeps}=plot;
  const sleep=stamp && sleeps.find(s=>s.key===stamp);
  const i=stamp?rows.findIndex(r=>r[1]===stamp):-1;
  cursor.hidden=i<0 && !sleep;
  if(cursor.hidden) return;
  const x=sleep?(sleep.left+sleep.right)/2:1+rows[i][0]/seconds;
  cursor.style.left=`calc(39px + (100% - 44px) * ${x})`;
  cursor.firstChild.textContent=sleep?t('Spánek','Sleep')+' · '+sleepPower(sleep):
    (state.page===61?stamp.slice(0,8):stamp.slice(11))+' · '+unit(values[i],u);
  cursor.firstChild.style.transform=`translateX(${-100*x}%)`;
}
function hover(event) {
  const svg=$('.chart svg');
  if(!svg||!plot||!event.target.closest('.chart')) { pointer=null; if(!pin && $('.vline')) $('.vline').hidden=true; return; }
  const r=svg.getBoundingClientRect(), {seconds,rows}=plot;
  const pos=(event.clientX-r.left)/r.width;
  const sleep=plot.sleeps.find(s=>pos>s.left && pos<s.right);
  if(sleep){ pointer=sleep.key; locate(pin??pointer); return; }
  const at=seconds*(pos-1);
  let low=0,high=rows.length;
  while(low<high) {const mid=(low+high)>>1; if(rows[mid][0]<at) low=mid+1; else high=mid;}
  if(low>0 && (low===rows.length || at-rows[low-1][0]<rows[low][0]-at)) low--;
  pointer=rows[low] && Math.abs(rows[low][0]-at)<=Math.max(state.data.gap??0,seconds/r.width*8)?rows[low][1]:null;
  locate(pin??pointer);
}
document.addEventListener('pointermove',hover);
document.addEventListener('click',e=>{
  if(e.target.closest('.chart')) { hover(e); pin=pin?null:pointer; render(state); return; }
  const button=e.target.closest('[data-a]');
  if(!button) return;
  const [action,index]=button.dataset.a.split(':'), i=Number(index);
  $('dialog').close();
  if(action==='close') return;
  if(action==='search'||action==='menu') return openMenu(action==='search');
  if(action==='expand'||action==='collapse') {
    expanded=action==='collapse'||expanded===i ? null:i;
    pointer=pin=null;
    render(state);
    if(expanded!==null) $('.chart')?.closest('section').scrollIntoView({block:'nearest'});
    return;
  }
  if(action==='peak'){
    const best=plot.values.reduce((i,x,j)=>valid(x)&&(i<0||x>=plot.values[i])?j:i,-1);
    pin=pin||best<0?null:plot.rows[best][1]; render(state); return;
  }
  if(action==='stat'){ metric=i; manualMetric=true; pin=null; render(state); return; }
  if(action==='drive') return send(1000+state.data.drives[i].index);
  if(action==='range') return send(i===4?60:19+i);
  if(action==='theme') return send([34,32,33,31][i]);
  const base={language:27,speed:35,series:100,sort:43,live:46};
  send(action in base?base[action]+i:Number(action));
});
document.addEventListener('keydown',e=>{
  if(e.ctrlKey && e.key.toLowerCase()==='k'){ e.preventDefault(); openMenu(true); }
  if(e.key==='Escape' && !$('dialog').open){
    if(pin) { pin=null; pointer=null; render(state); }
    else if(!state.demo) send(41);
  }
  if(e.key==='Enter' && e.target.matches('dialog input')) $('dialog .tools-menu button')?.click();
});
bridge.addEventListener('message',e=>{ try { render(e.data); } catch(error) { console.error(error); send('failed'); } });
send('ready');
