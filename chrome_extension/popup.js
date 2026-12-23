const origins=['https://*/*','http://*/*']
const btn=document.querySelector('button'), state=document.querySelector('#state')
let enabled=false
const say=name=>chrome.i18n.getMessage(name)
for(const node of document.querySelectorAll('[data-text]')) node.textContent=say(node.dataset.text)
async function render(){
  enabled=await chrome.permissions.contains({origins})
  btn.textContent=say(enabled?'disable':'enable')
  btn.disabled=false
  state.textContent=say(!enabled?'off':(await chrome.runtime.sendMessage('status'))?.connected?'connected':'retry')
}
btn.onclick=async()=>{
  if(enabled) await chrome.permissions.remove({origins})
  else await chrome.permissions.request({origins})
  await render()
}
render()
