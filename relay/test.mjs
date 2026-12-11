// node --test relay/test.mjs : the relay's checks, with fetch replaced (nothing leaves the PC).
import test from "node:test";
import assert from "node:assert/strict";
import worker, { check, defang } from "./worker.js";

const good = { kind: "bug", message: "The radio crashes when I spawn it.", contact: "digger", launcher: "1.5.21", game: "27290801" };
const env = { DISCORD_WEBHOOK: "https://discord.test/api/webhooks/1/x" };

function post(body, headers = {}) {
  return new Request("https://relay.test/report", { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body), headers: { "cf-connecting-ip": headers.ip || "1.1.1.1" } });
}

// records every outgoing call and answers with `status`
function fakeFetch(status = 200, ghStatus = 201) {
  const calls = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response("{}", { status: String(url).includes("api.github.com") ? ghStatus : status });
  };
  return calls;
}

test("mentions never ping", () => {
  assert.equal(defang("hi @everyone and @here <@123> <@&9> <#5>"), "hi @​everyone and @​here <​@​123> <​@​&9> <​#5>");
});

test("checks kind, sizes and fields", () => {
  assert.equal(check({ ...good, kind: "rant" }), "kind must be bug or wish");
  assert.equal(check({ ...good, message: "  short  " }), "message too short");
  assert.equal(check({ ...good, message: "x".repeat(2001) }), "message too long");
  assert.equal(check({ ...good, contact: "y".repeat(41) }), "Discord name too long");
  assert.equal(check({ ...good, log: "z".repeat(60 * 1024) }), "log too long");
  assert.equal(check([]), "not a report");
  const r = check({ ...good, message: "  bad\u0007 thing happened  " });
  assert.equal(r.message, "bad thing happened");
});

test("a good report goes to Discord with no pings, and a log as a file", async () => {
  const calls = fakeFetch();
  const res = await worker.fetch(post({ ...good, message: "@everyone the radio crashes", log: "line 1\nline 2" }, { ip: "2.2.2.2" }), env, {});
  assert.equal(res.status, 200);
  assert.equal(calls.length, 1);
  assert.ok(calls[0].url.startsWith(env.DISCORD_WEBHOOK) && calls[0].url.endsWith("wait=true"));
  const form = calls[0].init.body;
  const payload = JSON.parse(form.get("payload_json"));
  assert.deepEqual(payload.allowed_mentions, { parse: [] });
  assert.ok(payload.embeds[0].description.startsWith("@​everyone"));
  assert.equal(await form.get("files[0]").text(), "line 1\nline 2");
});

test("bad input, too big, not set up, wrong path", async () => {
  fakeFetch();
  assert.equal((await worker.fetch(post("{nope", { ip: "3.3.3.3" }), env, {})).status, 400);
  assert.equal((await worker.fetch(post("x".repeat(70 * 1024), { ip: "3.3.3.3" }), env, {})).status, 413);
  assert.equal((await worker.fetch(post(good, { ip: "3.3.3.3" }), {}, {})).status, 503);
  assert.equal((await worker.fetch(new Request("https://relay.test/other", { method: "POST", body: "{}" }), env, {})).status, 404);
  assert.equal((await worker.fetch(new Request("https://relay.test/report"), env, {})).status, 405);
});

test("rate limited per address", async () => {
  fakeFetch();
  const codes = [];
  for (let i = 0; i < 6; i++) codes.push((await worker.fetch(post(good, { ip: "4.4.4.4" }), env, {})).status);
  assert.deepEqual(codes, [200, 200, 200, 200, 429, 429]);
  assert.equal((await worker.fetch(post(good, { ip: "5.5.5.5" }), env, {})).status, 200);
  // a rate limiting binding wins when there is one
  const limiter = { limit: async () => ({ success: false }) };
  assert.equal((await worker.fetch(post(good, { ip: "6.6.6.6" }), { ...env, LIMITER: limiter }, {})).status, 429);
});

test("Discord failing is a failure; GitHub is optional and does not fail the report", async () => {
  fakeFetch(500);
  assert.equal((await worker.fetch(post(good, { ip: "7.7.7.7" }), env, {})).status, 502);
  const calls = fakeFetch(200, 500);
  const gh = { ...env, GITHUB_TOKEN: "t", GITHUB_REPO: "someone/private-bugs" };
  assert.equal((await worker.fetch(post({ ...good, log: "a log" }, { ip: "8.8.8.8" }), gh, {})).status, 200);
  const issue = calls.find((c) => c.url === "https://api.github.com/repos/someone/private-bugs/issues");
  assert.ok(issue);
  const b = JSON.parse(issue.init.body);
  assert.equal(b.title, "[Bug] The radio crashes when I spawn it.");
  assert.ok(b.body.includes("<details><summary>Game log</summary>") && b.body.includes("a log"));
  // without the GitHub secrets, only Discord is called
  const only = fakeFetch();
  await worker.fetch(post(good, { ip: "9.9.9.9" }), env, {});
  assert.equal(only.length, 1);
});
