#!/data/data/com.termux/files/usr/bin/bash
# Live Board: pemasang komentar TikTok untuk Termux. Jalankan sekali:
#   bash ~/storage/downloads/liveboard-setup.sh
# Setelah itu cukup ketik:  tt   (ganti akun: tt ganti)
set -e
echo "== Live Board setup =="
if [ -z "$PREFIX" ] || [ ! -d "$PREFIX/bin" ]; then
  echo "Skrip ini harus dijalankan di Termux."; exit 1
fi
echo "[1/4] Memperbarui paket (bisa agak lama)..."
yes | pkg upgrade -y >/dev/null 2>&1 || pkg upgrade -y || true
echo "[2/4] Memasang nodejs..."
pkg install -y nodejs
if ! node -v >/dev/null 2>&1; then
  echo "Node gagal jalan. Tutup Termux, buka lagi, lalu jalankan skrip ini sekali lagi."; exit 1
fi
DIR="$HOME/liveboard"
mkdir -p "$DIR"
cat > "$DIR/tiktok-chat.js" <<'LBEOF'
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

LBEOF
cd "$DIR"
echo "[3/4] Memasang tiktok-live-connector..."
if ! npm install tiktok-live-connector; then
  echo "Gagal memasang. Cek internet lalu jalankan skrip ini lagi."; exit 1
fi
echo "[4/4] Membuat perintah tt..."
read -r -p "Username TikTok (tanpa @): " NAME
NAME="${NAME#@}"
echo "$NAME" > "$HOME/.liveboard-user"
cat > "$PREFIX/bin/tt" <<'EOT'
#!/data/data/com.termux/files/usr/bin/bash
# tt = mulai komentar TikTok untuk Live Board. "tt ganti" = ganti akun.
if [ "$1" = "ganti" ]; then
  read -r -p "Username TikTok baru (tanpa @): " N
  echo "${N#@}" > "$HOME/.liveboard-user"
fi
termux-wake-lock 2>/dev/null
trap 'termux-wake-unlock 2>/dev/null' EXIT
cd "$HOME/liveboard" && node tiktok-chat.js
EOT
chmod +x "$PREFIX/bin/tt"
echo
echo "Selesai! Tiap mau live, ketik:  tt"
