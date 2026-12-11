# Bugs and wishes relay

The launcher's **Bugs & wishes** page sends each report here. This small Cloudflare Worker checks it and posts it to a
Discord channel of yours, and if you want, also opens an issue in a private GitHub repo. The launcher never holds
the webhook or a token, only this Worker's address. Nothing secret is in this folder.

What the Worker does with a report:

- takes only `POST /report` with a JSON body of 64 KB at most;
- checks it: kind is `bug` or `wish`, message 10 to 2000 letters, Discord name at most 40, log at most 52 KB;
- limits each address to 4 reports per 10 minutes (or Cloudflare's own rate limiter, see `wrangler.toml`);
- breaks every `@` and `<@id>` so nothing in a report can ping anyone, and tells Discord to allow no mentions;
- posts it to your Discord channel, with the log as a `game-log.txt` file when the player attached one;
- also opens a GitHub issue, only if you set the two GitHub secrets. If GitHub fails, the report still counts.

## Set it up (about 15 minutes, all free)

You do these steps yourself: they need your own accounts.

1. **The Discord channel.** In your server, make a channel for reports (for example `#bugs-and-wishes`), separate
   from the release channel. Channel settings, Integrations, Webhooks, New Webhook, Copy Webhook URL. Keep that URL
   private: anyone who has it can post in that channel.
2. **The Cloudflare account.** Sign up at dash.cloudflare.com (the free plan is enough). Install Node.js if it is not
   on your PC yet.
3. **Put the Worker online.** In a terminal, in this `relay` folder:
   ```
   npx wrangler login
   npx wrangler deploy
   ```
   It prints the Worker's address, for example `https://dirttown-feedback.<your-name>.workers.dev`.
4. **Give it the webhook.** Still in `relay`:
   ```
   npx wrangler secret put DISCORD_WEBHOOK
   ```
   and paste the webhook URL from step 1 when it asks. It is stored by Cloudflare, not in any file.
5. **Optional: GitHub issues.** Make a **private** repo for reports (for example `dirttown-bugs`). On GitHub, Settings,
   Developer settings, Fine-grained tokens, Generate: only that repo, permission "Issues: Read and write". Then:
   ```
   npx wrangler secret put GITHUB_TOKEN
   npx wrangler secret put GITHUB_REPO
   ```
   For `GITHUB_REPO`, enter `your-name/dirttown-bugs`. Leave both out and reports go to Discord only.
6. **Build the launcher with the address.** The address goes in at build time:
   ```
   set DT_FEEDBACK_URL=https://dirttown-feedback.<your-name>.workers.dev/report
   cargo build --release
   ```
   A launcher built without `DT_FEEDBACK_URL` has no Bugs & wishes page.

To turn reports off later: `npx wrangler delete` in this folder (old launchers then say they could not reach the
report box), or delete the webhook in Discord.

## Test on this PC

`node --test test.mjs` runs the Worker's checks with nothing sent anywhere.

`node dev_stub.mjs` runs the Worker at `http://127.0.0.1:8787/report` with a fake Discord that prints what it got
(`STUB_DISCORD=fail` makes the fake Discord fail). Build a test launcher with
`DT_FEEDBACK_URL=http://127.0.0.1:8787/report` and send a report from its Bugs & wishes page.
