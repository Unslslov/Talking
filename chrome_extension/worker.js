const origins = ['https://*/*','http://*/*']
const sleep = n => new Promise(resolve=>setTimeout(resolve,n))
let port, session, current, version, busy=false
const owned = new Set()
function forget(id) {
  owned.delete(id)
  if (id===current) { current=undefined; version=undefined }
}
chrome.tabs.onActivated.addListener(({tabId})=>forget(tabId))
chrome.tabs.onRemoved.addListener(forget)
chrome.tabs.onDetached.addListener(forget)

function web(address) {
  const u=new URL(address)
  if (!['https:','http:'].includes(u.protocol) || u.username || u.password)
    throw Error('Для этой страницы автоматизация недоступна.')
  return u
}

// This function runs in the isolated extension world of a single owned tab.
function interact({action,id,text,stamp}) {
  if (!document.hidden && document.hasFocus()) return {error:'Вкладка активна. Управление остановлено.'}
  const cache=globalThis.__talkingView
  const label=e=>[e.tagName,e.getAttribute('aria-label'),e.getAttribute('placeholder'),e.title,
    e.innerText?.trim().slice(0,120)].filter(Boolean).join(' ').slice(0,180)
  const safe=e=>!e.matches('input[type=password],input[type=file],input[type=hidden],input[autocomplete*=password],input[autocomplete=one-time-code],[disabled],[aria-disabled=true]')
  const visible=e=>safe(e) && e.getClientRects().length && getComputedStyle(e).visibility==='visible'
  if (action==='inspect') {
    const selector='a[href],button,input,textarea,select,[role=button],[role=link],[role=tab],[role=menuitem],[role=checkbox],[contenteditable=true],[role=row]'
    const list=Array.from(document.querySelectorAll(selector)).filter(visible)
    const top=list.filter(e=>{const r=e.getBoundingClientRect();return r.bottom>0 && r.top<innerHeight})
    const items=[...new Set([...top,...list])].slice(0,130)
    const names=items.map(label)
    globalThis.__talkingView={stamp,items,names,href:location.href}
    return {title:document.title.slice(0,180),body:(document.body?.innerText||'').slice(0,8500),
      controls:names.map((name,i)=>[i,name])}
  }
  if (!cache || stamp!==cache.stamp || cache.href!==location.href) return {stale:true}
  if (action==='images') {
    const files=[]
    const add=(src,name,size)=>{
      if (/^https:/.test(src) && src.length<1500 && !files.some(f=>f[0]===src)) files.push([src,name.trim().slice(0,90),size])
    }
    for (const a of document.querySelectorAll('a[href]'))
      if (/\.(cur|ani|png|gif|webp|svg)([?#]|$)/i.test(a.href)) add(a.href,a.innerText||a.title||'','файл')
    for (const e of document.images)
      if (e.naturalWidth>=16) add(e.currentSrc||e.src,e.alt||e.title||'',e.naturalWidth+'x'+e.naturalHeight)
    return {images:files.slice(0,40)}
  }
  if (action==='scroll') {window.scrollBy(0,Math.round(innerHeight*.8));return {}}
  const e=cache.items[id]
  if (!Number.isInteger(id) || !e?.isConnected || !visible(e) || label(e)!==cache.names[id]) return {stale:true}
  if (action==='click') {
    const a=e.closest('a[href]')
    if (a && a.target && a.target!=='_self') return {link:a.href}
    if (a && (!/^https?:/.test(a.protocol) || a.hasAttribute('download'))) return {error:'Ссылка недоступна.'}
    e.click()
  } else if (action==='fill') {
    if (e.readOnly || typeof text!=='string') return {error:'Поле недоступно.'}
    if (e.isContentEditable) e.textContent=text
    else {
      const setter=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e),'value')?.set
      if (!setter) return {error:'Нет доступного поля ввода.'}
      setter.call(e,text)
    }
    e.dispatchEvent(new Event('input',{bubbles:true}))
    e.dispatchEvent(new Event('change',{bubbles:true}))
  } else if (action==='enter') {
    if (e.form && e.tagName==='INPUT') e.form.requestSubmit()
    else for (const type of ['keydown','keyup'])
      e.dispatchEvent(new KeyboardEvent(type,{key:'Enter',code:'Enter',keyCode:13,bubbles:true,cancelable:true}))
  } else return {error:'Неизвестное действие'}
  return {}
}
async function check(id) {
  if (!owned.has(id)) throw Error('Вкладка закрыта или перешла под твоё управление.')
  const tab=await chrome.tabs.get(id)
  if (tab.active || tab.incognito || !owned.has(id)) {forget(id);throw Error('Работа с активной вкладкой остановлена.')}
  return tab
}
async function inject(id,params) {
  const tab=await check(id)
  web(tab.url)
  const [res]=await chrome.scripting.executeScript({target:{tabId:id},func:interact,args:[params]})
  if (!res?.result) throw Error('Страница не ответила.')
  if (res.result.error) throw Error(res.result.error)
  return res.result
}
// No tab contents are read and no personal tabs become owned by Talking.
function groupName(s) {
  return (s||'').normalize('NFC').trim().replace(/\s+/g,' ').toLowerCase()
}
async function groupCommand(q) {
  const groups=(await chrome.tabGroups.query({})).filter(g=>!g.incognito)
  if (q.action==='groups') return {groups:groups.map(g=>({title:g.title||'',collapsed:g.collapsed}))}
  const name=groupName(q.text)
  if (!name) throw Error('Укажи название группы.')
  const matches=groups.filter(g=>groupName(g.title)===name)
  if (!matches.length) {
    const w=await chrome.windows.getLastFocused({windowTypes:['normal']})
    if (w.incognito) throw Error('Выбери обычное окно Chrome.')
    return {state:'missing',bounds:[w.left,w.top,w.width,w.height]}
  }
  if (matches.length>1) return {state:'ambiguous'}
  const group=matches[0]
  if (q.action!=='group_status') {
    const collapsed=q.action==='group_collapse'
    if (collapsed!==group.collapsed) {
      if (collapsed && (await chrome.tabs.query({groupId:group.id,active:true})).length)
        return {state:'active'}
      const fresh=await chrome.tabGroups.get(group.id)
      if (fresh.windowId!==group.windowId || groupName(fresh.title)!==name) return {state:'changed'}
      await chrome.tabGroups.update(group.id,{collapsed})
    }
  }
  const after=await chrome.tabGroups.get(group.id)
  if (groupName(after.title)!==name) return {state:'changed'}
  return {state:after.collapsed?'collapsed':'expanded',title:after.title}
}
async function follow(link) {
  const tab=await check(current)
  const created=await chrome.tabs.create({windowId:tab.windowId,url:web(link).href,active:false})
  owned.add(created.id);current=created.id
}
async function run(q) {
  if (q.action==='ping') return {connected:true,groups:!!chrome.tabGroups}
  if (['groups','group_status','group_expand','group_collapse'].includes(q.action))
    return await groupCommand(q)
  if (q.session!==session) {
    owned.clear(); current=undefined;version=undefined;session=q.session
  }
  let status='', images
  if (q.action==='open') {
    const url=web(q.text).href
    const win=await chrome.windows.getLastFocused({windowTypes:['normal']})
    if (win.incognito) throw Error('Выбери обычное окно Chrome.')
    const tab=await chrome.tabs.create({windowId:win.id,url,active:false})
    if (tab.active) throw Error('Chrome активировал вкладку, управление остановлено.')
    owned.add(tab.id);current=tab.id
  } else if (q.action==='tab') {
    await check(q.id);current=q.id
  } else if (q.action==='batch') {
    // All steps use the elements of one view. The first surprise stops the series.
    let n=0
    for (const step of q.steps) {
      if (!['click','fill','enter'].includes(step.action)) throw Error('Недоступная команда Chrome.')
      const result=await inject(current,{action:step.action,id:step.id,text:step.text,stamp:version})
      if (result.stale) {
        status=`Страница изменилась. Выполнено шагов ${n} из ${q.steps.length}. Выбери элемент заново.`
        break
      }
      n++
      if (result.link) {
        await follow(result.link)
        if (n<q.steps.length) status=`Открыта новая вкладка. Выполнено шагов ${n} из ${q.steps.length}.`
        break
      }
      if (n<q.steps.length) await sleep(60)
    }
  } else if (q.action!=='inspect') {
    if (!['click','fill','enter','scroll','images'].includes(q.action)) throw Error('Недоступная команда Chrome.')
    const result=await inject(current,{...q,stamp:version})
    images=result.images
    if (result.link) await follow(result.link)
    if (result.stale) status='Страница изменилась, действие не выполнено. Выбери элемент заново.'
  }
  const id=current
  if (id===undefined) return {url:'about:blank',controls:[],tabs:[...owned].map(n=>[n,'Фоновая вкладка'])}
  if (q.action!=='inspect') await sleep(250)
  for (let i=0;i<150;i++) {
    const tab=await check(id)
    if (tab.status==='complete') break
    await sleep(80)
  }
  const tab=await check(id)
  version=crypto.randomUUID()
  const view=await inject(id,{action:'inspect',stamp:version})
  await check(id)
  const tabs=[]
  for (const n of owned) {
    try {const t=await check(n);tabs.push([n,t.title?.slice(0,100)])} catch {forget(n)}
  }
  return {...view,images,status,url:web(tab.url).origin+web(tab.url).pathname,tabs}
}
async function connect() {
  if (port || !await chrome.permissions.contains({origins}) || port) return
  const p=chrome.runtime.connectNative('local.talking.chrome')
  port=p
  p.onDisconnect.addListener(()=>{
    void chrome.runtime.lastError
    if (port===p) {port=null;owned.clear();current=undefined}
  })
  p.onMessage.addListener(async ({id,request})=>{
    if (busy) {p.postMessage({id,result:{error:'Вкладка занята.'}});return}
    busy=true
    let result
    try {result=await run(request)} catch(e) {result={error:e.message.slice(0,300)}}
    finally {busy=false}
    if (p===port) p.postMessage({id,result})
  })
}
chrome.runtime.onMessage.addListener((msg,from,send)=>{
  if (msg!=='status' || from.id!==chrome.runtime.id) return
  connect().then(()=>setTimeout(()=>send({connected:!!port}),600))
  return true
})
chrome.permissions.onAdded.addListener(connect)
chrome.permissions.onRemoved.addListener(()=>{port?.disconnect();port=null;owned.clear();current=undefined})
chrome.runtime.onStartup.addListener(connect)
chrome.runtime.onInstalled.addListener(connect)
connect()
