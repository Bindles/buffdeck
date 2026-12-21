import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_BASE,
  MAX_IMAGE_PARTS,
  authHeaders,
  buildRequestBody,
  clampMaxTokens,
  freeToolModels,
  freeVisionToolModels,
  hasImageContent,
  limitImages,
  listModels,
  pickFreeToolModel,
  step,
  supportsVision,
  zeroPrice,
} from './tool_agent.mjs';

const json = (status, body) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  });

const freeModel = (id, tools = true) => ({
  id,
  pricing: { prompt: '0', completion: '0' },
  supported_parameters: tools ? ['temperature', 'tools'] : ['temperature'],
});

test('zeroPrice mirrors the providers rule', () => {
  const id = 'acme/tool-model:free';
  assert.ok(zeroPrice({ id, pricing: { prompt: '0', completion: '0' } }, id));
  assert.ok(
    zeroPrice(
      { id, pricing: { prompt: '0', completion: '0', request: '0.0', image: 0 } },
      id
    )
  );
  assert.ok(!zeroPrice({ id, pricing: { prompt: '0', completion: '0.01' } }, id));
  assert.ok(!zeroPrice({ id, pricing: { prompt: '0', completion: '0', request: '1' } }, id));
  assert.ok(!zeroPrice({ id: 'acme/paid', pricing: { prompt: '0', completion: '0' } }, 'acme/paid'));
  assert.ok(!zeroPrice({ id, pricing: { prompt: null, completion: '0' } }, id));
});

test('helpers pick models and clamp request bodies', () => {
  const catalog = {
    data: [
      { id: 'acme/paid:free', pricing: { prompt: '0.1', completion: '0.1' }, supported_parameters: ['tools'] },
      freeModel('acme/no-tools:free', false),
      freeModel('acme/tools:free', true),
      freeModel('acme/tools-2:free', true),
    ],
  };
  assert.equal(pickFreeToolModel(catalog), 'acme/tools:free');
  assert.equal(pickFreeToolModel({ data: [freeModel('acme/no-tools:free', false)] }), null);
  assert.equal(clampMaxTokens(100), 256);
  assert.equal(clampMaxTokens(2048), 2048);
  assert.equal(clampMaxTokens(99999), 4096);
  assert.equal(clampMaxTokens(undefined), 2048);
  const body = buildRequestBody(
    {
      messages: [{ role: 'user', content: 'hi' }],
      tools: [{ type: 'function', function: { name: 'read_file' } }],
      max_tokens: 9999,
    },
    'acme/tools:free'
  );
  assert.equal(body.model, 'acme/tools:free');
  assert.equal(body.tool_choice, 'auto');
  assert.equal(body.tools.length, 1);
  assert.equal(body.max_tokens, 4096);
  assert.equal(body.stream, false);
  const plain = buildRequestBody({ messages: [] }, 'm');
  assert.equal(plain.tools, undefined);
  assert.equal(plain.tool_choice, undefined);
  assert.equal(authHeaders({}).Authorization, undefined);
  assert.equal(authHeaders({ BUFFDECK_TOOL_API_KEY: 'k' }).Authorization, 'Bearer k');
});

test('free model lists keep only zero-price tool/vision models in catalog order', () => {
  const vision = (id) => ({
    ...freeModel(id, true),
    architecture: { input_modalities: ['text', 'image'] },
  });
  const catalog = {
    data: [
      { id: 'acme/paid-vision:free', pricing: { prompt: '0.1', completion: '0' }, supported_parameters: ['tools'], architecture: { input_modalities: ['image'] } },
      freeModel('acme/text:free', true),
      vision('acme/vision:free'),
      freeModel('acme/no-tools:free', false),
      { ...freeModel('acme/no-price:free', true), pricing: { prompt: null, completion: '0' } },
      vision('acme/vision-2:free'),
    ],
  };
  assert.deepEqual(freeToolModels(catalog), ['acme/text:free', 'acme/vision:free', 'acme/vision-2:free']);
  assert.deepEqual(freeVisionToolModels(catalog), ['acme/vision:free', 'acme/vision-2:free']);
  assert.deepEqual(freeVisionToolModels(catalog, 1), ['acme/vision:free']);
  assert.deepEqual(freeVisionToolModels(catalog, 0), []);
  assert.deepEqual(freeVisionToolModels({}), []);
  assert.deepEqual(freeToolModels(null), []);
});

