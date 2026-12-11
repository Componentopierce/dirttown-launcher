// Dirt Town launcher: the Bugs and wishes relay (a Cloudflare Worker).
//
// The launcher POSTs a report here as JSON; this Worker checks it and passes it on to a Discord channel through a
// webhook, and, when set up, also opens an issue in a private GitHub repository. The launcher never holds the webhook
// or the token: they are this Worker's secrets, set with `wrangler secret put` (see README.md). Nothing secret is in
// this file.
//
// Secrets (Cloudflare dashboard or `wrangler secret put NAME`):
//   DISCORD_WEBHOOK   required: the webhook URL of the bug-report channel (not the release channel's)
//   GITHUB_TOKEN      optional: a fine-grained token with "Issues: read and write" on the private repo only
//   GITHUB_REPO       optional: "owner/name" of that private repo; with both set, every report is also an issue
// Binding (optional, wrangler.toml): LIMITER, a rate limiting binding; without it a simple per-instance limit is used.

const MAX_BODY = 64 * 1024; // the whole request
const MAX_MESSAGE = 2000;
const MIN_MESSAGE = 10;
const MAX_CONTACT = 40;
const MAX_LOG = 52 * 1024;
const KINDS = { bug: "Bug", wish: "Wish" };
// the simple limit: this many reports per address per window, per Worker instance
const LIMIT = 4;
const WINDOW_MS = 10 * 60 * 1000;
const seen = new Map();

function reply(status, body) {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
}

// No pings: an @ can never become a mention (also stopped by allowed_mentions below), and Discord's
// <@id> / <@&role> / <#channel> forms are broken up.
export function defang(s) {
  return String(s)
    .replace(/@/g, "@​")
    .replace(/<([@#&!:])/g, "<​$1");
}

// Plain text from the player: control characters out (tabs and new lines stay), trimmed.
function clean(s) {
  return String(s ?? "").replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f]/g, "").trim();
}

export function check(r) {
  if (!r || typeof r !== "object" || Array.isArray(r)) return "not a report";
  if (!(r.kind in KINDS)) return "kind must be bug or wish";
  const message = clean(r.message);
  if ([...message].length < MIN_MESSAGE) return "message too short";
  if ([...message].length > MAX_MESSAGE) return "message too long";
  const contact = clean(r.contact);
  if ([...contact].length > MAX_CONTACT) return "Discord name too long";
  if (r.log != null && (typeof r.log !== "string" || r.log.length > MAX_LOG)) return "log too long";
  return {
    kind: r.kind,
    message,
    contact,
    launcher: clean(r.launcher).slice(0, 20) || "?",
    game: clean(r.game).slice(0, 20) || "?",
    log: r.log ? String(r.log) : null,
  };
}

async function limited(env, ip) {
  if (env.LIMITER && typeof env.LIMITER.limit === "function") {
    const { success } = await env.LIMITER.limit({ key: ip });
    return !success;
  }
  const now = Date.now();
  const times = (seen.get(ip) || []).filter((t) => now - t < WINDOW_MS);
  if (times.length >= LIMIT) {
    seen.set(ip, times);
    return true;
  }
  times.push(now);
  seen.set(ip, times);
  if (seen.size > 5000) seen.clear(); // keep the instance's memory small
  return false;
}

async function toDiscord(env, r) {
  const fields = [
    { name: "Launcher", value: defang(r.launcher), inline: true },
    { name: "Game build", value: defang(r.game), inline: true },
    { name: "Discord name", value: r.contact ? defang(r.contact) : "(none given)", inline: true },
  ];
  if (r.log) fields.push({ name: "Log", value: "attached (game-log.txt)", inline: true });
  const payload = {
    username: "Dirt Town bugs and wishes",
    allowed_mentions: { parse: [] },
    embeds: [{
      title: `${KINDS[r.kind]}${r.contact ? " from " + defang(r.contact) : ""}`,
      description: defang(r.message),
      color: r.kind === "bug" ? 0xb33a2b : 0x3d762c,
      fields,
      timestamp: new Date().toISOString(),
    }],
  };
  const form = new FormData();
  form.append("payload_json", JSON.stringify(payload));
  if (r.log) form.append("files[0]", new Blob([r.log], { type: "text/plain" }), "game-log.txt");
  const res = await fetch(env.DISCORD_WEBHOOK + (env.DISCORD_WEBHOOK.includes("?") ? "&" : "?") + "wait=true", { method: "POST", body: form });
  return res.ok;
}

async function toGitHub(env, r) {
  const first = r.message.split("\n")[0].slice(0, 80);
  let body = `${r.message}\n\n| | |\n|---|---|\n| Kind | ${KINDS[r.kind]} |\n| Discord name | ${r.contact || "(none given)"} |\n| Launcher | ${r.launcher} |\n| Game build | ${r.game} |\n`;
  if (r.log) body += `\n<details><summary>Game log</summary>\n\n\`\`\`\n${r.log.replace(/```/g, "'''").slice(-60000)}\n\`\`\`\n</details>\n`;
  const res = await fetch(`https://api.github.com/repos/${env.GITHUB_REPO}/issues`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${env.GITHUB_TOKEN}`,
      accept: "application/vnd.github+json",
      "user-agent": "dirttown-feedback-relay",
      "x-github-api-version": "2022-11-28",
    },
    body: JSON.stringify({ title: `[${KINDS[r.kind]}] ${first}`, body: defang(body) }),
  });
  return res.ok;
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    if (url.pathname !== "/report") return reply(404, { ok: false, error: "not found" });
    if (request.method !== "POST") return reply(405, { ok: false, error: "POST only" });
    if (!env.DISCORD_WEBHOOK) return reply(503, { ok: false, error: "the relay is not set up yet" });
    if (Number(request.headers.get("content-length") || 0) > MAX_BODY) return reply(413, { ok: false, error: "report too big" });
    const raw = await request.text();
    if (raw.length > MAX_BODY) return reply(413, { ok: false, error: "report too big" });
    let r;
    try {
      r = check(JSON.parse(raw));
    } catch {
      return reply(400, { ok: false, error: "not a report" });
    }
    if (typeof r === "string") return reply(400, { ok: false, error: r });
    const ip = request.headers.get("cf-connecting-ip") || "local";
    if (await limited(env, ip)) return reply(429, { ok: false, error: "too many reports, wait a few minutes" });
    // GitHub is the extra copy: started alongside, and a failure there does not fail the report
    const gh = env.GITHUB_TOKEN && env.GITHUB_REPO ? toGitHub(env, r).catch(() => false) : null;
    let ok = false;
    try {
      ok = await toDiscord(env, r);
    } catch {
      ok = false;
    }
    if (gh) {
      if (ctx && typeof ctx.waitUntil === "function") ctx.waitUntil(gh);
      else await gh;
    }
    if (!ok) return reply(502, { ok: false, error: "could not pass the report on" });
    return reply(200, { ok: true });
  },
};
