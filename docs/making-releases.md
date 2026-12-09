## Making a release

1. Bump `version` in `src-tauri/Cargo.toml` (it's the only place), run
   `cd src-tauri && cargo check` to update `Cargo.lock`, then commit and
   push
2. Publish a GitHub release

The [Build workflow](../.github/workflows/build.yml) then builds for macOS
(universal), Windows, and Linux, signs the macOS and Windows builds, and
attaches the installers to the release. The build fails if the signatures
aren't valid.

To try out a build without a release, run the workflow by hand from the
Actions tab.

### Codesigning secrets

The workflow needs these GitHub Actions repository secrets:

| Secret | Description |
|---|---|
| `MACOS_CERTIFICATE` | base64 of Developer ID Application `.p12` |
| `MACOS_CERTIFICATE_PWD` | password for that `.p12` |
| `APPLE_ID` | Apple ID email, for notarizing |
| `APPLE_APP_SPECIFIC_PASSWORD` | app-specific password for that Apple ID |
| `APPLE_TEAM_ID` | Apple Developer team ID |
| `AZURE_TENANT_ID` | Azure app registration |
| `AZURE_CLIENT_ID` | Azure app registration |
| `AZURE_CLIENT_SECRET` | Azure app registration |
| `AZURE_TRUSTED_SIGNING_ENDPOINT` | Trusted Signing endpoint URL |
| `AZURE_TRUSTED_SIGNING_ACCOUNT` | Trusted Signing account name |
| `AZURE_TRUSTED_SIGNING_CERT_PROFILE` | certificate profile name |

