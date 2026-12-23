const origins=['https://*/*','http://*/*']
const btn=document.querySelector('button'), state=document.querySelector('#state')
let enabled=false
async function render(){
  enabled=await chrome.permissions.contains({origins})
  btn.textContent=enabled?'Отключить доступ':'Подключить все сайты'
  btn.disabled=false
  state.textContent=!enabled?'Отключено':(await chrome.runtime.sendMessage('status'))?.connected?'Подключено':'Открой настройку Chrome в Talking и повтори'
}
btn.onclick=async()=>{
  if(enabled) await chrome.permissions.remove({origins})
  else await chrome.permissions.request({origins})
  await render()
}
render()
