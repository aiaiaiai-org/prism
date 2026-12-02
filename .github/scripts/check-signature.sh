#!/usr/bin/env bash
# © 2026 aiaiaiai · aiaiaiai.org
# SPDX-License-Identifier: Apache-2.0
set -euo pipefail
status=0
while IFS= read -r file; do
  grep -q "© 2026 aiaiaiai · aiaiaiai.org" "$file" || { echo "missing signature: $file"; status=1; }
done < <(git ls-files 'README.md' 'docs/*.md' '.github/**/*.yml' '.github/**/*.sh' '*.rs' '*.toml')
exit "$status"
