#!/bin/sh
# Opt-in reproducibility check for E.3 or hook observation. Never run the test driver unconfined.
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
codex="$(realpath "$(command -v codex)")"
claude="$(realpath "$(command -v claude)")"
if [ "$#" -eq 1 ] && [ "$1" = hooks ]; then
  worker="$(realpath "$here/../../target/debug/agentbase-backend")"
  test -x "$worker"
  set -- --ro-bind "$worker" /tools/agentbase-backend
elif [ "$#" -ne 0 ]; then
  echo "Usage: observe.sh [hooks]" >&2
  exit 1
fi
exec timeout 100 bwrap --die-with-parent --unshare-all --new-session \
  --ro-bind /usr/bin /usr/bin --ro-bind /usr/lib /usr/lib --ro-bind /usr/lib64 /usr/lib64 \
  --symlink usr/lib /lib --symlink usr/lib64 /lib64 --symlink usr/bin /bin \
  --ro-bind "$codex" /tools/codex --ro-bind "$claude" /tools/claude \
  --ro-bind "$here/protocol.py" /protocol.py "$@" \
  --proc /proc --dev /dev --tmpfs /tmp --tmpfs /work --chdir /work \
  --clearenv --setenv PATH /tools:/usr/bin --setenv HOME /work/home \
  --setenv LANG C.UTF-8 --setenv AGENTBASE_OFFLINE_FIXTURE true \
  -- /usr/bin/python3 -I -B /protocol.py
