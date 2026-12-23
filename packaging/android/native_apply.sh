#!/usr/bin/env bash
# The native mods' horizon-mixins bundles applied to a checkout of this repository, in place, so that the
# normal APK build (the dev APK workflow) compiles them into the game. The same steps as native_build.sh up to
# its build; run from a clean checkout, before anything else is prepared in it.
#
#   native_apply.sh SOURCE BUNDLE...
set -euo pipefail

MIXINS_GIT=https://github.com/horizon-rust/horizon-mixins
MIXINS_REV=4b21053b491513f3991272cca1898e39889de06c

fail() { echo "native_build: $*" >&2; exit 1; }
[ $# -ge 2 ] || fail "usage: native_apply.sh SOURCE BUNDLE..."
source=$(cd "$1" && pwd)
shift 1
cache=${NATIVE_CACHE:-$HOME/.cache/horizon-native}
profile=${PROFILE:-fast}
mkdir -p "$cache"

tools=$cache/mixins-${MIXINS_REV:0:12}
if [ ! -x "$tools/bin/horizon-mixins" ]; then
  cargo install --locked --git "$MIXINS_GIT" --rev "$MIXINS_REV" --root "$tools" horizon-mixins-cli
fi

commit=$(git -C "$source" rev-parse HEAD)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

mkdir "$work/source"
git -C "$source" archive --format=tar HEAD | tar -x -C "$work/source"
find "$work/source" -type l -delete
echo "$commit" > "$work/source/.horizon-revision"
python3 - "$work/source/native-hooks.json" <<'PY'
import json, sys
path = sys.argv[1]
doc = json.load(open(path, encoding="utf-8"))
for hook in doc.get("hooks", []):
    hook.setdefault("version", 1)
json.dump(doc, open(path, "w", encoding="utf-8"), indent=2)
open(path, "a").write("\n")
PY

manifest=crates/horizon-android/Cargo.toml
lib_line='path = "../horizon-client/src/android_lib.rs"'
grep -qxF "$lib_line" "$work/source/$manifest" || fail "$manifest no longer has: $lib_line"
sed -i "s|^path = \"../horizon-client/src/android_lib.rs\"\$|path = \"plan-stub.rs\"|" "$work/source/$manifest"
: > "$work/source/crates/horizon-android/plan-stub.rs"

lib_attr='#![cfg_attr(not(target_os = "android"), forbid(unsafe_code))]'
lib_attr_alt='#![forbid(unsafe_code)]'
(grep -qxF "$lib_attr" "$work/source/crates/horizon-client/src/lib.rs" || grep -qxF "$lib_attr_alt" "$work/source/crates/horizon-client/src/lib.rs") || fail "crates/horizon-client/src/lib.rs no longer has: $lib_attr"
grep -vxF "$lib_attr" "$work/source/crates/horizon-client/src/lib.rs" | grep -vxF "$lib_attr_alt" > "$work/lib.rs"
cp "$work/lib.rs" "$work/source/crates/horizon-client/src/lib.rs"

mkdir -p "$work/raw_bundles" "$work/mods" "$work/api_mods" "$work/native_data" "$work/native_content"
python3 "$source/packaging/android/native_stage_bundles.py" "$work" "$commit" "$@"
python3 "$source/packaging/android/native_mod_adapt.py" "$work/source" "$work/mods"

key=$(
  {
    echo "$commit $profile $MIXINS_REV"
    (cd "$work/mods" && find . -type f -print0 | sort -z | xargs -0 sha256sum)
  } | sha256sum | cut -c1-16
)
echo "native_build: build $key of $commit with $(ls "$work/mods" | tr '\n' ' ')"

mkdir -p "$work/api_only_mods"
for d in "$work/mods"/*; do
  [ -d "$d" ] || continue
  if [ -f "$d/.api_only" ]; then
    mv "$d" "$work/api_only_mods/"
  fi
done

cargo fetch --manifest-path "$work/source/Cargo.toml" > /dev/null
if [ -n "$(ls -A "$work/mods" 2>/dev/null)" ]; then
  "$tools/bin/horizon-mixins" apply --workspace "$work/source" --mods "$work/mods" --out "$work/stage"
else
  cp -a "$work/source" "$work/stage"
fi

for d in "$work/api_only_mods"/*; do
  [ -d "$d" ] && mv "$d" "$work/mods/"
done

cp "$work/stage_mods.json" "$work/stage/.horizon-mixins-stage.json"

# Copy the staged source over the checkout (no deletions; the manifest of horizon-android keeps its own
# library path, as native_build.sh does) and wire the [api] trait mods in.
rsync -r --checksum --exclude /target/ --exclude "/$manifest" --exclude /crates/horizon-android/plan-stub.rs "$work/stage/" "$source/"
python3 "$source/packaging/android/native_stage_bundles.py" --wire-api "$work" "$source"
echo "native_apply: applied $(ls "$work/mods" | tr '\n' ' ')to $commit"
# The game's code is compiled inside the horizon-android package (its lib.rs includes horizon-client's
# sources), so a mod's crate must be one of its dependencies too, not only of horizon-client.
python3 - "$source" <<'PY'
import pathlib, sys
root = pathlib.Path(sys.argv[1])
client = (root / "crates/horizon-client/Cargo.toml").read_text(encoding="utf-8")
android_path = root / "crates/horizon-android/Cargo.toml"
android = android_path.read_text(encoding="utf-8")
added = [l for l in client.splitlines() if "native-crates/" in l and l not in android]
if added:
    head = "[dependencies]\n"
    assert android.count(head) == 1
    android = android.replace(head, head + "\n".join(added) + "\n")
    android_path.write_text(android, encoding="utf-8")
print("native_apply: android dependencies added:", len(added))
PY
