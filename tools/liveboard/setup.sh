#!/data/data/com.termux/files/usr/bin/bash
# One-time setup for the Live Board TikTok chat: installs what it needs and makes the `tt` command.
set -e
DIR="$(cd "$(dirname "$0")" && pwd)"
pkg install -y nodejs
cd "$DIR" && npm install tiktok-live-connector
read -r -p "TikTok username (without @): " NAME
NAME="${NAME#@}"
echo "$NAME" > "$HOME/.liveboard-user"
cat > "$PREFIX/bin/tt" <<EOT
#!/data/data/com.termux/files/usr/bin/bash
# Starts the TikTok chat for Live Board. "tt" uses the saved username, "tt name" changes it.
termux-wake-lock
trap 'termux-wake-unlock' EXIT
node "$DIR/tiktok-chat.js" "\$@"
EOT
chmod +x "$PREFIX/bin/tt"
echo
echo "Done. Each live, type:  tt"
