/**
 * vrl-api-fallback
 *
 * Sits in front of api.velocityrl.tech. For a small allowlist of safe-to-cache
 * GET routes (item/feature data, the prepatched manifest + artifacts, steam
 * profile lookups, thumbnails), it tries the real origin first, stores a copy
 * of every successful response in R2, and serves that stored copy if the
 * origin is unreachable or returns a server error. Everything else (POSTs,
 * auth, workshop uploads, /health) passes straight through to origin with no
 * caching or fallback semantics, so we never serve stale data where staleness
 * would be wrong instead of just old.
 *
 * Origin is reached via origin.velocityrl.tech, a DNS-only (grey-cloud) record
 * pointing at the same VPS IP as api.velocityrl.tech, so this Worker never
 * calls back into itself.
 *
 * Why this is safe for the prepatched routes specifically: the client
 * (prepatched.rs) refuses to install anything unless the manifest's
 * game_version matches the locally installed game, and verifies every
 * downloaded file's exact size + SHA-256 against the manifest before moving
 * it into place. A stale manifest+artifact pair either still matches (safe,
 * nothing to do) or doesn't match (safe, client errors out and asks the user
 * to retry) -- it can never result in corrupt or mismatched files being
 * installed. Loosest claim about safety only; still governed by the client.
 */

const FALLBACK_PREFIXES = [
  "/items.json",
  "/v2/features.json",
  "/v2/rl/products",
  "/v2/rl/categories",
  "/v2/rl/attributes",
  "/v2/rl/meta",
  "/v2/rl/prepatched/",
  "/v1/steam/user/",
  "/thumbnails/",
  "/latest.json",
];

// Never fall back on these -- they report real origin state and must not lie.
const NEVER_FALLBACK = ["/health", "/vrl-health"];

// The Worker's own hostname: a Worker's subrequest to a route it serves goes
// straight to the origin server (Cloudflare never re-runs the Worker on it),
// using the proxied api.velocityrl.tech DNS record and the server's existing
// certificate for that name.
const ORIGIN_HOST = "https://api.velocityrl.tech";

// Served only from R2 (never the VPS): the RLIM prepatched channel and the
// rlimDev channel test builds read. Installers are not hosted here; they come
// from GitHub releases.
const R2_ONLY_PREFIXES = ["/v2/rl/prepatched/rlim/", "/v2/rl/prepatched/rlimDev/"];

// The app gives up after ~5s, so the origin gets 3s to answer before we fall
// back. After a failure, skip the origin for 30s (per isolate) so following
// requests are served from R2 immediately instead of each waiting again.
const ORIGIN_TIMEOUT_MS = 3000;
const ORIGIN_DOWN_BACKOFF_MS = 30000;
let originDownUntil = 0;

