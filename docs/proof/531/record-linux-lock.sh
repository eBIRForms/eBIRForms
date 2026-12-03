#!/usr/bin/env bash
# Records the driven Linux lock proof as video for the pull-request evidence. Runs on the host. Xvfb :99 runs in
# a helper container (the host's own Xvfb lacks xkb data); the container's X11 socket directory is the host's own,
# so the driver container puts the app's windows on that screen and the host's ffmpeg records it.
set -euo pipefail
cd "$(dirname "$0")/../../.."
out="${1:-/tmp/linux-lock-recording.mp4}"

rm -f /tmp/.X11-unix/X99
/home/ubuntu/BuwizNsh/nsh2404-lock.sh sh -lc "export XDG_RUNTIME_DIR=/tmp/xdg && Xvfb :99 -screen 0 1280x900x24" &
xvfb_pid=$!
trap 'kill $xvfb_pid 2>/dev/null || true' EXIT

for _ in $(seq 1 30); do
  [ -e /tmp/.X11-unix/X99 ] && break
  sleep 1
done
if [ ! -e /tmp/.X11-unix/X99 ]; then
  echo "Xvfb :99 never appeared; no recording" >&2
  exit 1
fi

ffmpeg -y -f x11grab -video_size 1280x900 -framerate 12 -i :99 -pix_fmt yuv420p "$out" </dev/null >/dev/null 2>&1 &
ff_pid=$!

DISPLAY=:99 /home/ubuntu/BuwizNsh/nsh2404-lock.sh sh -lc "export XDG_RUNTIME_DIR=/tmp/xdg GSK_RENDERER=cairo BUWIZ_NO_KEYCHAIN=1 EBIR_TEST_ENV=1 BIR_SFTP_DRY_RUN=1 && cd /home/ubuntu/repos/buwiz-forms-lock && bash docs/proof/531/drive-linux-lock.sh" || true

sleep 2
kill -INT $ff_pid 2>/dev/null || true
wait $ff_pid 2>/dev/null || true
echo "recording at $out"
