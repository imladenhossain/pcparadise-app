// Only for testing the app on this PC (not part of the app).
// Throwaway test server: the shop's own API code, products from products.json, accounts and orders in a file here.
// Never reads .env, so it has no access to the live database, email or courier.
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';
import { mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { createRequire } from 'node:module';
const express = createRequire('E:/PC PARADISE/WEB/Mern/PC PARADISE WEB/server.js')('express');
const root = 'E:/PC PARADISE/WEB/Mern/PC PARADISE WEB/server/src/';
const here = join(tmpdir(), 'pcp-app-test');
mkdirSync(join(here, 'uploads'), { recursive: true });
for (const k of ['MONGODB_URI', 'STEADFAST_API_KEY', 'STEADFAST_SECRET_KEY', 'ADMIN_EMAILS']) delete process.env[k];
Object.assign(process.env, { NODE_ENV: 'development', UPLOAD_DIR: join(here, 'uploads'), BCRYPT_ROUNDS: '10', LOCAL_DB_FILE: join(here, 'db.json') });
const load = (f) => import(pathToFileURL(root + f).href);
const { createStore } = await load('store/index.ts');
const { createDb } = await load('db/index.ts');
const { createApp } = await load('app.ts');
const { SETTINGS_KEY } = await load('settings.ts');
if (process.env.MONGODB_URI) throw new Error('Live database setting found: stopped.');
const store = await createStore();
if (store.mode === 'mongodb') throw new Error('Connected to a real database: stopped.');
const db = createDb({ connected: false, filePath: process.env.LOCAL_DB_FILE });
const APP = 'D:/Android/target/dx/Mobile App-82ae1f5d/pc-paradise/debug/web/public';
const files = express.static(APP, { index: false });
// The app's test page: its files, and index.html for every page address.
const pages = (req, res) => files(req, res, () => res.sendFile('index.html', { root: APP, headers: { 'Cache-Control': 'no-store' } }));
const app = express();
app.use((req, res, next) => { const set = res.setHeader.bind(res); res.setHeader = (k, v) => (k === 'Content-Security-Policy' ? res : set(k, v)); next(); });
// Test switches, as if the shop did it in the admin panel: /test/status?no=A1B2C3&to=Shipped and /test/news?text=...
app.get('/test/status', async (req, res) => {
  const o = (await db.orders.findByPhone(req.query.phone)).find((x) => String(x.id).toLowerCase().endsWith(String(req.query.no).toLowerCase()));
  await db.orders.update(o.id, { status: req.query.to, history: [...(o.history || []), { status: req.query.to, at: new Date().toISOString() }] });
  res.json({ ok: true });
});
app.get('/test/news', async (req, res) => {
  await db.settings.set(SETTINGS_KEY, { ...((await db.settings.get(SETTINGS_KEY)) || {}), announcement: req.query.text ? { text: req.query.text, to: '/categories' } : null }, 'test');
  res.json({ ok: true });
});
app.use(createApp({ store, db, pages, sendMail: async () => {} }));
app.listen(5199, '127.0.0.1', () => console.log('test server ready', store.mode, db.mode));
