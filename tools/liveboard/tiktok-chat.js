// Live Board helper for Termux: reads the comments of a TikTok live and serves them to the game
// on 127.0.0.1:8765 (only this phone can reach it). Only comments are kept; gifts, follows and
// joins are ignored. It uses the unofficial tiktok-live-connector, so it can break when TikTok
// changes something.
//
// Once:   bash ~/lnx/tools/liveboard/setup.sh
// Each live (before you start playing):  tt
const http = require('http');
const lib = require('tiktok-live-connector');

const fs = require('fs');
const os = require('os');
const saved = os.homedir() + '/.liveboard-user';
let user = (process.argv[2] || '').replace(/^@/, '');
if (user) {
  try { fs.writeFileSync(saved, user + '\n'); } catch (e) {}
} else {
  try { user = fs.readFileSync(saved, 'utf8').trim(); } catch (e) {}
}
if (!user) {
  console.log('Usage: tt your_tiktok_username (it is remembered next time)');
  process.exit(1);
}

const KEEP = 200;
let list = [];
let total = 0;

function clean(text) {
  return String(text || '').replace(/[\t\r\n]+/g, ' ').trim().slice(0, 120);
}

function push(name, text) {
  name = clean(name);
  text = clean(text);
  if (!text) return;
  list.push([name || '?', text]);
  total += 1;
  if (list.length > KEEP) list.shift();
  console.log(name + ': ' + text);
}

http
  .createServer((req, res) => {
    const m = /since=(\w+)/.exec(req.url || '');
    const since = !m || m[1] === 'now' ? total : Number(m[1]);
    const first = total - list.length;
    const items = since >= total ? [] : list.slice(Math.max(0, since - first));
    res.writeHead(200, { 'Content-Type': 'text/plain; charset=utf-8' });
    res.end('next=' + total + '\n' + items.map((i) => i.join('\t')).join('\n'));
  })
  .listen(8765, '127.0.0.1', () => console.log('Serving on 127.0.0.1:8765'));

function connect() {
  const Class = lib.WebcastPushConnection || lib.TikTokLiveConnection;
  const conn = new Class(user);
  // Shows each kind of event once, so a silent chat can be told from a silent connection.
  const seen = new Set();
  const emit = conn.emit.bind(conn);
  conn.emit = (name, ...args) => {
    if (!seen.has(String(name))) {
      seen.add(String(name));
      console.log('[event] ' + String(name));
    }
    return emit(name, ...args);
  };
  const onChat = (d) => {
    const u = (d && d.user) || {};
    const who = (d && d.nickname) || u.nickname || u.uniqueId || (d && d.uniqueId);
    push(who, d && (d.comment || d.content || d.text));
  };
  conn.on('chat', onChat);
  if (lib.WebcastEvent && lib.WebcastEvent.CHAT && lib.WebcastEvent.CHAT !== 'chat') {
    conn.on(lib.WebcastEvent.CHAT, onChat);
  }
  conn.on('streamEnd', () => {
    console.log('The live ended. Bye!');
    process.exit(0);
  });
  const again = () => setTimeout(connect, 10000);
  conn.on('disconnected', () => {
    console.log('Disconnected, trying again in 10 s');
    again();
  });
  conn.connect().then(
    (state) => console.log('Connected to the live of @' + user + (state && state.roomId ? ' (room ' + state.roomId + ')' : '')),
    (e) => {
      console.log('Not connected (' + (e && e.message ? e.message : e) + '). Is the live on? Trying again in 10 s');
      again();
    }
  );
}
connect();
