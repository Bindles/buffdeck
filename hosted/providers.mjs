// Fixed public endpoints. No user credentials, model overrides, redirects or paid fallback.
const kilo='https://ai-gateway.kilo.ai/api/v1/';
const horde='https://aihorde.net/api/v2/';
export const roster=Object.freeze([
 ['Ultra','Nemotron 3 Ultra','nvidia/nemotron-3-ultra-550b-a55b:free','18/18'],
 ['Super','Nemotron 3.5 Super VL','nvidia/nemotron-3.5-super-vl:free','18/18'],
 ['Lightning','Nemotron 3.5 Lightning','nvidia/nemotron-3.5-lightning:free','17/18'],
 ['Nano','Nemotron 3 Nano Omni','nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free','17/18'],
 ['Qwen','Qwen3-Coder-Next','koboldcpp/Qwen3-Coder-Next','12/18'],
 ['Flint','Recursive Flint 1.1','recursive/flint-v1.1:free','Live'],
 ['Solar','Solar Mini 4.5','upstage/solar-mini-4-5-free','12/18'],
 ['Glyph','Glyph Cluster','stealth/glyph-cluster','16/18'],
 ['Liquid','Liquid LFM 3','liquid/lfm-3-1.7b:free','Live']
].map(Object.freeze));
export function zeroPrice(m,id){
 const p=m?.pricing;
 return m?.id===id && (id.endsWith(':free')||id==='upstage/solar-mini-4-5-free'||id==='stealth/glyph-cluster') && p?.prompt==='0' && p.completion==='0'
   && Object.values(p).every(v=>v===0 || /^0(\.0+)?$/.test(v));
}
// Cost caps shared with src/studio.rs: newest turns only, clipped per turn and in total.
export const MAX_TOKENS_DEFAULT=2048;
export const MAX_TOKENS_CEILING=4096;
export const TRIM_MARKER='…[trimmed]';
const chars=s=>[...String(s??'')];
function clip(text,limit){
 const cs=chars(text);
 if(cs.length<=limit)return cs.join('');
 const m=chars(TRIM_MARKER).length;
 if(limit<=m)return cs.slice(0,limit).join('');
 return cs.slice(0,limit-m).join('')+TRIM_MARKER;
}
export function trimMessages(messages,{maxTurns=8,maxCharsPerTurn=4000,maxTotalChars=24000}={}){
 if(!Array.isArray(messages)||messages.length===0||!(maxTurns>0))return [];
 const recent=messages.slice(-maxTurns).map(m=>{
   const content=clip(m?.content,maxCharsPerTurn);
   return {message:{...m,content},len:chars(content).length};
 });
 const kept=[];let total=0;
 for(let i=recent.length-1;i>=0;i--){
   const {message,len}=recent[i];
   if(total+len>maxTotalChars){
     if(kept.length===0){const content=clip(message.content,maxTotalChars);kept.push({...message,content});}
     break;
   }
   total+=len;kept.push(message);
 }
 return kept.reverse();
}
export function tokenCap(value){
 const n=Number(value);
 if(value===undefined||value===null||!Number.isFinite(n))return MAX_TOKENS_DEFAULT;
 return Math.min(Math.max(Math.trunc(n),256),MAX_TOKENS_CEILING);
}
async function request(url,signal,body,anonymous=false,method=body?'POST':'GET'){
 const headers={Accept:'application/json'};
 if(body)headers['Content-Type']='application/json';
 if(anonymous)headers.apikey='0000000000';
 const res=await fetch(url,{method,headers,body:body?JSON.stringify(body):undefined,
   credentials:'omit',redirect:'error',referrerPolicy:'no-referrer',cache:'no-store',signal});
 if(!res.ok)throw Error(res.status===429?'Free service is busy. Try another agent.':'Provider returned '+res.status+'. Try another free agent.');
 return res.json();
}
export async function ask(index,messages,stop,progress=()=>{},opts={}){
 if(!Number.isInteger(index)||!roster[index])throw Error('Unknown agent');
 messages=trimMessages(messages,opts);
 const model=roster[index][2],signal=AbortSignal.any([stop,AbortSignal.timeout(150000)]);
 if(index===4){
   const prompt=messages.map(m=>m.role+': '+m.content).join('\n')+'\nassistant:';
   if(prompt.length>20000)throw Error('Shorten this chat or start a new one for Qwen.');
   const job=await request(horde+'generate/text/async',signal,{models:[model],prompt,
    params:{max_length:384,max_context_length:8192,temperature:0.35,stop_sequence:['\nuser:','\nUser:']}},true);
   if(!/^[0-9a-f-]{36}$/i.test(job.id))throw Error('Horde did not accept this job.');
   const url=horde+'generate/text/status/'+job.id;
   try{
    while(!signal.aborted){
     await new Promise(r=>setTimeout(r,3000));
     const status=await request(url,signal);
     if(status.faulted||status.is_possible===false)throw Error('Qwen has no available worker.');
     if(status.done){
       const g=status.generations?.[0];
       if(g?.model!==model||!g.text?.trim())throw Error('No verified Qwen reply.');
       return g.text.trim();
     }
     progress('Qwen • queue position '+(status.queue_position??'waiting'));
    }
    signal.throwIfAborted();
   }catch(e){request(url,AbortSignal.timeout(5000),null,true,'DELETE').catch(()=>{});throw e}
 }
 const catalog=await request(kilo+'models',signal);
 if(!zeroPrice(catalog.data?.find(m=>m.id===model),model))throw Error('Free pricing could not be verified. Request blocked.');
 const answer=await request(kilo+'chat/completions',signal,{model,messages,max_tokens:tokenCap(opts.maxTokens),stream:false});
 if(answer.model!==model)throw Error('Unexpected model response. Stopped.');
 const text=answer.choices?.[0]?.message?.content;
 if(typeof text!=='string'||!text.trim())throw Error('No reply. Try a shorter request or another agent.');
 return text.trim();
}