test('listModels reads the verified catalog once and reports failures', async () => {
  let calls = 0;
  const fake = async (url, opts) => {
    calls++;
    assert.equal(url, DEFAULT_BASE + 'models');
    assert.equal(opts.method, 'GET');
    return json(200, {
      data: [
        freeModel('acme/tools:free', true),
        { ...freeModel('acme/vision:free', true), capabilities: { vision: true } },
      ],
    });
  };
  const res = await listModels(fake, {});
  assert.equal(calls, 1);
  assert.deepEqual(res.tools, ['acme/tools:free', 'acme/vision:free']);
  assert.deepEqual(res.vision_tools, ['acme/vision:free']);
  const down = async () => {
    throw new Error('offline');
  };
  await assert.rejects(() => listModels(down, {}), /Provider request failed/);
});

test('non-free models are refused before any chat call', async () => {
  const calls = [];
  const fake = async (url, opts) => {
    calls.push({ url, opts });
    return json(200, {
      data: [
        { id: 'acme/paid:free', pricing: { prompt: '0.2', completion: '0' }, supported_parameters: ['tools'] },
        { id: 'acme/other:free', pricing: { prompt: '0', completion: '0' }, supported_parameters: ['tools'] },
      ],
    });
  };
  const paid = await step(
    { model: 'acme/paid:free', messages: [{ role: 'user', content: 'hi' }], tools: [] },
    fake,
    {}
  );
  assert.equal(paid.ok, false);
  assert.match(paid.error, /not a verified zero-price model/);
  const missing = await step({ model: 'acme/absent:free', messages: [], tools: [] }, fake, {});
  assert.equal(missing.ok, false);
  assert.match(missing.error, /not in the free catalog/);
  assert.equal(calls.length, 2);
  assert.ok(calls.every((c) => c.url === DEFAULT_BASE + 'models' && c.opts.method === 'GET'));
});

test('empty model picks the first free tool-capable model and sends tools', async () => {
  const calls = [];
  const fake = async (url, opts) => {
    calls.push({ url, opts });
    if (url.endsWith('/models')) {
      return json(200, {
        data: [freeModel('acme/no-tools:free', false), freeModel('acme/tools:free', true)],
      });
    }
    return json(200, {
      model: 'acme/tools:free',
      choices: [{ message: { role: 'assistant', content: 'done' } }],
    });
  };
  const res = await step(
    {
      model: '',
      messages: [{ role: 'user', content: 'read the readme' }],
      tools: [{ type: 'function', function: { name: 'read_file', parameters: {} } }],
      max_tokens: 99999,
    },
    fake,
    {}
  );
  assert.equal(res.ok, true);
  assert.equal(res.model, 'acme/tools:free');
  assert.equal(res.message.content, 'done');
  const chat = calls.find((c) => c.url === DEFAULT_BASE + 'chat/completions');
  assert.ok(chat);
  const body = JSON.parse(chat.opts.body);
  assert.equal(body.model, 'acme/tools:free');
  assert.equal(body.tool_choice, 'auto');
  assert.equal(body.tools[0].function.name, 'read_file');
  assert.equal(body.max_tokens, 4096);
  assert.equal(chat.opts.headers.Authorization, undefined);
});

