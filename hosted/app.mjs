import {roster,ask} from './providers.mjs';
const $=s=>document.querySelector(s), feed=$('#feed'), prompt=$('#prompt'), agent=$('#agent'), state=$('#state');
const element=(tag,text,cls='')=>{const e=document.createElement(tag);e.className=cls;e.textContent=text;return e};
const key='buffdeck.hosted.1';
const blank=()=>({messages:[],draft:'',agent:0,review:false});
let chats=[blank()],active=0,busy,storageFailed=false;
try{chats=JSON.parse(localStorage.getItem(key))||chats}catch{storageFailed=true}
const current=()=>chats[active];
function save(){
 try{localStorage.setItem(key,JSON.stringify(chats));storageFailed=false}catch{storageFailed=true}
 if(storageFailed)state.textContent='Browser storage unavailable. Export before closing.';
}
function note(s){state.textContent=storageFailed?'Storage unavailable. Export your work. '+s:s}
const title=c=>(c.messages[0]?.content||c.draft||'New chat').slice(0,60);
function menu(){
 $('nav').replaceChildren();
 chats.forEach((c,i)=>{
 const b=element('button',title(c),active===i?'active':'');
 b.onclick=()=>{active=i;$('#rail').classList.remove('open');openChat()};
 $('nav').append(b)
 })
}
roster.forEach(([short],i)=>agent.add(new Option(short,i)));
function draw(){
 const c=current();feed.replaceChildren();
 if(!c.messages.length){
  const intro=element('div','','intro');
  intro.append(element('div','HOSTED HELPER','eyebrow'),element('h1','Ask a hosted helper'),
   element('div','Text-only helper: it cannot use your computer. Freebuff on your PC is the center workflow. Pick a hosted model; Peer review sends the request and draft to a second model for a final pass.','subtitle'));
  const list=element('div','','grid');
  roster.forEach(([name,label,id,score],i)=>{
   const b=element('button','','card'+(i===c.agent?' active':''));
   const info=element('div',label);
   info.append(element('small',(i===4?'AI Horde':'Kilo')+'  ·  '+score+' benchmark'));
   b.append(element('span',name[0],'avatar'),info);
   b.onclick=()=>{agent.value=i;agent.onchange();prompt.focus()}; list.append(b)
  });
  feed.append(intro,list)
 }
 for(const m of c.messages){
  const row=element('article','',m.role),actions=element('div');
  row.append(element('b',m.label),document.createTextNode(m.content));
  for(const label of ['Copy','Reuse']){
   const b=element('button',label);
   b.onclick=async()=>{if(label==='Copy'){try{await navigator.clipboard.writeText(m.content);b.textContent='Copied'}catch{note('Select the text to copy it.')}}else{
    prompt.value+=(prompt.value?'\n':'')+m.content;prompt.oninput();prompt.focus()
   }};actions.append(b)
  }
  row.append(actions);feed.append(row)
 }
 if(c.messages.length)feed.scrollTop=feed.scrollHeight;
 menu()
}
function openChat(){
 prompt.value=current().draft;agent.value=current().agent;
 $('#team').setAttribute('aria-pressed',current().review);draw();
 note(busy?'Request running…':current().error||'')
}
agent.onchange=()=>{current().agent=Number(agent.value);save();draw()};
$('#team').onclick=()=>{current().review=!current().review;save();openChat()};
$('#menu').onclick=()=>$('#rail').classList.add('open');
$('#close').onclick=()=>$('#rail').classList.remove('open');
$('#fresh').onclick=()=>{chats.unshift(blank());active=0;save();openChat();$('#rail').classList.remove('open');prompt.focus()};
prompt.oninput=()=>{current().draft=prompt.value;save()};
$('#export').onclick=()=>{
 const a=element('a','');a.href=URL.createObjectURL(new Blob([current().messages.map(m=>m.label+'\n'+m.content).join('\n\n')+'\n\n'+current().draft],{type:'text/plain'}));a.download='BuffDeck.txt';a.click();setTimeout(()=>URL.revokeObjectURL(a.href),1000)
};
async function send(){
 if(busy){busy.abort();return}
 const c=current(),text=c.draft.trim(),index=c.agent,review=c.review;
 if(!text)return prompt.focus();
 if(text.length>16000)return note('Please split prompts over 16,000 characters.');
 const dialog=c.messages.slice(-10).map(({role,content})=>({role,content}));dialog.push({role:'user',content:text});
 c.messages.push({role:'user',label:'You',content:text});c.draft='';prompt.value='';
 busy=new AbortController();$('#send').textContent='■';$('#send').ariaLabel='Stop';c.error='Request interrupted. Use Reuse to retry.';save();draw();
 const progress=s=>{if(current()===c)note(s)};
 async function run(i,history,role){
  const label=roster[i][1]+role;progress(label+' is working…');
  const content=await ask(i,history,busy.signal,progress);
  c.messages.push({role:'assistant',label,content});save();if(current()===c)draw();
  return content
 }
 try{
  const draft=await run(index,dialog,review?' · Draft':'');
  if(review){
   await run(index===0?1:0,[...dialog,{role:'assistant',content:draft},{role:'user',content:'Check this draft against the original request. Correct any errors and give the complete final answer.'}],' · Review')
  }
  c.error=''
 }catch(e){c.error=(busy.signal.aborted?'Stopped.':e.message)+' Your prompt is saved. Use Reuse to retry.'}
 finally{busy=null;$('#send').textContent='↑';$('#send').ariaLabel='Send message';save();menu();note(current().error||'')}
}
$('#send').onclick=send;
prompt.onkeydown=e=>{if(e.key==='Enter'&&!e.shiftKey&&!e.isComposing&&!busy&&matchMedia('(pointer:fine)').matches){e.preventDefault();send()}};
openChat();
