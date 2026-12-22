#!/usr/bin/env bash
set -euo pipefail

apple_pki_dir="${1:?Usage: fetch-apple-certificates.sh DESTINATION}"
mkdir -p "${apple_pki_dir}"
for certificate_spec in \
  'AppleWWDRCAG3.cer|DCF21878C77F4198E4B4614F03D696D89C66C66008D4244E1B99161AAC91601F' \
  'DeveloperIDCA.cer|7AFC9D01A62F03A2DE9637936D4AFE68090D2DE18D03F29C88CFB0B1BA63587F' \
  'DeveloperIDG2CA.cer|F16CD3C54C7F83CEA4BF1A3E6A0819C8AAA8E4A1528FD144715F350643D2DF3A'; do
  IFS='|' read -r certificate_name expected_fingerprint <<<"${certificate_spec}"
  apple_certificate="${apple_pki_dir}/${certificate_name}"
  curl --proto '=https' --fail --silent --show-error --location --retry 3 --retry-delay 1 \
    --output "${apple_certificate}" \
    "https://www.apple.com/certificateauthority/${certificate_name}"
  actual_fingerprint="$(
    openssl x509 -inform der -in "${apple_certificate}" -noout -fingerprint -sha256 |
      awk -F= '{print $2}' | tr -d ':' | tr '[:lower:]' '[:upper:]'
  )"
  [[ "${actual_fingerprint}" == "${expected_fingerprint}" ]] || {
    echo "Unexpected Apple PKI certificate fingerprint: ${certificate_name}" >&2
    exit 3
  }
done
