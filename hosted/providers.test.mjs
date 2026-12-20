import test from 'node:test';
import assert from 'node:assert/strict';
import {ask, roster,zeroPrice,trimMessages,tokenCap,MAX_TOKENS_DEFAULT,MAX_TOKENS_CEILING} from './providers.mjs';
test('Kilo requires explicit zero rates including additional fees',()=>{
 for(const [,,id] of roster){
   if(id.startsWith('koboldcpp')) continue;
   const pricing={prompt:'0',completion:'0'};
   assert.ok(zeroPrice({id,pricing},id));
   for(const change of [{completion:'0.1'},{prompt:null},{request:'1'},{prompt:undefined},{image:'unknown'}]){
     assert.ok(!zeroPrice({id,pricing:{...pricing,...change}},id))
   }
   assert.ok(!zeroPrice({id:'other',pricing},id))
 }
});
test('unknown models and missing pricing cannot submit prompts',async t=>{
 let calls=0;
 t.mock.method(globalThis,'fetch',async(url,options)=>{
   assert.equal(url,'https://ai-gateway.kilo.ai/api/v1/models');
   assert.equal(options.method,'GET');assert.equal(options.credentials,'omit');
   assert.equal(options.redirect,'error');assert.equal(options.headers.Authorization,undefined);
   calls++;return Response.json({data:[]})
 });
 const signal=new AbortController().signal;
 await assert.rejects(ask(99,[],signal),/Unknown/);
 await assert.rejects(ask(0,[{role:'user',content:'private'}],signal),/blocked/);
 assert.equal(calls,1)
});
test('token caps default to 2048 and stop at 4096',()=>{
 assert.equal(MAX_TOKENS_DEFAULT,2048);
 assert.equal(MAX_TOKENS_CEILING,4096);
 assert.equal(tokenCap(undefined),2048);
 assert.equal(tokenCap(null),2048);
 assert.equal(tokenCap('nope'),2048);
 assert.equal(tokenCap(3072),3072);
 assert.equal(tokenCap(100),256);
 assert.equal(tokenCap(99999),4096);
});
test('trimMessages keeps the newest turns inside the context budget',()=>{
 const messages=Array.from({length:10},(_,i)=>({role:i%2?'assistant':'user',content:'m'+i}));
 const kept=trimMessages(messages);
 assert.equal(kept.length,8);
 assert.equal(kept[0].content,'m2');
 assert.equal(kept.at(-1).content,'m9');
 assert.deepEqual(trimMessages([]),[]);
 assert.deepEqual(trimMessages(messages,{maxTurns:0}),[]);
});
test('trimMessages clips each turn and the total but always keeps the newest',()=>{
 const big=trimMessages([{role:'user',content:'x'.repeat(5000)}]);
 assert.equal(big.length,1);
 assert.equal([...big[0].content].length,4000);
 assert.ok(big[0].content.endsWith('…[trimmed]'));
 const four=Array.from({length:4},(_,i)=>({role:'user',content:i+'y'.repeat(3999)}));
 const kept=trimMessages(four,{maxTotalChars:10000});
 assert.equal(kept.length,2);
 assert.ok(kept[0].content.startsWith('2'));
 assert.ok(kept[1].content.startsWith('3'));
 assert.equal(kept.reduce((n,m)=>n+[...m.content].length,0),8000);
 const single=trimMessages([{role:'user',content:'z'.repeat(500)}],{maxCharsPerTurn:400,maxTotalChars:100});
 assert.equal(single.length,1);
 assert.equal([...single[0].content].length,100);
 assert.ok(!('content' in single[0])===false);
});
test('ask sends bounded max_tokens and trimmed messages to Kilo',async t=>{
 const model=roster[0][2];
 let body=null;
 t.mock.method(globalThis,'fetch',async(url,options)=>{
   if(url.endsWith('/models'))return Response.json({data:[{id:model,pricing:{prompt:'0',completion:'0'}}]});
   body=JSON.parse(options.body);
   return Response.json({model,choices:[{message:{content:'ok'}}]});
 });
 const signal=new AbortController().signal;
 const history=Array.from({length:12},(_,i)=>({role:'user',content:i+' '+ 'q'.repeat(4500)}));
 const answer=await ask(0,history,signal);
 assert.equal(answer,'ok');
 assert.equal(body.max_tokens,2048);
 // Each turn clips to 4000 chars, so the 24,000 total cap keeps the newest 6.
 assert.equal(body.messages.length,6);
 assert.ok(body.messages.every(m=>[...m.content].length<=4000));
 assert.ok(body.messages.at(-1).content.startsWith('11 '));
 const review=await ask(0,history,signal,undefined,{maxTokens:3072});
 assert.equal(review,'ok');
 assert.equal(body.max_tokens,3072);
 await ask(0,history,signal,undefined,{maxTokens:99999});
 assert.equal(body.max_tokens,4096);
});
