// Native tool-calling transport for BuffDeck's tool loop.
//
// Standalone Node 22 ESM module (no imports from providers.mjs). The Rust side
// embeds this file and appends a small stdin/stdout reader that calls `step`.
// Default path: the Kilo AI Gateway free models, with the same zero-price
// verification rule as `providers.mjs`. Custom `base_url` skips the zero-price
// check and is for BYOK OpenAI-compatible endpoints (key in
// BUFFDECK_TOOL_API_KEY). Screenshots are attached as `image_url` parts when a
// vision-capable model is chosen; on the free gateway a model with no image
// input is refused once an image is present, and BYOK endpoints get the image
// parts. No network calls happen in tests.

export const DEFAULT_BASE = 'https://ai-gateway.kilo.ai/api/v1/';
export const DEFAULT_MAX_TOKENS = 2048;
export const MAX_TOKENS_CAP = 4096;
export const MAX_IMAGE_PARTS = 2;
const CATALOG_TIMEOUT_MS = 20000;
const CHAT_TIMEOUT_MS = 60000;

// Same rule as providers.mjs zeroPrice: explicit zero rates for every fee and
// a known free model id.
export function zeroPrice(m, id) {
  const p = m?.pricing;
  return (
    m?.id === id &&
    (id.endsWith(':free') ||
      id === 'upstage/solar-mini-4-5-free' ||
      id === 'stealth/glyph-cluster') &&
    p?.prompt === '0' &&
    p.completion === '0' &&
    Object.values(p).every((v) => v === 0 || /^0(\.0+)?$/.test(v))
  );
}

export function supportsTools(m) {
  if (Array.isArray(m?.supported_parameters)) return m.supported_parameters.includes('tools');
  if (typeof m?.capabilities?.tools === 'boolean') return m.capabilities.tools;
  return false;
}

// Catalog entries vary by gateway: OpenRouter-style `architecture`, a
// capabilities flag, or a `vision` entry in supported_parameters.
export function supportsVision(m) {
  const arch = m?.architecture;
  if (arch && typeof arch === 'object') {
    if (Array.isArray(arch.input_modalities)) return arch.input_modalities.includes('image');
    if (typeof arch.modality === 'string') return arch.modality.includes('image');
  }
  if (Array.isArray(m?.input_modalities)) return m.input_modalities.includes('image');
  const caps = m?.capabilities;
  if (caps && typeof caps.vision === 'boolean') return caps.vision;
  if (caps && typeof caps.image_input === 'boolean') return caps.image_input;
  if (Array.isArray(m?.supported_parameters)) return m.supported_parameters.includes('vision');
  return false;
}

export function pickFreeToolModel(catalog, needVision = false) {
  const list = Array.isArray(catalog?.data) ? catalog.data : [];
  const found = list.find(
    (m) =>
      m &&
      typeof m.id === 'string' &&
      zeroPrice(m, m.id) &&
      supportsTools(m) &&
      (!needVision || supportsVision(m))
  );
  return found ? found.id : null;
}

function modelLimit(limit) {
  const raw = limit === null || limit === undefined || limit === '' ? NaN : Number(limit);
  return Number.isFinite(raw) ? Math.max(0, Math.trunc(raw)) : 8;
}

// Verified zero-price model ids that support tools, in catalog order (max 8).
export function freeToolModels(catalog, limit = 8) {
  const list = Array.isArray(catalog?.data) ? catalog.data : [];
  const n = modelLimit(limit);
  const out = [];
  for (const m of list) {
    if (out.length >= n) break;
    if (m && typeof m.id === 'string' && zeroPrice(m, m.id) && supportsTools(m)) out.push(m.id);
  }
  return out;
}

