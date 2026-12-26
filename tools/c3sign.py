#!/usr/bin/env python3
"""Ed25519 signing keys and signatures, in pure Python. System update images are signed with tools/c3update.py and
app packages with tools/c3pkg.py; both use the Ed25519 code and the key file format of this file.

    c3sign.py keygen                 create the signing key (once) and print the public key
    c3sign.py pubkey                 print the public key again

The private key is kept in ~/.c3os/signing.key on this computer (override with --key FILE or the
environment variable C3OS_SIGN_KEY). Keep it secret and keep a backup."""
import hashlib, os, sys

# ---- Ed25519 (RFC 8032), written for clarity, not speed: one signature takes a fraction of a second ----
P = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
D = -121665 * pow(121666, P - 2, P) % P

def _add(a, b):
    x1, y1, z1, t1 = a; x2, y2, z2, t2 = b
    A, B = (y1 - x1) * (y2 - x2) % P, (y1 + x1) * (y2 + x2) % P
    C, Dd = 2 * t1 * t2 * D % P, 2 * z1 * z2 % P
    E, F, G, H = B - A, Dd - C, Dd + C, B + A
    return (E * F % P, G * H % P, F * G % P, E * H % P)

def _mul(s, p):
    q = (0, 1, 1, 0)
    while s:
        if s & 1: q = _add(q, p)
        p = _add(p, p); s >>= 1
    return q

_gy = 4 * pow(5, P - 2, P) % P
def _recover_x(y):
    x2 = (y * y - 1) * pow(D * y * y + 1, P - 2, P) % P
    x = pow(x2, (P + 3) // 8, P)
    if (x * x - x2) % P: x = x * pow(2, (P - 1) // 4, P) % P
    return x if x % 2 == 0 else P - x
_gx = _recover_x(_gy)
G = (_gx, _gy, 1, _gx * _gy % P)

def _compress(p):
    x, y, z, _ = p
    zi = pow(z, P - 2, P); x, y = x * zi % P, y * zi % P
    return (y | (x & 1) << 255).to_bytes(32, "little")

def _expand(seed):
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little") & ((1 << 254) - 8) | (1 << 254)
    return a, h[32:]

def public_key(seed):
    return _compress(_mul(_expand(seed)[0], G))

def sign(seed, msg):
    a, prefix = _expand(seed)
    pub = _compress(_mul(a, G))
    r = int.from_bytes(hashlib.sha512(prefix + msg).digest(), "little") % L
    R = _compress(_mul(r, G))
    h = int.from_bytes(hashlib.sha512(R + pub + msg).digest(), "little") % L
    return R + ((r + h * a) % L).to_bytes(32, "little")

# ---- the tool ----
def key_path(args):
    if "--key" in args:
        i = args.index("--key"); path = args[i + 1]; del args[i:i + 2]
        return path
    return os.environ.get("C3OS_SIGN_KEY") or os.path.expanduser("~/.c3os/signing.key")

def load_seed(path):
    try:
        seed = bytes.fromhex(open(path).read().strip())
    except FileNotFoundError:
        sys.exit("c3sign: no signing key at %s (create one with: c3sign.py keygen)" % path)
    if len(seed) != 32:
        sys.exit("c3sign: %s is not a MeoOS signing key" % path)
    return seed

def main():
    args = sys.argv[1:]
    path = key_path(args)
    if args == ["keygen"]:
        if os.path.exists(path):
            sys.exit("c3sign: %s already exists; refusing to overwrite a signing key" % path)
        os.makedirs(os.path.dirname(path) or ".", mode=0o700, exist_ok=True)
        fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "w") as f:
            f.write(os.urandom(32).hex() + "\n")
        print("Signing key written to %s - keep it secret and back it up." % path)
        print("Public key:")
        print(public_key(load_seed(path)).hex())
    elif args == ["pubkey"]:
        print(public_key(load_seed(path)).hex())
    else:
        sys.exit(__doc__)

if __name__ == "__main__":
    main()
