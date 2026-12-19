import test from 'node:test';
import assert from 'node:assert/strict';
import {ask, roster,zeroPrice} from './providers.mjs';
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