// Verified zero-price model ids that support both tools and image input, in
// catalog order (max 8). These are the only models offered for computer use.
export function freeVisionToolModels(catalog, limit = 8) {
  const list = Array.isArray(catalog?.data) ? catalog.data : [];
  const n = modelLimit(limit);
  const out = [];
  for (const m of list) {
    if (out.length >= n) break;
    if (
      m &&
      typeof m.id === 'string' &&
      zeroPrice(m, m.id) &&
      supportsTools(m) &&
      supportsVision(m)
    ) {
      out.push(m.id);
    }
  }
  return out;
}

const isImagePart = (part) =>
  !!part && (part.type === 'image_url' || part.type === 'image');

// True when any message already carries an image part (a screenshot).
export function hasImageContent(messages) {
  if (!Array.isArray(messages)) return false;
  return messages.some(
    (msg) => Array.isArray(msg?.content) && msg.content.some(isImagePart)
  );
}

// Keep only the newest `maxImages` image parts; older screenshots become a
// short text note so repeated screenshots do not grow the request without a
// limit. The Rust loop trims before sending too; this is the provider-side
// guard for direct helper callers. Pure: the input messages are not changed.
export function limitImages(messages, maxImages = MAX_IMAGE_PARTS) {
  if (!Array.isArray(messages)) return [];
  const raw =
    maxImages === null || maxImages === undefined || maxImages === '' ? NaN : Number(maxImages);
  const n = Number.isFinite(raw) ? Math.max(0, Math.trunc(raw)) : MAX_IMAGE_PARTS;
  let seen = 0;
  const out = [];
  for (let i = messages.length - 1; i >= 0; i--) {
    const msg = messages[i];
    const content = msg?.content;
    if (!Array.isArray(content)) {
      out.push(msg);
      continue;
    }
    const copy = content.slice();
    for (let j = copy.length - 1; j >= 0; j--) {
      if (!isImagePart(copy[j])) continue;
      if (seen < n) {
        seen++;
      } else {
        copy[j] = { type: 'text', text: '[earlier screenshot omitted]' };
      }
    }
    out.push({ ...msg, content: copy });
  }
  return out.reverse();
}

export function clampMaxTokens(value) {
  const n = Number.isFinite(Number(value)) ? Math.trunc(Number(value)) : DEFAULT_MAX_TOKENS;
  return Math.min(Math.max(n, 256), MAX_TOKENS_CAP);
}

export function normalizeBase(raw) {
  const base = String(raw || DEFAULT_BASE).trim();
  return base.endsWith('/') ? base : base + '/';
}

export function authHeaders(env = process.env) {
  const headers = { Accept: 'application/json', 'Content-Type': 'application/json' };
  const key = typeof env?.BUFFDECK_TOOL_API_KEY === 'string' ? env.BUFFDECK_TOOL_API_KEY.trim() : '';
  if (key) headers.Authorization = 'Bearer ' + key;
  return headers;
}

// Fetch the free catalog once and return verified model ids for the picker.
// Throws on a network or HTTP error; no model is assumed from memory because
// zeroPrice, tools and vision are re-checked on every entry.
export async function listModels(fetchImpl = fetch, env = process.env) {
  const base = normalizeBase(DEFAULT_BASE);
  const headers = authHeaders(env);
  const catalog = await requestJson(
    base + 'models',
    { method: 'GET', headers },
    fetchImpl,
    CATALOG_TIMEOUT_MS,
    1,
    400
  );
  return { vision_tools: freeVisionToolModels(catalog), tools: freeToolModels(catalog) };
}

