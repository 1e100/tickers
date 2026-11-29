#!/usr/bin/env bash

set -euo pipefail

if [[ "${EUID}" -ne 0 ]]; then
  SUDO="sudo"
else
  SUDO=""
fi

if ! command -v cargo-deb >/dev/null 2>&1; then
  echo "cargo-deb is required. Install it with: cargo install cargo-deb" >&2
  exit 1
fi

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "${repo_root}"

cargo deb -p tickers

deb_path="$(find target/debian -maxdepth 1 -type f -name 'tickers_*.deb' -printf '%T@ %p\n' |
  sort -nr |
  awk 'NR == 1 { print $2 }')"

if [[ -z "${deb_path}" ]]; then
  echo "Could not find generated tickers deb in target/debian." >&2
  exit 1
fi

# apt downloads local packages as the unprivileged _apt user, which usually
# can't read files under the home directory. Stage the deb somewhere it can.
staging_dir="$(mktemp -d)"
trap 'rm -rf "${staging_dir}"' EXIT
chmod 755 "${staging_dir}"
staged_deb="${staging_dir}/$(basename "${deb_path}")"
cp "${deb_path}" "${staged_deb}"
chmod 644 "${staged_deb}"

${SUDO} apt-get install --reinstall -y "${staged_deb}"