async function serveFromR2(env, key, method) {
  const obj = await env.FALLBACK_BUCKET.get(key);
  if (!obj) {
    return new Response(JSON.stringify({ error: "not published", path: "/" + key }), {
      status: 404,
      headers: { "content-type": "application/json", "cache-control": "no-store" },
    });
  }
  const headers = new Headers({
    "content-type": (obj.httpMetadata && obj.httpMetadata.contentType) || "application/octet-stream",
    "content-length": String(obj.size),
    etag: obj.httpEtag,
    "cache-control": "no-store",
    "x-vrl-fallback": "r2",
  });
  if (key.startsWith("download/")) {
    // Save as a file with its own name instead of displaying it.
    headers.set("content-disposition", `attachment; filename="${key.split("/").pop()}"`);
  }
  return new Response(method === "HEAD" ? null : obj.body, { status: 200, headers });
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const originUrl = ORIGIN_HOST + url.pathname + (url.search || "");

    // Opt-in bot-detector training data. Stored under telemetry/, which no
    // public route serves; read back only with the operator secret.
    if (url.pathname === "/v2/rl/telemetry/bot") {
      return handleTelemetry(request, env);
    }
    if (url.pathname === "/__telemetry") {
      return handleTelemetryExport(request, env, url);
    }

    if (url.pathname === "/__seed") {
      return handleSeed(request, env, url);
    }

    // R2-only paths (RLIM prepatched channel, app downloads) are published
    // straight to the bucket and never live on the VPS: serve them first so
    // the origin can never override or shadow them.
    if (R2_ONLY_PREFIXES.some((p) => url.pathname.startsWith(p))) {
      if (request.method !== "GET" && request.method !== "HEAD") {
        return new Response("Method not allowed", { status: 405 });
      }
      return serveFromR2(env, cacheKeyFor(url), request.method);
    }

    if (NEVER_FALLBACK.includes(url.pathname)) {
      return passthrough(originUrl, request, 10000);
    }

    if (request.method !== "GET" && request.method !== "HEAD") {
      return passthrough(originUrl, request, 20000);
    }

    if (!isFallbackEligible(url.pathname)) {
      return passthrough(originUrl, request, 15000);
    }

    const key = cacheKeyFor(url);

    if (Date.now() < originDownUntil) {
      return serveFallback(env, key, url, "origin recently unreachable; serving stored copy");
    }

    let originResp;
    try {
      originResp = await fetch(originUrl, {
        method: request.method,
        headers: cleanHeaders(request.headers),
        signal: AbortSignal.timeout(ORIGIN_TIMEOUT_MS),
      });
    } catch (err) {
      originDownUntil = Date.now() + ORIGIN_DOWN_BACKOFF_MS;
      return serveFallback(env, key, url, `origin unreachable: ${String(err && err.message ? err.message : err)}`);
    }

    if (originResp.status >= 500) {
      originDownUntil = Date.now() + ORIGIN_DOWN_BACKOFF_MS;
      return serveFallback(env, key, url, `origin returned ${originResp.status}`);
    }

    if (!originResp.ok) {
      // Legitimate 4xx (e.g. 404 for an unknown item id) -- not a fallback case.
      return originResp;
    }

    const buf = await originResp.arrayBuffer();
    const contentType = originResp.headers.get("content-type") || "application/octet-stream";
    ctx.waitUntil(
      env.FALLBACK_BUCKET.put(key, buf, {
        httpMetadata: { contentType },
        customMetadata: { fetchedAt: String(Date.now()), sourcePath: url.pathname + url.search },
      })
    );
    return new Response(buf, {
      status: originResp.status,
      headers: { "content-type": contentType, "x-vrl-fallback": "live" },
    });
  },
};

function isFallbackEligible(pathname) {
  return FALLBACK_PREFIXES.some((p) => pathname === p || pathname.startsWith(p));
}

