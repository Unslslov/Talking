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
async function interact({action,id,text,stamp,real,once,scoped}) {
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
  const squeeze=s=>(s||'').replace(/\s+/g,' ').trim()
  const editable=e=>e.isContentEditable && !e.parentElement?.isContentEditable
  const field=e=>e.matches('input,textarea,select') || editable(e)
  const named=e=>squeeze((e.getAttribute('aria-labelledby')||'').split(' ').map(id=>id && e.getRootNode().getElementById?.(id)?.innerText).filter(Boolean).join(' '))
  // What the element is called, whatever is typed in it now.
  const key=e=>[...new Set([e.tagName,...[e.getAttribute('aria-label'),named(e),e.matches('input[type=submit],input[type=button],input[type=reset]')?e.value:'',e.getAttribute('placeholder')||e.dataset?.placeholder,e.title,
    editable(e)?'':squeeze(e.innerText).slice(0,120)].map(squeeze)])].filter(Boolean).join(' ').slice(0,180)
  // "5 min ago" becomes "6 min ago" while the model is thinking.
  // "Running 1824" may become "Unread 1824", so an own name of the element is better.
  const own=e=>e.getAttribute('href')||e.id||Object.entries(e.dataset||{}).find(([k,v])=>/(key|id)$/i.test(k) && v)?.[1]
  const lasting=e=>field(e) ? e.tagName : own(e) ? e.tagName+' '+own(e) : key(e).replace(/\d+\s?(?:s|sec|m|min|h|hr|d|с|сек|м|мин|ч|час[а-я]*|д|дн[а-я]*)\.?(?=\s|$)|\b(?:now|ago)\b|сейчас|назад/gi,'')
  const label=e=>{
    const marks=[]
    // A link that leads nowhere is a button, and what it does is not known.
    if (e.tagName==='A' && (e.getAttribute('role')==='button' || !/^(https?|mailto|tel):$/.test(e.protocol) || /^#?!?$/.test(e.getAttribute('href')||''))) marks.push('кнопка')
    if (e.getAttribute('aria-selected')==='true' || e.getAttribute('aria-current')?.match(/^(?!false)/)) marks.push('выбрано')
    const on=e.type==='checkbox'||e.type==='radio' ? e.checked : e.getAttribute('aria-checked')??e.getAttribute('aria-pressed')
    if (on!==null && on!==undefined) marks.push(String(on)==='true'?'включено':'выключено')
    if (e.getAttribute('aria-expanded')==='true') marks.push('раскрыто')
    const value=editable(e)?squeeze(e.innerText):e.matches('input:not([type=checkbox]):not([type=radio]):not([type=submit]):not([type=button]),textarea')?squeeze(e.value):''
    if (value) marks.push('введено: '+value.slice(0,80))
    return key(e)+(marks.length?' ['+marks.join(', ')+']':'')
  }
  const safe=e=>!e.matches('input[type=password],input[type=file],input[type=hidden],input[autocomplete*=password],input[autocomplete=one-time-code],[disabled],[aria-disabled=true]')
  const visible=e=>{
    if (!safe(e) || !e.getClientRects().length || !e.checkVisibility({visibilityProperty:true})) return false
    // A check box may be transparent below its picture, a field for text may not.
    const r=e.getBoundingClientRect()
    return !field(e) || /^(checkbox|radio)$/.test(e.type) || r.width>4 && r.height>4 && e.checkVisibility({opacityProperty:true})
  }
  const middle=e=>{
    const r=e.getBoundingClientRect(), w=e.ownerDocument.defaultView
    return [Math.min(Math.max((r.left+r.right)/2,0),w.innerWidth-1),Math.min(Math.max((r.top+r.bottom)/2,0),w.innerHeight-1)]
  }
  // The element itself or its part is on top at its middle: not scrolled away, not covered.
  const reached=e=>{
    const r=e.getBoundingClientRect(), w=e.ownerDocument.defaultView
    if (r.bottom<=0 || r.top>=w.innerHeight || r.right<=0 || r.left>=w.innerWidth) return null
    const top=e.getRootNode().elementFromPoint(...middle(e))
    return top && (e.contains(top) || top.contains(e) && !field(top)) ? top : null
  }
  if (action==='inspect') {
    const selector='a[href],button,input,textarea,select,summary,[contenteditable=""],[contenteditable=true],[contenteditable=plaintext-only],[onclick],'
      +'button,link,tab,menuitem,menuitemcheckbox,menuitemradio,checkbox,switch,radio,option,treeitem,row,combobox,textbox,searchbox,slider'.split(',').map(r=>`[role=${r}]`).join(',')
      +',[tabindex]:not([tabindex^="-"])'
    const list=[], roots=[document]
    // Parts of a page may live in shadow trees and frames of the same site.
    for (let i=0;i<roots.length && i<60;i++) {
      for (const e of roots[i].querySelectorAll('*')) {
        if (e.shadowRoot) roots.push(e.shadowRoot)
        else if (e.tagName==='IFRAME') try {if (e.contentDocument?.body) roots.push(e.contentDocument)} catch {}
      }
      list.push(...[...roots[i].querySelectorAll(selector)].filter(visible))
    }
    // Some sites make plain blocks clickable and only the pointer gives them away.
    const known=new Set(list)
    let looked=0
    for (const e of document.body?.querySelectorAll('div,span,li,td,img,svg,p,label')||[]) {
      if (looked>4000 || known.size-list.length>40) break
      const r=e.getBoundingClientRect()
      if (!r.width || r.bottom<=0 || r.top>=innerHeight) continue
      looked++
      if (getComputedStyle(e).cursor!=='pointer' || getComputedStyle(e.parentElement).cursor==='pointer') continue
      if (e.closest(selector) || e.querySelector?.(selector) || !visible(e) || !squeeze(e.innerText||e.getAttribute('aria-label'))) continue
      known.add(e)
    }
    const all=[...known], near=new Set(all.filter(reached))
    // Fields come first, then what is in sight, then the rest.
    const items=[...new Set([...all.filter(e=>near.has(e)&&field(e)),...all.filter(e=>near.has(e)),...all.filter(field),...all])].slice(0,150)
    const names=items.map(label)
    globalThis.__talkingView={stamp,items,keys:items.map(lasting),href:location.href,
      reviewed:scoped?items.map((e,i)=>[names[i],field(e)?(e.value??e.innerText):null]):undefined}
    let body=document.body?.innerText||''
    if (body.length>8500) {
      // A chat stands at its end, and the last messages matter most there.
      const chat=[...document.querySelectorAll('main,section,div')].some(e=>e.scrollTop>300 && e.scrollHeight-e.scrollTop-e.clientHeight<120 && e.clientHeight>innerHeight*.35)
      body=chat ? body.slice(0,2500)+'\n…\n'+body.slice(-6000) : body.slice(0,8500)
    }
    const kind=/pdf/.test(document.contentType) ? 'Это файл PDF, его текст отсюда не виден.' : undefined
    const submit=items.flatMap((e,i)=>e.form && ['submit','image'].includes(e.type)?[i]:[])
    return {submit,media:media(),title:document.title.slice(0,180),body,kind,
      controls:names.map((name,i)=>[i,near.has(items[i])?name:name+' [не на виду]'])}
  }
  if (action==='went')
    return {went:(globalThis.__talkingWent||[]).filter(v=>Date.now()-v[0]<300000).map(v=>v[1]).reverse().slice(0,5)}
  // Whether the page has reacted to the last press in any way.
  if (action==='effect') {
    const seen=globalThis.__talkingEffect
    return {any:!seen || seen.any || performance.getEntriesByType('resource').length!==seen.loaded || location.href!==seen.href}
  }
  // The press of the debugger came from Talking, not from the user.
  if (action==='mine') {globalThis.__talkingHand.at=0;return {}}
  if (action==='point') {
    const e=id===undefined ? globalThis.__talkingLast : stamp===cache?.stamp ? cache.items[id] : undefined
    if (!e?.isConnected || !visible(e)) return {gone:true}
    if (!reached(e)) {
      e.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'})
      await new Promise(resolve=>setTimeout(resolve,80))
    }
    // An advertisement over the button would take the press.
    const top=reached(e)
    if (!top || !e.contains(top)) return {covered:true}
    let [x,y]=middle(e)
    for (let w=e.ownerDocument.defaultView;w!==window;w=w.parent) {
      const f=w.frameElement, r=f.getBoundingClientRect()
      x+=r.left+f.clientLeft;y+=r.top+f.clientTop
    }
    return {x,y}
  }
  if (!cache || stamp!==cache.stamp || cache.href!==location.href) return {stale:true}
  if (action==='images') {
    const files=[]
    const add=(src,name,size)=>{
      if (/^https:/.test(src) && src.length<1500 && !files.some(f=>f[0]===src)) files.push([src,name.trim().slice(0,90),size])
    }
    // Many download buttons are not links: the address is in their attributes or
    // in a script of the page.
    const hidden=(value,name)=>{
      for (const [found] of String(value).matchAll(/(?:https?:)?\/[^\s"'`<>()\\]+/g)) try {
        const url=new URL(found,location.href)
        if (/\.(zip|rar|7z)$/i.test(url.pathname)) add(url.href,name,'архив')
        else if (/\/(download|getfile|dl)\b|[?&](do|action)=download\b/i.test(url.pathname+url.search) && !/\.(js|css|png|svg|jpe?g|webp)$/i.test(url.pathname)) add(url.href,name,'скачать')
      } catch {}
    }
    for (const e of document.querySelectorAll('[onclick],[data-href],[data-url],[data-link],[data-file],[data-download],form[action]'))
      for (const a of e.attributes) if (/^(onclick|action|data-)/.test(a.name)) hidden(a.value,squeeze(e.innerText||'')||a.name)
    for (const e of document.scripts) if (!e.src && e.text.length<200000) hidden(e.text,'в коде страницы')
    // A whole set or its download comes before pictures that only show it.
    for (const a of document.querySelectorAll('a[href]')) {
      const title=(a.innerText||a.title||a.getAttribute('aria-label')||'').replace(/\s+/g,' ')
      if (/\.(zip|rar|7z)([?#]|$)/i.test(a.href)) add(a.href,title,'архив')
      else if (a.hasAttribute('download') || /download|скачать|загрузить/i.test(title) || /[/=?](download|getfile|dl)\b/i.test(a.href)) add(a.href,title,'скачать')
    }
    for (const a of document.querySelectorAll('a[href]'))
      if (/\.(cur|ani|png|gif|webp|svg)([?#]|$)/i.test(a.href)) add(a.href,a.innerText||a.title||'','файл')
    for (const e of document.images)
      if (e.naturalWidth>=16) add(e.currentSrc||e.src,e.alt||e.title||'',e.naturalWidth+'x'+e.naturalHeight)
    return {images:files.slice(0,50)}
  }
  if (action==='scroll') {
    // Many pages scroll a part of themselves, not the window.
    let e=document.elementFromPoint(innerWidth*.6,innerHeight*.5)
    while (e && !(e.scrollHeight>e.clientHeight+40 && /auto|scroll/.test(getComputedStyle(e).overflowY))) e=e.parentElement
    const by=/^(up|вверх)/i.test(text||'')?-.8:.8
    const offset=()=>e?e.scrollTop:window.scrollY
    const before=offset()
    if (e) e.scrollBy(0,Math.round(e.clientHeight*by))
    else window.scrollBy(0,Math.round(innerHeight*by))
    for(let i=0;i<8;i++){
      await new Promise(resolve=>setTimeout(resolve,30))
      if ((!e||e.isConnected)&&(offset()-before)*by>0) return {scrolled:true}
    }
    return {scrolled:false}
  }
  const e=cache.items[id]
  if (!Number.isInteger(id) || !e?.isConnected || !visible(e) || lasting(e)!==cache.keys[id]) return {stale:true}
  if (scoped) {
    const before=cache.reviewed?.[id]
    if (!before || before[0]!==label(e) || before[1] !== (field(e)?(e.value??e.innerText):null)) return {stale:true}
  }
  // Follows what the page does after a press, to know whether it has listened.
  const track=e=>{
    globalThis.__talkingLast=e
    if (!globalThis.__talkingEffect) {
      const seen=globalThis.__talkingEffect={}
      const mark=()=>{seen.any=true}
      new MutationObserver(mark).observe(document,{subtree:true,childList:true,attributes:true,characterData:true})
      for (const type of ['change','input','toggle','scroll','play','pause','submit','beforeunload']) addEventListener(type,mark,{capture:true,passive:true})
      globalThis.navigation?.addEventListener('navigate',mark)
    }
    Object.assign(globalThis.__talkingEffect,{any:false,loaded:performance.getEntriesByType('resource').length,href:location.href})
  }
  if (action==='right' || action==='hover') {
    if (!reached(e)) e.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'})
    track(e)
    const [x,y]=middle(e), inner=reached(e), spot=inner && e.contains(inner) ? inner : e
    const at={bubbles:true,cancelable:true,composed:true,clientX:x,clientY:y,view:window,button:action==='right'?2:0}
    const finger={...at,pointerId:1,isPrimary:true,pointerType:'mouse'}
    for (const type of ['over','enter','move']) {
      const plain=type==='enter' ? {bubbles:false} : {}
      spot.dispatchEvent(new PointerEvent('pointer'+type,{...finger,...plain}))
      spot.dispatchEvent(new MouseEvent('mouse'+type,{...at,...plain}))
    }
    if (action==='hover') return {watch:true}
    spot.dispatchEvent(new PointerEvent('pointerdown',{...finger,buttons:2}))
    spot.dispatchEvent(new MouseEvent('mousedown',{...at,buttons:2}))
    spot.dispatchEvent(new PointerEvent('pointerup',finger))
    spot.dispatchEvent(new MouseEvent('mouseup',at))
    // A site that has its own menu cancels the one of Chrome.
    return {menu:!spot.dispatchEvent(new MouseEvent('contextmenu',at))}
  }
  if (action==='click') {
    const a=e.closest('a[href]')
    if (a && !a.hasAttribute('download') && a.target && a.target!=='_self') return {link:a.href}
    if (a && !/^https?:/.test(a.protocol)) return {error:'Ссылка недоступна.'}
    // Where the page wants to go. If it stays, that address was a file.
    if (!globalThis.__talkingWent) {
      const went=globalThis.__talkingWent=[]
      const note=url=>{if (/^https?:/.test(url)) went.push([Date.now(),url])}
      globalThis.navigation?.addEventListener('navigate',n=>{if (!n.hashChange) note(n.destination.url)})
      new MutationObserver(list=>{
        for (const m of list) for (const n of m.type==='attributes'?[m.target]:m.addedNodes) if (n.tagName==='IFRAME') note(n.src)
      }).observe(document,{subtree:true,childList:true,attributes:true,attributeFilter:['src']})
    }
    if (!reached(e)) e.scrollIntoView({block:'center',inline:'nearest',behavior:'instant'})
    const tried=globalThis.__talkingTried??=new WeakSet()
    // The real press is only for what has not listened to the usual one.
    if (!once && real && tried.has(e)) return {press:true}
    tried.add(e)
    track(e)
    const checked=()=>e.matches('input[type=checkbox],input[type=radio]')?e.checked:undefined
    const beforeChecked=checked()
    // Menus and lists often react to the press itself, not to the click.
    const [x,y]=middle(e), inner=reached(e), spot=inner && e.contains(inner) ? inner : e
    const at={bubbles:true,cancelable:true,composed:true,clientX:x,clientY:y,view:window,button:0,detail:1}
    const finger={...at,pointerId:1,isPrimary:true,pointerType:'mouse'}
    spot.dispatchEvent(new PointerEvent('pointerover',finger))
    spot.dispatchEvent(new MouseEvent('mouseover',at))
    spot.dispatchEvent(new PointerEvent('pointermove',finger))
    spot.dispatchEvent(new PointerEvent('pointerdown',{...finger,buttons:1}))
    const free=spot.dispatchEvent(new MouseEvent('mousedown',{...at,buttons:1}))
    if (free) (spot.closest('a[href],button,input,textarea,select,[tabindex],[contenteditable]')||e).focus?.({preventScroll:true})
    spot.dispatchEvent(new PointerEvent('pointerup',finger))
    spot.dispatchEvent(new MouseEvent('mouseup',at))
    if (spot.isConnected) spot.dispatchEvent(new MouseEvent('click',at))
    if(beforeChecked!==undefined){
      await new Promise(resolve=>setTimeout(resolve,120))
      return {checkedChanged:e.isConnected&&checked()===!beforeChecked}
    }
    // Pause and playlists are not about starting.
    if (/play(?!list|er|back)|слушать|воспроизв|включить|▶/i.test(key(e))) return {play:true}
    // Nothing has to happen when a field is clicked.
    return {watch:!once && !field(e) && !(e.form && ['submit','image'].includes(e.type))}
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
        if (await typed() && e.isConnected) return {verified:true}
        // Something else has appeared: trying again could write it twice.
        if (!e.isConnected || plain(e.innerText)!==before) return {error:'В поле теперь не тот текст, который вводился. Проверь его.'}
      }
      return {error:'Поле не приняло текст.'}
    } else {
      const setter=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e),'value')?.set
      if (!setter) return {error:'Нет доступного поля ввода.'}
      setter.call(e,text)
    }
    e.dispatchEvent(new Event('input',{bubbles:true}))
    e.dispatchEvent(new Event('change',{bubbles:true}))
    // Controlled inputs may restore the old value after the input handler.
    // Check the original node before allowing another step such as Submit.
    await new Promise(resolve=>setTimeout(resolve,80))
    if (!e.isConnected || e.value!==text.replace(/\r\n?/g,'\n'))
      return {error:'Поле не подтвердило ввод. Серия остановлена.'}
    return {verified:true}
  } else if (action==='enter') {
    if (e.form && e.tagName==='INPUT') e.form.requestSubmit()
    else for (const type of ['keydown','keypress','keyup'])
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
/** Something is wrong with the page itself, not with the step. The agent gets it
    as a state and decides what to do, the task does not break. */
class Trouble extends Error {}
/** What Chrome says about a page that cannot be entered, in plain words. */
function trouble(e,tab) {
  const text=e?.message||String(e)
  let url;try {url=new URL(tab.pendingUrl||tab.url)} catch {}
  if (/error page/i.test(text)) return new Trouble(url && /^(localhost|127\.|\[::1\]|0\.0\.0\.0|192\.168\.|10\.)/.test(url.hostname)
    ? `Страница не открылась: программа с адресом ${url.host} не отвечает, скорее всего она не запущена.`
    : `Страница не открылась: сайт ${url?.host||''} не отвечает или такого адреса нет.`)
  if (/cannot access|cannot be scripted|gallery|not allowed|blocked/i.test(text)) return new Trouble('Для этой страницы автоматизация недоступна.')
  return e
}
/** A frozen page or an open question of the site must not hold everything. */
const within=(work,ms,text)=>{
  let timer
  return Promise.race([work,new Promise((_,no)=>{timer=setTimeout(()=>no(new Trouble(text)),ms)})]).finally(()=>clearTimeout(timer))
}
async function enter(tab,params) {
  for (let i=0;;i++) try {
    return await within(chrome.scripting.executeScript({target:{tabId:tab.id},func:interact,args:[params]}),9000,'Страница не отвечает: она зависла или ждёт ответа в своём окне.')
  } catch (e) {
    // The page was changing at this very moment. Only looking may be repeated.
    if (i<3 && params.action==='inspect' && /was removed|no frame|navigat|no document/i.test(e.message)) {await sleep(300);continue}
    throw trouble(e,await chrome.tabs.get(tab.id).catch(()=>tab))
  }
}
async function inject(id,params) {
  for (let i=0;;i++) {
    const tab=await check(id)
    if (!tab.url) throw new Trouble('Сайт ещё не ответил. Подожди через inspect или открой другой адрес.')
    try {web(tab.url)} catch (e) {throw new Trouble(e.message)}
    const [res]=await enter(tab,params)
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
  const front=(await active())?.id
  const rank=t=>t.id===front ? 2 : t.audible ? 1 : 0
  return list.sort((a,b)=>rank(b.tab)-rank(a.tab) || (b.tab.lastAccessed||0)-(a.tab.lastAccessed||0))
}
/** The tab in front of the user in the window used last. */
async function active() {
  const win=await chrome.windows.getLastFocused({windowTypes:['normal']}).catch(()=>null)
  if (!win || win.incognito) return
  const [tab]=await chrome.tabs.query({active:true,windowId:win.id})
  return tab && !tab.incognito && /^https?:/.test(tab.url||'') ? tab : undefined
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
  if (!same && SEARCH.test(host(url))) {
    // A new search goes where the last one was, not into one more tab.
    const old=list.find(p=>/^\/(search|images|$)/.test(p.url.pathname))
    if (!old) {await create(url);return {}}
    await take(old.tab)
    await chrome.tabs.update(old.tab.id,{url:url.href})
    return {status:'Поиск выполнен в уже открытой вкладке поиска.'}
  }
  const fits=same || list[0]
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
  let pressed=false
  for (let i=0;i<20;i++) {
    const m=await heard(id)
    if (m.playing) return ''
    // Chrome lets a page sound only after a real press in it.
    if (i===19 && !m.touched && !pressed) {
      pressed=true;i=0
      await press().catch(()=>{})
      continue
    }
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
// Reads a file with the user's cookies and gives it out in parts: one message to
// Talking cannot be large.
let parcel={}
async function grab(link,most) {
  const r=await fetch(link,{credentials:'include',signal:AbortSignal.timeout(30000)})
  if (!r.ok) throw Error('Сайт не отдал файл, ошибка '+r.status)
  if (Number(r.headers.get('content-length'))>most) throw Error('Архив с курсорами до 30 МБ')
  const bytes=new Uint8Array(await r.arrayBuffer())
  if (bytes.length>most) throw Error('Архив с курсорами до 30 МБ')
  let text=''
  for (let i=0;i<bytes.length;i+=30000) text+=String.fromCharCode(...bytes.subarray(i,i+30000))
  return btoa(text)
}
async function file(q) {
  const MOST=30*1024*1024, PART=600000
  if (!q.from || parcel.link!==q.text) {
    const url=web(q.text)
    let data
    // The page asks for its own file as a person would: sites check where the
    // request comes from.
    const tab=current===undefined ? undefined : await check(current).catch(()=>{})
    if (tab && new URL(tab.url).origin===url.origin) {
      const [r]=await chrome.scripting.executeScript({target:{tabId:tab.id},func:grab,args:[url.href,MOST]}).catch(()=>[])
      data=r?.result
    }
    data??=await grab(url.href,MOST)
    parcel={link:q.text,data}
  }
  // Four letters of base64 are three bytes, and a part must not break them.
  const all=parcel.data, start=q.from/3*4
  const size=all.length/4*3-(all.endsWith('==')?2:all.endsWith('=')?1:0)
  const data=all.slice(start,start+PART/3*4)
  if (start+data.length>=all.length) parcel={}
  return {size,data}
}
/** Presses a button the way a hand does, for pages that ignore other presses.
    The tab stays in the background. Chrome shows a bar while this lasts. */
async function press(id,only,accept) {
  const tab=await check(current), target={tabId:tab.id}, front=await active()
  const send=(method,params)=>Promise.race([chrome.debugger.sendCommand(target,method,params),sleep(4000).then(()=>{throw Error('Страница не ответила на нажатие.')})])
  // Chrome does not always tell which page has opened a tab, but nobody opens
  // one by hand in this very second.
  const opened=[], note=t=>{opened.push(t)}
  try {await chrome.debugger.attach(target,'1.3')} catch {
    throw Error('Настоящее нажатие недоступно: эта вкладка открыта в инструментах разработчика.')
  }
  chrome.tabs.onCreated.addListener(note)
  // A question of the site stops the page until it is answered.
  let asked=''
  const answer=(from,method,p)=>{
    if (from.tabId!==tab.id || !['Page.javascriptDialogOpening','Page.fileChooserOpened'].includes(method)) return
    if (method==='Page.fileChooserOpened') {asked=' Сайт просит выбрать файл на компьютере. Это окно открывает только пользователь.';return}
    const yes=p.type==='alert' || accept===true
    if (p.type!=='alert' || p.message) asked=` Сайт показал сообщение: «${p.message.slice(0,200)}».`+(p.type==='alert'?'':yes?' Ответ: да.':' Ответ: нет. Если нужно согласиться, повтори click с "real":true и "accept":true.')
    chrome.debugger.sendCommand(target,'Page.handleJavaScriptDialog',{accept:yes}).catch(()=>{})
  }
  chrome.debugger.onEvent.addListener(answer)
  let spot
  try {
    await send('Page.enable')
    await send('Page.setInterceptFileChooserDialog',{enabled:true})
    // A hidden page does not get input, so it is told that it is in sight.
    await send('Emulation.setFocusEmulationEnabled',{enabled:true})
    // The bar of Chrome moves the page down.
    await sleep(300)
    spot=await inject(current,{action:'point',id,stamp:version})
    if (spot.x!==undefined) {
      const at={x:spot.x,y:spot.y}
      await send('Input.dispatchMouseEvent',{...at,type:'mouseMoved',button:'none'})
      await sleep(60)
      if (only!=='hover') {
        await send('Input.dispatchMouseEvent',{...at,type:'mousePressed',button:'left',buttons:1,clickCount:1})
        await sleep(70)
        await send('Input.dispatchMouseEvent',{...at,type:'mouseReleased',button:'left',buttons:0,clickCount:1})
      }
      await sleep(only==='hover'?300:900)
    }
  } finally {
    await chrome.debugger.detach(target).catch(()=>{})
    chrome.tabs.onCreated.removeListener(note)
    chrome.debugger.onEvent.removeListener(answer)
  }
  await inject(current,{action:'mine'}).catch(()=>{})
  for (const t of opened) owned.add(t.id)
  // A window of the site must not take the user's place.
  if (opened.length && front) await chrome.tabs.update(front.id,{active:true}).catch(()=>{})
  if (spot.gone) return 'Кнопки больше нет на странице.'
  if (spot.covered) return 'Кнопка перекрыта другим элементом. Сначала закрой то, что поверх неё.'
  if (only==='hover') return ''
  if (asked) return 'Нажато.'+asked
  return 'Обычное нажатие не подействовало, нажато по-настоящему.'+(opened.length?' Сайт открыл новую вкладку.':'')
}
/** Waits a little for any reaction of the page to the usual click. */
async function reacted() {
  for (let i=0;i<9;i++) {
    await sleep(100)
    try {if ((await inject(current,{action:'effect'})).any) return true} catch {return true}
  }
  return false
}
// The file that the last click on a page has brought. Chrome knows where it is,
// whatever folder the user keeps downloads in.
async function brought() {
  const fits=d=>/\.(zip|rar|7z|ani|cur)$/i.test(d.filename||'') || /zip|rar|7z/i.test(d.mime||'')
  let last, pressed=false
  for (let i=0;i<36;i++) {
    const list=(await chrome.downloads.search({orderBy:['-startTime'],limit:8})).filter(d=>Date.now()-Date.parse(d.startTime)<300000 && fits(d))
    const ready=list.find(d=>d.state==='complete' && d.exists!==false)
    if (ready) return {path:ready.filename}
    last=list[0]
    // A download that stands still waits for the user: where to save, or whether to keep.
    if (last && last.state==='interrupted' || last?.danger && !['safe','accepted'].includes(last.danger) && i>3) break
    if (!last && i>7) {
      const went=pressed || current===undefined || (await inject(current,{action:'went'}).catch(()=>({}))).went?.length
      if (went) {if (i>15 || !pressed) break}
      else {
        // The button has not listened, so it is pressed for real, once.
        pressed=true;i=0
        await press().catch(()=>{})
      }
    }
    await sleep(500)
  }
  if (last) return {link:last.finalUrl||last.url}
  const went=current===undefined ? [] : (await inject(current,{action:'went'}).catch(()=>({}))).went||[]
  if (went.length) return {link:went[0]}
  throw Error('Сайт не начал скачивание. Если на странице идёт отсчёт, дождись его и нажми кнопку снова, или возьми адрес файла через images.')
}
/** Opens an address in a tab. Some pages ask whether to leave them: in a tab of
    Talking the answer is yes, in a tab of the user it stays where it is. */
async function leave(id,url) {
  const before=(await check(id)).url
  await chrome.tabs.update(id,{url})
  for (let i=0;i<20;i++) {
    await sleep(100)
    const tab=await check(id)
    if (!tab.pendingUrl || tab.url!==before) return
  }
  // Either the site is slow or it holds the page with a question.
  const alive=await within(chrome.scripting.executeScript({target:{tabId:id},func:()=>1}),1500,'').then(()=>true,()=>false)
  if (alive) return
  if (!owned.has(id)) throw new Trouble('Сайт не отпускает со страницы: на ней есть несохранённое. Открой адрес через open с new=true.')
  await create(new URL(url))
}
/** What the agent sees when there is no page to look at. */
async function without(problem,status,found) {
  const front=await active().catch(()=>{}), tabs=[]
  if (front) offered.add(front.id)
  for (const n of [...owned,...lent]) {
    try {const t=await check(n);tabs.push([n,t.title?.slice(0,100)])} catch {}
  }
  const tab=current===undefined ? undefined : await check(current).catch(()=>{})
  if (!tab) current=undefined
  let url='about:blank';try {url=new URL(tab.url).origin+new URL(tab.url).pathname} catch {}
  return {title:tab?.title?.slice(0,100)||'',url,controls:[],tabs,status,problem,found,
    user_looks_at:front && front.id!==current ? [front.id,(front.title||'').slice(0,100),new URL(front.url).host] : undefined}
}
// This command never takes ownership, reloads or activates a tab. Even an
// error must not enter the normal session recovery path.
async function guideTab(q) {
  const tab=await active()
  if (!tab || tab.discarded || tab.status!=='complete') return {error:'Нет активной страницы Chrome'}
  if (q.tab!==undefined && q.tab!==tab.id) return {error:'Вкладка изменилась'}
  const target={tabId:tab.id}
  if (q.document) target.documentIds=[q.document]
  const [doc]=await chrome.scripting.executeScript({target,func:()=>({host:location.host,title:document.title,view:[scrollX,scrollY,innerWidth,innerHeight]})})
  if (!doc?.documentId || (await active())?.id!==tab.id) return {error:'Вкладка изменилась'}
  return {id:tab.id, host:doc.result.host, document:doc.documentId, title:doc.result.title, view:doc.result.view}
}
// Parallel jobs have no shared current tab, offered tabs or navigation fallback.
async function scopedTab(q) {
  const valid=t=>t&&!t.incognito&&!t.discarded&&t.status==='complete'&&/^https?:\/\//.test(t.url||'')
  const info=t=>({tab:t.id,title:(t.title||'').slice(0,150),origin:new URL(t.url).origin})
  if(q.action==='parallel_tabs')
    return {tabs:(await chrome.tabs.query({})).filter(valid).map(info)}
  if(!Number.isInteger(q.tab)) throw Error('Выбери вкладку')
  const tab=await chrome.tabs.get(q.tab)
  if(!valid(tab)||info(tab).origin!==q.origin) throw Error('Вкладка изменилась')
  const target={tabId:q.tab}
  if(q.document)target.documentIds=[q.document]
  if(q.action==='parallel_bind'){
    const [doc]=await chrome.scripting.executeScript({target,func:()=>location.origin})
    if(!doc?.documentId||doc.result!==q.origin||info(tab).title!==q.title)throw Error('Вкладка изменилась')
    return {...info(tab),document:doc.documentId}
  }
  if(!q.document||!['inspect','click','fill','scroll'].includes(q.op))throw Error('Нет привязки вкладки')
  const stamp=q.op==='inspect'?crypto.randomUUID():q.stamp
  if(!stamp)throw Error('Устаревший снимок')
  const [doc]=await within(chrome.scripting.executeScript({target,func:interact,args:[{
    action:q.op,stamp,id:q.id,text:q.text,once:true,scoped:true
  }]}),9000,'Вкладка не отвечает')
  const result=doc?.result
  if(!result||doc.documentId!==q.document||result.stale||result.busy||result.link||result.press)
    throw Error('Вкладка или элемент изменились')
  if(result.error)throw Error(result.error)
  return {...result,stamp,tab:q.tab,document:q.document,origin:q.origin}
}
async function run(q) {
  if(['parallel_tabs','parallel_bind','parallel_step'].includes(q.action))return scopedTab(q)
  if (q.action==='guide_tab') return guideTab(q).catch(()=>({error:'Нет доступа к активной странице Chrome'}))
  try {return await perform(q)} catch (e) {
    if (e instanceof Trouble) return await without(e.message)
    // Something in the words of Chrome itself is about the page as well.
    if (!/[а-яё]/i.test(e.message)) return await without('Chrome не выполнил действие: '+e.message.slice(0,200))
    throw e
  }
}
async function perform(q) {
  if (q.action==='ping') return {connected:true,guide:true,groups:!!chrome.tabGroups,version:chrome.runtime.getManifest().version}
  // Chrome reads the files of an unpacked extension again.
  if (q.action==='reload') {setTimeout(()=>chrome.runtime.reload(),300);return {}}
  if (['groups','group_status','group_expand','group_collapse'].includes(q.action))
    return await groupCommand(q)
  if (q.session!==session) {
    reset();session=q.session
  }
  if (q.expectedView && q.expectedView!==version) throw Error('Страница изменилась. Выбери элемент заново.')
  if (q.action==='file') return await file(q)
  if (q.action==='download') return await brought()
  let status='', note='', images, others, found, play=false, valueVerified, targetVerified
  const was=current===undefined ? undefined : await chrome.tabs.get(current).catch(()=>{}), since=Date.now()
  if (q.action==='open') {
    const url=web(q.text)
    if (q.new) await create(url)
    else ({status='',others}=await visit(url))
  } else if (q.action==='active') {
    const tab=await active()
    if (!tab) throw Error('Перед пользователем нет обычной страницы. Найди вкладку через find или открой адрес.')
    await take(tab)
    status='Взята вкладка, на которую смотрит пользователь.'
  } else if (q.action==='find') {
    ({status,found}=await find(q.text))
  } else if (q.action==='go') {
    const url=web(q.text).href
    await check(current)
    if (lent.has(current) && (await inject(current,{action:'draft'})).draft)
      throw Error('Во вкладке пользователя есть недописанный текст. Открой адрес через open с new=true.')
    await leave(current,url)
  } else if (q.action==='tab') {
    if (offered.has(q.id)) await take(await chrome.tabs.get(q.id).catch(()=>{throw Error('Вкладка закрыта.')}))
    await check(q.id);current=q.id
  } else if (q.action==='batch') {
    // All steps use the elements of one view. The first surprise stops the series.
    let n=0
    for (const step of q.steps) {
      if (!['click','fill','enter','right','hover'].includes(step.action)) throw Error('Недоступная команда Chrome.')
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
    if (!['click','fill','enter','right','hover','scroll','images'].includes(q.action)) throw Error('Недоступная команда Chrome.')
    const result=await inject(current,{...q,stamp:version})
    images=result.images;play=!!result.play;note=result.note||''
    if(q.action==='click') targetVerified=result.checkedChanged
    if(q.action==='scroll') targetVerified=result.scrolled===true
    if (q.action==='fill') valueVerified=result.verified===true
    if (q.more && q.expectedView && !result.stale && !result.link && !result.press && !result.note && !result.play) {
      // Preserve the original element references and their labels for the next step.
      await sleep(60)
      return {partial:true,valueVerified}
    }
    if (result.link) await follow(result.link)
    if (result.press) status=await press(q.id,'',q.accept===true)
    else if (result.menu===false && !await reacted()) status='У сайта нет своего меню для этого элемента.'
    else if (result.watch && !await reacted()) status=await press(undefined,q.action)
    if (result.stale) status='Страница изменилась, действие не выполнено. Выбери элемент заново.'
  }
  // The tab has gone during the step: it was a file, or the site has closed it.
  if (current!==undefined && !await chrome.tabs.get(current).catch(()=>{}) && (was || ['open','go'].includes(q.action))) {
    forget(current);current=undefined
    const file=(await chrome.downloads.search({orderBy:['-startTime'],limit:1}).catch(()=>[]))[0]
    return await without(undefined,file && Date.parse(file.startTime)>=since
      ? 'По этому адресу файл, а не страница. Chrome его скачивает, вкладка закрылась.'
      : 'Сайт сам закрыл эту вкладку. Выбери другую через tab или открой адрес.')
  }
  const id=current, front=await active()
  if (front) offered.add(front.id)
  const looking=front && front.id!==id ? [front.id,(front.title||'').slice(0,100),(new URL(front.url).host+new URL(front.url).pathname).slice(0,120)] : undefined
  if (id===undefined) return {url:'about:blank',controls:[],tabs:[],status,found,user_looks_at:looking}
  if (q.action!=='inspect') await sleep(250)
  for (let i=0;i<150;i++) {
    const tab=await chrome.tabs.get(id).catch(()=>{})
    if (!tab && q.action!=='inspect') {
      forget(id);current=undefined
      return await without(undefined,'Вкладка закрылась: по этому адресу файл, или сайт закрыл её сам.')
    }
    if (!tab || tab.status==='complete') break
    // Chrome has unloaded a tab that was not used for long.
    if (tab.discarded && i<1) await chrome.tabs.reload(id)
    await sleep(80)
  }
  if (play && !status) status=await started(id)
  if (note && !status) status=note
  const tab=await check(id)
  version=crypto.randomUUID()
  const view=await inject(id,{action:'inspect',stamp:version})
  const sound=view.media
  if (view.kind && !status) status=view.kind
  view.media=sound.present||tab.audible
    ? {playing:sound.known?sound.playing:!!tab.audible,title:sound.title||undefined} : undefined
  const tabs=[]
  for (const n of [...owned,...lent]) {
    try {const t=await check(n);tabs.push([n,t.title?.slice(0,100)])} catch {forget(n)}
  }
  if(q.action==='open'||q.action==='go') targetVerified=web(tab.url).href===web(q.text).href
  return {...view,tabId:id,viewStamp:version,images,status,valueVerified,targetVerified,found,same_site:others?.length?others:undefined,mine:owned.has(id),in_front:front?.id===id,user_looks_at:looking,url:web(tab.url).origin+web(tab.url).pathname,tabs}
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
