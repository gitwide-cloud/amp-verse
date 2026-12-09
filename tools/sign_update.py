#!/usr/bin/env python3
"""Sign AMP Verse release manifests on your own computer.

The private key never goes to GitHub. Apps check the signature with the public
key in assets/update-signing-key.pub.

  python tools/sign_update.py keygen [--key FILE]       create a key pair (once)
  python tools/sign_update.py sign MANIFEST... [--key FILE]
  python tools/sign_update.py verify MANIFEST... [--public FILE]

`sign` writes MANIFEST.sig next to each manifest (amp-update.json and
amp-modules.json). Upload the .sig files to the same GitHub release.
Requires: pip install cryptography
"""
import argparse
import base64
import getpass
import os
import sys
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec

ROOT = Path(__file__).resolve().parent.parent
PUBLIC_FILE = ROOT / "assets" / "update-signing-key.pub"
DEFAULT_KEY = Path.home() / ".ampverse-signing" / "update-signing-key.pem"
PASSPHRASE_ENV = "AMP_UPDATE_KEY_PASSPHRASE"


def passphrase(confirm=False):
    value = os.environ.get(PASSPHRASE_ENV)
    if value is not None:
        return value.encode()
    first = getpass.getpass("Signing key passphrase: ")
    if confirm and getpass.getpass("Repeat passphrase: ") != first:
        sys.exit("Passphrases do not match.")
    if confirm and len(first) < 8:
        sys.exit("Use a passphrase of at least 8 characters.")
    return first.encode()


def public_line(public_key):
    der = public_key.public_bytes(
        serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo
    )
    return base64.b64encode(der).decode()


def configured_public(path):
    for line in Path(path).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            return serialization.load_der_public_key(base64.b64decode(line))
    sys.exit(f"No public key in {path}.")


def keygen(args):
    key_path = Path(args.key)
    if key_path.exists():
        sys.exit(f"{key_path} already exists. Keep using it; a new key breaks updates for installed apps.")
    private = ec.generate_private_key(ec.SECP256R1())
    key_path.parent.mkdir(parents=True, exist_ok=True)
    pem = private.private_bytes(
        serialization.Encoding.PEM,
        serialization.PrivateFormat.PKCS8,
        serialization.BestAvailableEncryption(passphrase(confirm=True)),
    )
    fd = os.open(key_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "wb") as handle:
        handle.write(pem)
    line = public_line(private.public_key())
    text = PUBLIC_FILE.read_text(encoding="utf-8")
    comments = [l for l in text.splitlines() if l.startswith("#")]
    PUBLIC_FILE.write_text("\n".join(comments + [line]) + "\n", encoding="utf-8")
    print(f"Private key: {key_path}  (back it up somewhere safe and offline)")
    print(f"Public key written to {PUBLIC_FILE.relative_to(ROOT)}:\n{line}")
    print("Commit that file. Apps built from then on require signed updates.")


def sign(args):
    data = Path(args.key).read_bytes()
    private = serialization.load_pem_private_key(data, password=passphrase())
    expected = public_line(configured_public(args.public))
    if public_line(private.public_key()) != expected:
        sys.exit("This private key does not match assets/update-signing-key.pub.")
    for manifest in args.manifests:
        path = Path(manifest)
        signature = private.sign(path.read_bytes(), ec.ECDSA(hashes.SHA256()))
        out = path.with_name(path.name + ".sig")
        out.write_text(base64.b64encode(signature).decode() + "\n", encoding="ascii")
        print(f"Signed {path} -> {out}")


def verify(args):
    public = configured_public(args.public)
    failed = False
    for manifest in args.manifests:
        path = Path(manifest)
        sig_path = path.with_name(path.name + ".sig")
        try:
            signature = base64.b64decode(sig_path.read_text(encoding="ascii").strip())
            public.verify(signature, path.read_bytes(), ec.ECDSA(hashes.SHA256()))
            print(f"OK   {path}")
        except (OSError, ValueError, InvalidSignature) as error:
            failed = True
            print(f"FAIL {path}: {str(error) or 'signature does not match'}")
    sys.exit(1 if failed else 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    k = sub.add_parser("keygen")
    k.add_argument("--key", default=str(DEFAULT_KEY))
    k.set_defaults(run=keygen)
    s = sub.add_parser("sign")
    s.add_argument("manifests", nargs="+")
    s.add_argument("--key", default=str(DEFAULT_KEY))
    s.add_argument("--public", default=str(PUBLIC_FILE))
    s.set_defaults(run=sign)
    v = sub.add_parser("verify")
    v.add_argument("manifests", nargs="+")
    v.add_argument("--public", default=str(PUBLIC_FILE))
    v.set_defaults(run=verify)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