test('tool_calls messages are returned intact', async () => {
  const message = {
    role: 'assistant',
    content: null,
    tool_calls: [
      { id: 'call_1', type: 'function', function: { name: 'read_file', arguments: '{"path":"a.txt"}' } },
    ],
  };
  const fake = async (url) =>
    url.endsWith('/models')
      ? json(200, { data: [freeModel('acme/tools:free')] })
      : json(200, { model: 'acme/tools:free', choices: [{ message }] });
  const res = await step(
    { model: 'acme/tools:free', messages: [], tools: [{ type: 'function', function: { name: 'read_file' } }] },
    fake,
    {}
  );
  assert.equal(res.ok, true);
  assert.deepEqual(res.message, message);
});

test('429/5xx responses retry twice, then succeed or fail', async () => {
  let chatCalls = 0;
  let catalogCalls = 0;
  const fake = async (url) => {
    if (url.endsWith('/models')) {
      catalogCalls++;
      return json(200, { data: [freeModel('acme/tools:free')] });
    }
    chatCalls++;
    if (chatCalls === 1) return new Response('busy', { status: 500 });
    if (chatCalls === 2) return new Response('slow down', { status: 429 });
    return json(200, { model: 'acme/tools:free', choices: [{ message: { role: 'assistant', content: 'ok' } }] });
  };
  const ok = await step(
    { model: 'acme/tools:free', messages: [], retry_delay_ms: 0 },
    fake,
    {}
  );
  assert.equal(ok.ok, true);
  assert.equal(chatCalls, 3);
  assert.equal(catalogCalls, 1);

  let attempts = 0;
  const always500 = async (url) => {
    if (url.endsWith('/models')) return json(200, { data: [freeModel('acme/tools:free')] });
    attempts++;
    return new Response('down', { status: 503 });
  };
  const failed = await step(
    { model: 'acme/tools:free', messages: [], retry_delay_ms: 0 },
    always500,
    {}
  );
  assert.equal(failed.ok, false);
  assert.match(failed.error, /503/);
  assert.equal(attempts, 3);

  let forbidden = 0;
  const noRetry = async (url) => {
    if (url.endsWith('/models')) return json(200, { data: [freeModel('acme/tools:free')] });
    forbidden++;
    return new Response('nope', { status: 403 });
  };
  const denied = await step({ model: 'acme/tools:free', messages: [] }, noRetry, {});
  assert.equal(denied.ok, false);
  assert.match(denied.error, /403/);
  assert.equal(forbidden, 1);
});

test('custom base_url skips the catalog and sends the env API key', async () => {
  const calls = [];
  const fake = async (url, opts) => {
    calls.push({ url, opts });
    return json(200, {
      model: 'my-model',
      choices: [{ message: { role: 'assistant', content: 'local ok' } }],
    });
  };
  const noModel = await step({ base_url: 'http://127.0.0.1:9/v1', messages: [] }, fake, {});
  assert.equal(noModel.ok, false);
  assert.match(noModel.error, /explicit --model/);
  assert.equal(calls.length, 0);

  const res = await step(
    {
      base_url: 'http://127.0.0.1:9/v1',
      model: 'my-model',
      messages: [{ role: 'user', content: 'hi' }],
      tools: [{ type: 'function', function: { name: 'list_dir' } }],
    },
    fake,
    { BUFFDECK_TOOL_API_KEY: 'secret-key' }
  );
  assert.equal(res.ok, true);
  assert.equal(res.message.content, 'local ok');
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, 'http://127.0.0.1:9/v1/chat/completions');
  assert.equal(calls[0].opts.method, 'POST');
  assert.equal(calls[0].opts.headers.Authorization, 'Bearer secret-key');
  const body = JSON.parse(calls[0].opts.body);
  assert.equal(body.model, 'my-model');
  assert.equal(body.max_tokens, 2048);
  const noKey = authHeaders({ BUFFDECK_TOOL_API_KEY: '   ' });
  assert.equal(noKey.Authorization, undefined);

  const mismatch = async (url, opts) => {
    if (opts.method === 'GET') return json(200, { data: [freeModel('acme/tools:free')] });
    return json(200, { model: 'other-model', choices: [{ message: { role: 'assistant', content: 'x' } }] });
  };
  const swapped = await step({ model: 'acme/tools:free', messages: [] }, mismatch, {});
  assert.equal(swapped.ok, false);
  assert.match(swapped.error, /Unexpected model response/);
});

