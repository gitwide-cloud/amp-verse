# Signing releases

Apps check that each release's `amp-update.json` (server, desktop and Android
updates) and `amp-modules.json` (Android modules) were signed with your private
key. The manifests list the SHA-256 of every package, so the signature covers
every download. Someone who gets into the GitHub account or the release
workflow cannot ship a working update without that key.

The private key stays on your own computer. GitHub only ever receives the
public key (in `assets/update-signing-key.pub`) and the `.sig` files.

## One-time setup

```bash
pip install cryptography
python tools/sign_update.py keygen
```

- Choose a passphrase. The encrypted private key is saved to
  `~/.ampverse-signing/update-signing-key.pem`.
- **Back that file up offline** (for example a USB drive). Without it, installed
  apps cannot be updated automatically again; they would need one manual
  install of a build with a new public key.
- The command writes the public key into `assets/update-signing-key.pub`.
  Commit that file. Builds made from that commit on require signed updates.

While `assets/update-signing-key.pub` holds only comments, apps install
updates without checking a signature, exactly as before.

## Each release

1. Let the release workflow build and publish the release as usual.
2. Download its manifests, sign them, upload the signatures:

```bash
gh release download vX.Y.Z -p amp-update.json -p amp-modules.json -D sign-vX.Y.Z
python tools/sign_update.py sign sign-vX.Y.Z/amp-update.json sign-vX.Y.Z/amp-modules.json
python tools/sign_update.py verify sign-vX.Y.Z/amp-update.json sign-vX.Y.Z/amp-modules.json
gh release upload vX.Y.Z sign-vX.Y.Z/*.sig
```

Until the `.sig` files are uploaded, apps treat the release as not yet
available and keep reporting that they are up to date. For locally built betas,
sign the manifests before uploading and the workflow's packaging step also
publishes any `*.json.sig` found in `packages/`.

Set `AMP_UPDATE_KEY_PASSPHRASE` to sign without a prompt (avoid this on shared
machines).

## Format

ECDSA P-256 with SHA-256. The `.sig` file is the base64 DER signature over the
manifest's exact bytes; the public key is base64 SubjectPublicKeyInfo. P-256 is
used instead of Ed25519 because Android 9 (the minimum supported version) can
verify it without extra libraries.
