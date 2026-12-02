# SPDX-License-Identifier: GPL-3.0-only
# Additional permission for Microsoft CRT: see LICENSE-EXCEPTION.md.
# Copyright (C) 2026 bratietokone
$ErrorActionPreference = 'Stop'
$match = Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
if (-not $match) { throw "Missing Cargo version" }
$tag = "v$($match.Matches[0].Groups[1].Value)"
$expected = [regex]::Match($env:RELEASE_MESSAGE, '(?m)^Previous-tag: ([0-9a-f]{40})\s*$')
if (-not $expected.Success) { throw "Rebuild requires Previous-tag SHA in commit message" }
$old = $expected.Groups[1].Value
$new = $env:GITHUB_SHA
git fetch origin main --tags --force
if ($LASTEXITCODE -ne 0) { throw "Cannot fetch release refs" }
if ((git rev-parse origin/main).Trim() -ne $new) { throw "main advanced; rebuild stopped" }
$actual = (git rev-parse "refs/tags/$tag").Trim()
if ($LASTEXITCODE -ne 0 -or ($actual -ne $old -and $actual -ne $new)) { throw "Unexpected existing tag: $actual" }
git merge-base --is-ancestor $old $new
if ($LASTEXITCODE -ne 0) { throw "Rebuild must descend from the previous release" }
$release = gh api "repos/$env:GITHUB_REPOSITORY/releases/tags/$tag" | ConvertFrom-Json
if ($LASTEXITCODE -ne 0 -or $release.immutable -or $release.draft) { throw "Expected a mutable published release" }
$short = $old.Substring(0,12)
$archiveTag = "archive/$tag-$short"
$archiveRef = "refs/tags/$archiveTag"
$save = [ordered]@{"JPatch2-source.zip"="JPatch2-source-$short.zip";"SHA256.txt"="SHA256-$short.txt";"SOURCE_SHA256.txt"="SOURCE_SHA256-$short.txt"}
$names = @($release.assets | ForEach-Object { $_.name })
$tmp = Join-Path $env:RUNNER_TEMP "jpatch-previous-$short"
New-Item -ItemType Directory -Force -Path $tmp | Out-Null
foreach ($original in $save.Keys) {
  $archived = $save[$original]
  if ($names -contains $archived) { continue }
  if ($actual -ne $old) { throw "Missing previous archived asset: $archived" }
  $asset = $release.assets | Where-Object { $_.name -eq $original } | Select-Object -First 1
  if (-not $asset -or $asset.digest -notmatch '^sha256:[a-fA-F0-9]{64}$') { throw "Missing previous asset digest: $original" }
  gh release download $tag --pattern $original --dir $tmp --clobber
  if ($LASTEXITCODE -ne 0) { throw "Could not preserve $original" }
  $file = Join-Path $tmp $original
  if ((Get-FileHash $file -Algorithm SHA256).Hash.ToLowerInvariant() -ne $asset.digest.Substring(7).ToLowerInvariant()) { throw "Previous asset digest mismatch: $original" }
  Rename-Item $file $archived -Force
  gh release upload $tag (Join-Path $tmp $archived)
  if ($LASTEXITCODE -ne 0) { throw "Could not upload preserved asset $archived" }
}
if ($actual -eq $old) {
  git push --atomic "--force-with-lease=refs/tags/${tag}:${old}" origin "${old}:${archiveRef}" "${new}:refs/tags/$tag"
  if ($LASTEXITCODE -ne 0) { throw "Could not preserve old tag and update current release tag" }
} else {
  git push origin "${old}:${archiveRef}"
  if ($LASTEXITCODE -ne 0) { throw "Could not verify original release tag" }
}
$notes = @("", "### Пересборка без изменения версии", "Текущий EXE и JPatch2-source.zip соответствуют коммиту $new.", "Предыдущая сборка: тег $archiveTag, архив JPatch2-source-$short.zip, контрольные суммы SHA256-$short.txt и SOURCE_SHA256-$short.txt.")
Add-Content -Path dist\RELEASE_NOTES.md -Value $notes -Encoding UTF8
