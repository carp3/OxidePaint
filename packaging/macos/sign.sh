#!/bin/bash
# Signs target/OxidePaint.app with the certificate in SIGN_IDENTITY, or ad hoc without one.
set -euo pipefail
cd "$(dirname "$0")/../.."
# The hardened runtime is needed for notarisation.
codesign --force --options runtime --sign "${SIGN_IDENTITY:--}" \
  ${SIGN_IDENTITY:+--timestamp} target/OxidePaint.app