export function buildRequestBody(req, model) {
  const tools = Array.isArray(req?.tools) ? req.tools : [];
  const body = {
    model,
    messages: Array.isArray(req?.messages) ? req.messages : [],
    max_tokens: clampMaxTokens(req?.max_tokens),
    stream: false,
  };
  if (tools.length) {
    body.tools = tools;
    body.tool_choice = 'auto';
  }
  return body;
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function requestJson(url, options, fetchImpl, timeoutMs, retries, retryDelayMs) {
  let lastError = null;
  for (let attempt = 0; attempt <= retries; attempt++) {
    let res;
    try {
      res = await fetchImpl(url, {
        ...options,
        signal: AbortSignal.timeout(timeoutMs),
        credentials: 'omit',
        redirect: 'error',
        referrerPolicy: 'no-referrer',
        cache: 'no-store',
      });
    } catch (e) {
      throw new Error('Provider request failed: ' + (e?.message || String(e)));
    }
    if (res.ok) return await res.json();
    let detail = '';
    try {
      detail = String(await res.text()).trim().slice(0, 200);
    } catch {
      detail = '';
    }
    const message = 'Provider returned ' + res.status + (detail ? ': ' + detail : '');
    if ((res.status === 429 || res.status >= 500) && attempt < retries) {
      lastError = new Error(message);
      if (retryDelayMs > 0) await sleep(retryDelayMs * 2 ** attempt);
      continue;
    }
    throw new Error(message);
  }
  throw lastError || new Error('Provider request failed');
}

// One chat-completion step with tools. Returns
// `{ok:true, message, model, usage}` or `{ok:false, error}`.
export async function step(req, fetchImpl = fetch, env = process.env) {
  try {
    if (!req || typeof req !== 'object') return { ok: false, error: 'Bad tool request.' };
    const messages = limitImages(Array.isArray(req.messages) ? req.messages : []);
    const hasImage = hasImageContent(messages);
    const preferVision = hasImage || req.vision === true;
    const custom = typeof req.base_url === 'string' && req.base_url.trim() !== '';
    const base = normalizeBase(custom ? req.base_url : DEFAULT_BASE);
    const headers = authHeaders(env);
    const retries = 2;
    const delay = Number.isFinite(Number(req.retry_delay_ms))
      ? Math.max(0, Number(req.retry_delay_ms))
      : 800;
    let model = typeof req.model === 'string' ? req.model.trim() : '';
    if (custom) {
      if (!model) return { ok: false, error: 'A custom base_url needs an explicit --model.' };
    } else {
      const catalog = await requestJson(
        base + 'models',
        { method: 'GET', headers },
        fetchImpl,
        CATALOG_TIMEOUT_MS,
        retries,
        delay
      );
      if (!model) {
        model = pickFreeToolModel(catalog, preferVision);
        // With computer use on but no screenshot yet, a plain tool model is fine.
        if (!model && preferVision && !hasImage) model = pickFreeToolModel(catalog);
        if (!model) {
          return {
            ok: false,
            error: hasImage
              ? 'No zero-price vision-capable tool model found; pass a vision --model <free-model-id> or run without --allow-computer.'
              : 'No zero-price tool-capable model found; pass --model <free-model-id>.',
          };
        }
      } else {
        const entry = Array.isArray(catalog?.data)
          ? catalog.data.find((m) => m?.id === model)
          : null;
        if (!entry) return { ok: false, error: `Model '${model}' is not in the free catalog.` };
        if (!zeroPrice(entry, model)) {
          return {
            ok: false,
            error: `Model '${model}' is not a verified zero-price model; request blocked.`,
          };
        }
        if (hasImage && !supportsVision(entry)) {
          return {
            ok: false,
            error: `Model '${model}' has no image input in the free catalog and cannot read the screenshot; pass a vision-capable free model or turn off computer use.`,
          };
        }
      }
    }
    const body = buildRequestBody({ ...req, messages }, model);
    const answer = await requestJson(
      base + 'chat/completions',
      { method: 'POST', headers, body: JSON.stringify(body) },
      fetchImpl,
      CHAT_TIMEOUT_MS,
      retries,
      delay
    );
    const message = answer?.choices?.[0]?.message;
    if (!message || typeof message !== 'object') {
      return { ok: false, error: 'Provider returned no choices[0].message.' };
    }
    if (!custom && answer.model && answer.model !== model) {
      return { ok: false, error: `Unexpected model response '${answer.model}'; stopped.` };
    }
    return { ok: true, message, model, usage: answer.usage ?? null };
  } catch (e) {
    return { ok: false, error: e?.message || String(e) };
  }
}