const visionModel = (id, tools = true) => ({
  ...freeModel(id, tools),
  architecture: { modality: 'text+image->text', input_modalities: ['text', 'image'] },
});

const imageMessage = (url = 'data:image/png;base64,AA==') => ({
  role: 'user',
  content: [
    { type: 'text', text: 'Screenshot attached' },
    { type: 'image_url', image_url: { url } },
  ],
});

test('vision capability, image detection and image trimming helpers', () => {
  assert.ok(supportsVision({ architecture: { input_modalities: ['text', 'image'] } }));
  assert.ok(supportsVision({ architecture: { modality: 'text+image->text' } }));
  assert.ok(
    !supportsVision({ architecture: { modality: 'text->text', input_modalities: ['text'] } })
  );
  assert.ok(supportsVision({ capabilities: { vision: true } }));
  assert.ok(!supportsVision({ capabilities: { vision: false } }));
  assert.ok(supportsVision({ supported_parameters: ['tools', 'vision'] }));
  assert.ok(!supportsVision({ supported_parameters: ['tools'] }));
  assert.ok(!supportsVision(null));

  const catalog = {
    data: [
      {
        id: 'acme/paid-see:free',
        pricing: { prompt: '0.1', completion: '0' },
        supported_parameters: ['tools'],
        architecture: { input_modalities: ['text', 'image'] },
      },
      visionModel('acme/see-no-tools:free', false),
      freeModel('acme/text-tools:free', true),
      visionModel('acme/see-tools:free', true),
    ],
  };
  assert.equal(pickFreeToolModel(catalog), 'acme/text-tools:free');
  assert.equal(pickFreeToolModel(catalog, true), 'acme/see-tools:free');
  assert.equal(pickFreeToolModel({ data: [freeModel('acme/text-tools:free')] }, true), null);

  assert.ok(hasImageContent([imageMessage()]));
  assert.ok(hasImageContent([{ role: 'user', content: [{ type: 'image', source: {} }] }]));
  assert.ok(!hasImageContent([{ role: 'user', content: 'plain text' }]));
  assert.ok(!hasImageContent([{ role: 'user', content: [{ type: 'text', text: 'hi' }] }]));
  assert.ok(!hasImageContent([]));

  const messages = [
    { role: 'system', content: 'sys' },
    imageMessage('data:image/png;base64,OLD'),
    { role: 'assistant', content: null, tool_calls: [] },
    imageMessage('data:image/png;base64,MID'),
    imageMessage('data:image/png;base64,NEW'),
  ];
  const trimmed = limitImages(messages, 2);
  assert.equal(MAX_IMAGE_PARTS, 2);
  assert.equal(trimmed.length, messages.length);
  assert.deepEqual(trimmed[1].content[1], { type: 'text', text: '[earlier screenshot omitted]' });
  assert.equal(trimmed[3].content[1].image_url.url, 'data:image/png;base64,MID');
  assert.equal(trimmed[4].content[1].image_url.url, 'data:image/png;base64,NEW');
  // The input array is not changed.
  assert.equal(messages[1].content[1].type, 'image_url');
  assert.equal(trimmed[0], messages[0]);
  // The default keeps the newest two.
  assert.equal(limitImages(messages)[1].content[1].type, 'text');
  assert.equal(limitImages(messages)[3].content[1].type, 'image_url');
  // Bad cap values fall back to the default instead of dropping every image.
  assert.equal(limitImages(messages, null)[1].content[1].type, 'text');
  assert.equal(limitImages(messages, null)[3].content[1].type, 'image_url');
  assert.equal(limitImages(messages, 'nope')[3].content[1].type, 'image_url');
  assert.equal(limitImages(messages, 0)[3].content[1].type, 'text');
});

