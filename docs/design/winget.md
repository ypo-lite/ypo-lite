# winget publication

The package is `Ypo-Lite.Ypo-Lite` in
[microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs). 0.5.0, the
first version, was submitted by hand. Later versions are submitted by
`.github/workflows/winget.yml`.

## How it works

`manifests/` holds the templates of the three manifests: what is committed there
is what gets published. `scripts/winget-manifests.ps1` fills them in:

| Token | From |
| --- | --- |
| `@VERSION@` | the release tag |
| `@DATE@` | the release's publication date |
| `@SHA256@` | the published installer, downloaded |
| `@RUNTIME@` | `RuntimeMinimum` in `installer/ypo-lite.iss` at the tag |

Microsoft's [`wingetcreate submit`](https://github.com/microsoft/winget-create/blob/main/doc/submit.md)
then validates them and opens the pull request.

`wingetcreate update` and `komac update` are not used: they start from the last
manifest in winget-pkgs, so the description and the runtime version would stay
those of the previous release.

## One-time setup

1. The account that opens the pull requests has a fork of winget-pkgs.
2. Create a classic personal access token on that account, scope `public_repo`,
   with an expiry date. The scope can write to every public repository the
   account can.
3. In the repository's settings, create the environment `winget`:
   - deployment branches and tags: the branch `main` (runs by hand) and the tag
     `release/*` (runs on a release);
   - environment secret `WINGET_TOKEN`: the token.

   Do this before the first run: a run creates a missing environment with no
   protection.
4. Have the workflow, the script and the templates on `main` before tagging. A
   release uses those of the tagged commit.

## Each release

1. Before tagging, update the description and tags in
   `manifests/Ypo-Lite.Ypo-Lite.locale.en-US.yaml` if the tools changed.
2. Publish the draft GitHub release. Pre-releases are not submitted; promoting
   one to a full release submits it.
3. Check the run, then the pull request it opened in winget-pkgs.

## Trying it

Actions > winget > Run workflow, with a published tag and `dry-run` ticked (the
default): the manifests are printed in the log, checked with `winget validate`
and kept as an artifact. A warning fails the run too. This needs neither the
token nor the environment.

Locally:

```powershell
.\scripts\winget-manifests.ps1 -Tag release/<x.y.z> -OutDir <empty folder>
winget validate <that folder>
```

## Updating wingetcreate

Change `WINGETCREATE_VERSION` and `WINGETCREATE_SHA256` in `winget.yml`
together. The checksum is the one GitHub shows for `wingetcreate.exe` on the
release page. The manifests' schema version (`ManifestVersion` and the
`$schema` lines) is maintained in the templates.
