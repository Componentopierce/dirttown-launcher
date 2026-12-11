// Runs worker.js on this PC for testing, with a fake Discord: nothing leaves the PC.
//
//   node relay/dev_stub.mjs                 relay on http://127.0.0.1:8787/report, fake Discord on 127.0.0.1:8788
//   STUB_DISCORD=fail node relay/dev_stub.mjs   the fake Discord answers 500 (the launcher shows its failure)
//   STUB_OUT=<file>                         also appends every report the fake Discord got to that file
//
// Build a test launcher against it with DT_FEEDBACK_URL=http://127.0.0.1:8787/report.
import http from "node:http";
import fs from "node:fs";
import worker from "./worker.js";

const RELAY_PORT = Number(process.env.STUB_PORT || 8787);
const DISCORD_PORT = RELAY_PORT + 1;
const fail = process.env.STUB_DISCORD === "fail";

// the fake Discord webhook
http.createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const body = Buffer.concat(chunks);
  const r = new Request(`http://127.0.0.1${req.url}`, { method: req.method, headers: req.headers, body });
  const form = await r.formData();
  const payload = JSON.parse(form.get("payload_json"));
  const file = form.get("files[0]");
  const got = { payload, log: file ? await file.text() : null };
  console.log(`[fake discord] ${payload.embeds[0].title}: ${payload.embeds[0].description.slice(0, 80)}${file ? ` (+ log, ${file.size} bytes)` : ""}`);
  if (process.env.STUB_OUT) fs.appendFileSync(process.env.STUB_OUT, JSON.stringify(got) + "\n");
  res.writeHead(fail ? 500 : 200, { "content-type": "application/json" });
  res.end(fail ? '{"message":"stub failure"}' : '{"id":"1"}');
}).listen(DISCORD_PORT, "127.0.0.1");

const env = { DISCORD_WEBHOOK: `http://127.0.0.1:${DISCORD_PORT}/api/webhooks/0/stub` };

// the relay
http.createServer(async (req, res) => {
  const chunks = [];
  for await (const c of req) chunks.push(c);
  const init = { method: req.method, headers: req.headers };
  if (req.method !== "GET" && req.method !== "HEAD") init.body = Buffer.concat(chunks);
  const out = await worker.fetch(new Request(`http://127.0.0.1:${RELAY_PORT}${req.url}`, init), env, { waitUntil() {} });
  console.log(`[relay] ${req.method} ${req.url} -> ${out.status}`);
  res.writeHead(out.status, Object.fromEntries(out.headers));
  res.end(Buffer.from(await out.arrayBuffer()));
}).listen(RELAY_PORT, "127.0.0.1", () => console.log(`relay stub on http://127.0.0.1:${RELAY_PORT}/report${fail ? " (fake Discord fails)" : ""}`));