function cacheKeyFor(url) {
  let key = url.pathname.replace(/^\//, "");
  if (url.search) {
    key += "__" + encodeURIComponent(url.search);
  }
  return key;
}

async function serveFallback(env, key, url, reason) {
  const obj = await env.FALLBACK_BUCKET.get(key);
  if (!obj) {
    return new Response(
      JSON.stringify({ error: "origin unavailable and no cached fallback stored yet", reason, path: url.pathname }),
      { status: 503, headers: { "content-type": "application/json" } }
    );
  }
  const fetchedAt = Number(obj.customMetadata && obj.customMetadata.fetchedAt || 0);
  const ageSeconds = fetchedAt ? Math.round((Date.now() - fetchedAt) / 1000) : -1;
  const contentType = (obj.httpMetadata && obj.httpMetadata.contentType) || "application/octet-stream";
  return new Response(obj.body, {
    status: 200,
    headers: {
      "content-type": contentType,
      "x-vrl-fallback": "stale",
      "x-vrl-fallback-age-seconds": String(ageSeconds),
      "x-vrl-fallback-reason": reason,
    },
  });
}

function cleanHeaders(headers) {
  const h = new Headers(headers);
  // Pass the real client IP on: the VPS otherwise only sees Cloudflare's
  // addresses. Trust these headers only on requests from Cloudflare.
  const clientIp = headers.get("cf-connecting-ip");
  if (clientIp) {
    h.set("x-real-ip", clientIp);
    h.set("x-forwarded-for", clientIp);
  }
  h.delete("host");
  h.delete("cf-connecting-ip");
  h.delete("cf-ray");
  h.delete("cf-visitor");
  return h;
}

async function passthrough(originUrl, request, timeoutMs) {
  try {
    const resp = await fetch(originUrl, {
      method: request.method,
      headers: cleanHeaders(request.headers),
      body: ["GET", "HEAD"].includes(request.method) ? undefined : request.body,
      signal: AbortSignal.timeout(timeoutMs),
    });
    return resp;
  } catch (err) {
    return new Response(
      JSON.stringify({ error: "origin unavailable", detail: String(err && err.message ? err.message : err) }),
      { status: 502, headers: { "content-type": "application/json" } }
    );
  }
}

const TELEMETRY_MAX_BYTES = 512 * 1024;
const STAT_NAME = /^[A-Za-z0-9_]{1,40}$/;

/** Numeric stats by segment; anything that is not a number is dropped. */
function cleanStats(list) {
  if (!Array.isArray(list)) return [];
  return list.slice(0, 150).map((s) => ({
    type: STAT_NAME.test((s && s.type || "").replace(/-/g, "_")) ? s.type : "",
    playlist: Number.isInteger(s && s.playlist) ? s.playlist : null,
    season: Number.isInteger(s && s.season) ? s.season : null,
    values: Object.fromEntries(
      Object.entries((s && s.values) || {}).filter(([k, v]) => STAT_NAME.test(k) && Number.isFinite(v)).slice(0, 80)
    ),
  }));
}

/** Copy only the expected fields, so nothing else a client sends is kept. */
function cleanTelemetry(body) {
  if (!body || body.v !== 1 || !["match", "report"].includes(body.kind)) return null;
  if (!Array.isArray(body.players) || body.players.length < 1 || body.players.length > 16) return null;
  const players = [];
  for (const p of body.players) {
    const entries = Object.entries((p && p.features) || {});
    if (!entries.length || entries.length > 40 || !Number.isFinite(p.score)) return null;
    if (!entries.every(([k, v]) => /^[a-z0-9_]{1,32}$/.test(k) && Number.isFinite(v))) return null;
    players.push({ features: Object.fromEntries(entries), score: p.score, reported: p.reported === true, stats: cleanStats(p.stats) });
  }
  const app = /^[0-9A-Za-z.-]{1,20}$/.test(body.app) ? body.app : "";
  return { v: 1, app, kind: body.kind, players };
}

async function handleTelemetry(request, env) {
  if (request.method !== "POST") return new Response("POST only", { status: 405 });
  const text = await request.text();
  if (text.length > TELEMETRY_MAX_BYTES) return new Response("too large", { status: 413 });
  let clean = null;
  try {
    clean = cleanTelemetry(JSON.parse(text));
  } catch (_) {}
  if (!clean) return new Response("bad request", { status: 400 });
  // No IP address or other request details are stored.
  const day = new Date().toISOString().slice(0, 10);
  await env.FALLBACK_BUCKET.put(`telemetry/bot/${day}/${crypto.randomUUID()}.json`, JSON.stringify(clean), {
    httpMetadata: { contentType: "application/json" },
  });
  return new Response(null, { status: 204 });
}

/** GET /__telemetry?cursor=... with the SEED_SECRET bearer token. */
async function handleTelemetryExport(request, env, url) {
  const auth = request.headers.get("authorization") || "";
  if (!env.SEED_SECRET || auth !== `Bearer ${env.SEED_SECRET}`) return new Response("unauthorized", { status: 401 });
  const page = await env.FALLBACK_BUCKET.list({
    prefix: "telemetry/bot/",
    limit: 200,
    cursor: url.searchParams.get("cursor") || undefined,
  });
  const items = [];
  for (const o of page.objects) {
    const obj = await env.FALLBACK_BUCKET.get(o.key);
    if (obj) items.push(await obj.json());
  }
  return Response.json({ items, cursor: page.truncated ? page.cursor : null });
}

/**
 * Manual re-seed endpoint, used only from the operator's own machine to prime
 * the fallback store with a known-good copy (e.g. before origin has ever
 * succeeded through this Worker, or to push a manifest.json copied off the
 * VPS directly). Requires the SEED_SECRET Worker secret as a bearer token.
 *
 *   PUT /__seed?path=/items.json
 *   Authorization: Bearer <SEED_SECRET>
 *   Content-Type: application/json
 *   <body>
 */
async function handleSeed(request, env, url) {
  if (request.method !== "PUT") {
    return new Response("PUT only", { status: 405 });
  }
  const auth = request.headers.get("authorization") || "";
  const expected = `Bearer ${env.SEED_SECRET}`;
  if (!env.SEED_SECRET || auth !== expected) {
    return new Response("unauthorized", { status: 401 });
  }
  const targetPath = url.searchParams.get("path");
  if (!targetPath || !isFallbackEligible(targetPath)) {
    return new Response("path missing or not in fallback allowlist", { status: 400 });
  }
  const targetUrl = new URL(ORIGIN_HOST + targetPath);
  const key = cacheKeyFor(targetUrl);
  const buf = await request.arrayBuffer();
  const contentType = request.headers.get("content-type") || "application/octet-stream";
  await env.FALLBACK_BUCKET.put(key, buf, {
    httpMetadata: { contentType },
    customMetadata: { fetchedAt: String(Date.now()), sourcePath: targetPath, seeded: "manual" },
  });
  return new Response(JSON.stringify({ ok: true, key, bytes: buf.byteLength }), {
    headers: { "content-type": "application/json" },
  });
}
