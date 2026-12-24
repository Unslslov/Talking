const origins = ['https://*/*','http://*/*']
const sleep = n => new Promise(resolve=>setTimeout(resolve,n))
let port, session, current, version, busy=false
// Tabs opened by Talking, the user's tabs taken into the task, and those that
// were only offered to the model by their titles.
const owned = new Set(), lent = new Set(), offered = new Set()
function reset() {
  owned.clear();lent.clear();offered.clear();current=undefined;version=undefined
}
function forget(id) {
  for (const list of [owned,lent,offered]) list.delete(id)
}
chrome.tabs.onRemoved.addListener(forget)

function web(address) {
  const u=new URL(address)
  if (!['https:','http:'].includes(u.protocol) || u.username || u.password)
    throw Error('Для этой страницы автоматизация недоступна.')
  return u
}

// This function runs in the isolated extension world of a single tab.
async function interact({action,id,text,stamp}) {
  // The user's own input in the page goes first. Looking at it changes nothing.
  if (!globalThis.__talkingHand) {
    const hand=globalThis.__talkingHand={at:0}
    for (const type of ['keydown','pointerdown','wheel'])
      addEventListener(type,e=>{if (e.isTrusted) hand.at=Date.now()},{capture:true,passive:true})
  }
  const media=()=>{
    // Silent videos are decoration.
    const all=[...document.querySelectorAll('video,audio')].filter(e=>!e.muted && (e.currentSrc||e.srcObject))
    const info=navigator.mediaSession, now=info?.metadata, state=info?.playbackState
    const known=all.length>0 || state==='playing' || state==='paused'
    return {known,present:known||!!now,playing:all.some(e=>!e.paused && !e.ended)||state==='playing',
      title:now?[now.title,now.artist].filter(Boolean).join(' — ').slice(0,160):'',
      touched:navigator.userActivation?.hasBeenActive!==false}
  }
  if (action==='media') return media()
  if (action==='draft') return {draft:[...document.querySelectorAll('textarea,input,[contenteditable=true]')].some(e=>
    e.isContentEditable ? e.textContent.trim() : /^(textarea|text|email|url|tel|number)$/.test(e.type) && e.value!==e.defaultValue && e.value.trim())}
  if (action!=='inspect' && action!=='images' && document.hasFocus() && Date.now()-globalThis.__talkingHand.at<2500)
    return {busy:true}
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
    return {media:media(),title:document.title.slice(0,180),body:(document.body?.innerText||'').slice(0,8500),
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
    // Pause and playlists are not about starting.
    if (/play(?!list|er|back)|слушать|воспроизв|включить|▶/i.test(label(e))) return {play:true}
  } else if (action==='fill') {
    if (e.readOnly || typeof text!=='string') return {error:'Поле недоступно.'}
    if (e.isContentEditable) {
      // Editors such as Lexical and ProseMirror keep the text themselves and undo
      // changes made behind their back, so it goes in the way typing and pasting do.
      const pause=n=>new Promise(resolve=>setTimeout(resolve,n))
      const plain=s=>s.replace(/[\s\u200b\ufeff]+/g,'')
      const typed=async()=>{
        for (let i=0;i<8;i++) {await pause(40);if (plain(e.innerText)===plain(text)) return true}
        return false
      }
      const all=async()=>{
        e.focus({preventScroll:true})
        getSelection().selectAllChildren(e)
        // The editor learns about the selection a moment later.
        await pause(30)
      }
      const before=plain(e.innerText)
      const ways=[
        ()=>{
          const data=new DataTransfer()
          data.setData('text/plain',text)
          return !e.dispatchEvent(new ClipboardEvent('paste',{clipboardData:data,bubbles:true,cancelable:true}))
        },
        ()=>document.execCommand(text?'insertText':'delete',false,text),
        ()=>!e.dispatchEvent(new InputEvent('beforeinput',{inputType:'insertText',data:text,bubbles:true,cancelable:true})),
        ()=>{
          e.textContent=text
          e.dispatchEvent(new Event('input',{bubbles:true}))
          return true
        }
      ]
      // There is nothing to paste when the field is only cleared.
      if (!text) ways.shift()
      for (const way of ways) {
        await all()
        // Nobody has taken it, so the next way is tried at once.
        if (!way()) continue
        // The text is a part of the name here, and Enter may follow at once.
        if (await typed()) {cache.names[id]=label(e);return {}}
        // Something else has appeared: trying again could write it twice.
        if (plain(e.innerText)!==before) return {note:'В поле теперь не тот текст, который вводился. Проверь его.'}
      }
      return {error:'Поле не приняло текст.'}
    } else {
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
  if (!owned.has(id) && !lent.has(id)) throw Error('Вкладка закрыта.')
  const tab=await chrome.tabs.get(id).catch(()=>null)
  if (!tab || tab.incognito) {forget(id);throw Error('Вкладка закрыта.')}
  return tab
}
async function inject(id,params) {
  for (let i=0;;i++) {
    const tab=await check(id)
    web(tab.url)
    const [res]=await chrome.scripting.executeScript({target:{tabId:id},func:interact,args:[params]})
    if (!res?.result) throw Error('Страница не ответила.')
    if (res.result.error) throw Error(res.result.error)
    if (!res.result.busy) return res.result
    // The user is typing or clicking right here.
    if (i>=40) throw Error('Пользователь сейчас сам работает в этой вкладке.')
    await sleep(300)
  }
}
const host=u=>u.host.replace(/^www\./,'')
const place=u=>host(u)+u.pathname.replace(/\/$/,'')+u.search
/** Open web pages of the user, the most useful first. Private windows are left out. */
async function pages() {
  const list=[]
  for (const tab of await chrome.tabs.query({})) {
    if (tab.incognito || !/^https?:/.test(tab.url||'')) continue
    list.push({tab,url:new URL(tab.url)})
  }
  return list.sort((a,b)=>!!b.tab.audible-!!a.tab.audible || (b.tab.lastAccessed||0)-(a.tab.lastAccessed||0))
}
/** Takes a tab into the task. Nothing in it changes and it is not brought forward. */
async function take(tab) {
  if (!owned.has(tab.id)) lent.add(tab.id)
  current=tab.id
  // Chrome unloads tabs that have not been used for long.
  if (tab.discarded) {await chrome.tabs.reload(tab.id);await sleep(200)}
}
function offer(list) {
  return list.slice(0,20).map(({tab,url})=>{
    offered.add(tab.id)
    return [tab.id,(tab.title||'').slice(0,100),(url.host+url.pathname).slice(0,120)]
  })
}
async function create(url) {
  const win=await chrome.windows.getLastFocused({windowTypes:['normal']})
  if (win.incognito) throw Error('Выбери обычное окно Chrome.')
  const tab=await chrome.tabs.create({windowId:win.id,url:url.href,active:false})
  owned.add(tab.id);current=tab.id
}
const SEARCH=/^(google|yandex|ya|bing|duckduckgo)\.[a-z.]+$/
/** An open tab of the same site is used first, a new one only when there is none. */
async function visit(url) {
  const list=(await pages()).filter(p=>host(p.url)===host(url))
  const same=list.find(p=>place(p.url)===place(url))
  const root=url.pathname==='/' && !url.search
  const fits=same || (SEARCH.test(host(url)) ? null : list[0])
  if (!fits) {await create(url);return {}}
  await take(fits.tab)
  const others=offer(list.filter(p=>p!==fits))
  if (same || root) return {status:'Взята уже открытая вкладка пользователя.',others}
  return {status:`Взята уже открытая вкладка этого сайта, адрес ${url.href} не открывался. Работай в ней. go откроет этот адрес прямо здесь, open с new=true в новой вкладке.`,others}
}
async function find(text) {
  const words=(text||'').normalize('NFC').toLowerCase().split(/[^\p{L}\p{N}.:]+/u).filter(Boolean)
  const rated=(await pages()).map(p=>{
    let address=p.url.href
    try {address=decodeURI(address)} catch {}
    const line=((p.tab.title||'')+' '+address).normalize('NFC').toLowerCase()
    return {...p,hits:words.filter(w=>line.includes(w)).length}
  })
  const best=Math.max(0,...rated.map(p=>p.hits))
  const list=rated.filter(p=>p.hits===best && (best || !words.length))
  if (!list.length) return {status:'Среди открытых вкладок такой нет.'}
  // One full match leaves nothing to choose from.
  if (list.length===1 && words.length && best===words.length) {
    await take(list[0].tab)
    return {status:'Взята уже открытая вкладка пользователя.'}
  }
  return {status:'Выбери вкладку через tab с id из found.',found:offer(list)}
}
/** Whether something can be heard. The page knows better than the mark on its
    tab, which stays for a couple of seconds after the sound ends. */
async function heard(id) {
  const m=await inject(id,{action:'media'}), tab=await check(id)
  return {...m,playing:m.known?m.playing:!!tab.audible}
}
async function started(id) {
  for (let i=0;i<20;i++) {
    const m=await heard(id)
    if (m.playing) return ''
    if (i===19) return m.touched
      ? 'Нажато, но воспроизведение не началось.'
      : 'Нажато, но Chrome не пускает звук во вкладку, по которой человек ещё не кликал. Повторный клик не поможет. Попроси пользователя кликнуть по ней или один раз разрешить звук: значок слева от адреса, Настройки сайтов, Звук, Разрешать.'
    await sleep(200)
  }
}
// The content of tabs is not read here.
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
  if (q.action==='ping') return {connected:true,groups:!!chrome.tabGroups,version:chrome.runtime.getManifest().version}
  // Chrome reads the files of an unpacked extension again.
  if (q.action==='reload') {setTimeout(()=>chrome.runtime.reload(),300);return {}}
  if (['groups','group_status','group_expand','group_collapse'].includes(q.action))
    return await groupCommand(q)
  if (q.session!==session) {
    reset();session=q.session
  }
  let status='', note='', images, others, found, play=false
  if (q.action==='open') {
    const url=web(q.text)
    if (q.new) await create(url)
    else ({status='',others}=await visit(url))
  } else if (q.action==='find') {
    ({status,found}=await find(q.text))
  } else if (q.action==='go') {
    const url=web(q.text).href
    await check(current)
    if (lent.has(current) && (await inject(current,{action:'draft'})).draft)
      throw Error('Во вкладке пользователя есть недописанный текст. Открой адрес через open с new=true.')
    await chrome.tabs.update(current,{url})
  } else if (q.action==='tab') {
    if (offered.has(q.id)) await take(await chrome.tabs.get(q.id).catch(()=>{throw Error('Вкладка закрыта.')}))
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
      play=!!result.play
      note=result.note||note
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
    images=result.images;play=!!result.play;note=result.note||''
    if (result.link) await follow(result.link)
    if (result.stale) status='Страница изменилась, действие не выполнено. Выбери элемент заново.'
  }
  const id=current
  if (id===undefined) return {url:'about:blank',controls:[],tabs:[],status,found}
  if (q.action!=='inspect') await sleep(250)
  for (let i=0;i<150;i++) {
    const tab=await check(id)
    if (tab.status==='complete') break
    await sleep(80)
  }
  if (play && !status) status=await started(id)
  if (note && !status) status=note
  const tab=await check(id)
  version=crypto.randomUUID()
  const view=await inject(id,{action:'inspect',stamp:version})
  const sound=view.media
  view.media=sound.present||tab.audible
    ? {playing:sound.known?sound.playing:!!tab.audible,title:sound.title||undefined} : undefined
  const tabs=[]
  for (const n of [...owned,...lent]) {
    try {const t=await check(n);tabs.push([n,t.title?.slice(0,100)])} catch {forget(n)}
  }
  return {...view,images,status,found,same_site:others?.length?others:undefined,mine:owned.has(id),url:web(tab.url).origin+web(tab.url).pathname,tabs}
}
async function connect() {
  if (port || !await chrome.permissions.contains({origins}) || port) return
  const p=chrome.runtime.connectNative('local.talking.chrome')
  port=p
  p.onDisconnect.addListener(()=>{
    void chrome.runtime.lastError
    if (port===p) {port=null;reset()}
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
chrome.permissions.onRemoved.addListener(()=>{port?.disconnect();port=null;reset()})
chrome.runtime.onStartup.addListener(connect)
chrome.runtime.onInstalled.addListener(connect)
connect()