test('screenshots pick vision models and require image input on the free catalog', async () => {
  const catalog = {
    data: [freeModel('acme/text-tools:free', true), visionModel('acme/see-tools:free', true)],
  };
  const tools = [{ type: 'function', function: { name: 'computer_screenshot', parameters: {} } }];
  const run = async (req, models = catalog) => {
    const calls = [];
    const fake = async (url, opts) => {
      calls.push({ url, opts });
      if (url.endsWith('/models')) return json(200, models);
      const body = JSON.parse(opts.body);
      return json(200, {
        model: body.model,
        choices: [{ message: { role: 'assistant', content: 'ok' } }],
      });
    };
    const res = await step(req, fake, {});
    return { res, calls };
  };
  const chatBody = (out) =>
    JSON.parse(out.calls.find((c) => c.url === DEFAULT_BASE + 'chat/completions').opts.body);

  // Computer use allowed: prefer a vision+tool model from the first step.
  let out = await run({ model: '', vision: true, messages: [{ role: 'user', content: 'look' }], tools });
  assert.equal(out.res.ok, true);
  assert.equal(out.res.model, 'acme/see-tools:free');

  // An attached image alone requires a vision model and is sent as image_url.
  out = await run({ model: '', messages: [imageMessage(), { role: 'user', content: 'what is on screen?' }], tools });
  assert.equal(out.res.ok, true);
  assert.equal(out.res.model, 'acme/see-tools:free');
  assert.equal(chatBody(out).messages[0].content[1].type, 'image_url');

  // An explicit text-only model is fine until an image is attached, then refused
  // before any chat call is made.
  out = await run({ model: 'acme/text-tools:free', vision: true, messages: [{ role: 'user', content: 'look' }], tools });
  assert.equal(out.res.ok, true);
  assert.equal(out.res.model, 'acme/text-tools:free');
  out = await run({ model: 'acme/text-tools:free', messages: [imageMessage()], tools });
  assert.equal(out.res.ok, false);
  assert.match(out.res.error, /cannot read the screenshot/);
  assert.ok(!out.calls.some((c) => c.url.endsWith('/chat/completions')));

  // With no free vision+tool model, computer use still falls back to a text
  // tool model before a screenshot exists, but refuses once an image is attached.
  const textOnly = { data: [freeModel('acme/text-tools:free', true)] };
  out = await run({ model: '', vision: true, messages: [{ role: 'user', content: 'look' }], tools }, textOnly);
  assert.equal(out.res.ok, true);
  assert.equal(out.res.model, 'acme/text-tools:free');
  out = await run({ model: '', messages: [imageMessage()], tools }, textOnly);
  assert.equal(out.res.ok, false);
  assert.match(out.res.error, /No zero-price vision-capable tool model/);

  // BYOK endpoints skip the catalog and pass image parts through.
  const custom = [];
  const fakeCustom = async (url, opts) => {
    custom.push({ url, opts });
    return json(200, { model: 'my-vision', choices: [{ message: { role: 'assistant', content: 'seen' } }] });
  };
  const byok = await step(
    { base_url: 'http://127.0.0.1:9/v1', model: 'my-vision', messages: [imageMessage()], tools },
    fakeCustom,
    {}
  );
  assert.equal(byok.ok, true);
  assert.equal(custom.length, 1);
  assert.equal(JSON.parse(custom[0].opts.body).messages[0].content[1].type, 'image_url');

  // At most two screenshots are sent; older ones become a text note.
  const many = await run({
    model: '',
    messages: [imageMessage('data:a'), imageMessage('data:b'), imageMessage('data:c')],
    tools,
  });
  const parts = chatBody(many).messages.flatMap((m) => (Array.isArray(m.content) ? m.content : []));
  assert.equal(parts.filter((p) => p.type === 'image_url').length, 2);
  assert.ok(parts.some((p) => p.type === 'text' && p.text === '[earlier screenshot omitted]'));
});
