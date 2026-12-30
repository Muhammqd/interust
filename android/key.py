"""Android takes an update only if it is signed with the same key as the app that is there. This makes that
key and its certificate out of INTERUST_KEY (the secret key of the Windows updates), each time the same:
    python3 key.py FOLDER      writes FOLDER/key.pk8 and FOLDER/cert.pem
Only Python itself is used, so that the secret key never meets a library from elsewhere."""
import base64, hashlib, hmac, os, re, sys

P = 2**256 - 2**224 + 2**192 + 2**96 - 1
N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
G = (0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296, 0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5)


def add(a, b):
    if a is None or b is None:
        return a or b
    if a[0] == b[0]:
        if (a[1] + b[1]) % P == 0:
            return None
        m = 3 * (a[0] * a[0] - 1) * pow(2 * a[1], -1, P)
    else:
        m = (b[1] - a[1]) * pow(b[0] - a[0], -1, P)
    x = (m * m - a[0] - b[0]) % P
    return x, (m * (a[0] - x) - a[1]) % P


def times(k, p):
    r = None
    while k:
        if k & 1:
            r = add(r, p)
        p, k = add(p, p), k >> 1
    return r


def sign(d, text):
    """ECDSA with SHA-256; the "random" number comes from the key and the text (RFC 6979)."""
    h = hashlib.sha256(text).digest()
    e = int.from_bytes(h, "big")
    x = d.to_bytes(32, "big") + (e % N).to_bytes(32, "big")
    mac = lambda k, m: hmac.new(k, m, hashlib.sha256).digest()
    v, k = b"\1" * 32, b"\0" * 32
    for i in b"\0", b"\1":
        k = mac(k, v + i + x)
        v = mac(k, v)
    while True:
        v = mac(k, v)
        t = int.from_bytes(v, "big")
        if 0 < t < N:
            r = times(t, G)[0] % N
            s = pow(t, -1, N) * (e + r * d) % N
            if r and s:
                return seq(num(r), num(s))
        k = mac(k, v + b"\0")
        v = mac(k, v)


def der(tag, body):
    n = len(body)
    size = bytes([n]) if n < 128 else (lambda b: bytes([128 + len(b)]) + b)(n.to_bytes((n.bit_length() + 7) // 8, "big"))
    return bytes([tag]) + size + body


seq = lambda *a: der(0x30, b"".join(a))
num = lambda n: der(2, n.to_bytes(n.bit_length() // 8 + 1, "big"))
bits = lambda b: der(3, b"\0" + b)
EC = seq(bytes.fromhex("06072a8648ce3d0201"), bytes.fromhex("06082a8648ce3d030107"))  # an elliptic curve key, P-256
WITH = seq(bytes.fromhex("06082a8648ce3d040302"))  # ECDSA with SHA-256


def make(secret):
    d = int.from_bytes(hmac.new(secret, b"Interust for Android, signature of the app, 1", hashlib.sha512).digest(), "big") % (N - 1) + 1
    x, y = times(d, G)
    pub = bits(b"\4" + x.to_bytes(32, "big") + y.to_bytes(32, "big"))
    who = seq(der(0x31, seq(bytes.fromhex("0603550403"), der(0x0C, b"Interust"))))
    when = seq(der(0x17, b"260101000000Z"), der(0x18, b"20760101000000Z"))
    body = seq(der(0xA0, num(2)), num(1), WITH, who, when, who, seq(EC, pub))
    cert = seq(body, WITH, bits(sign(d, body)))
    key = seq(num(0), EC, der(4, seq(num(1), der(4, d.to_bytes(32, "big")), der(0xA1, pub))))
    return key, cert


if __name__ == "__main__":
    k = re.sub(r"\s", "", os.environ.get("INTERUST_KEY", ""))
    if not re.fullmatch("[0-9a-f]{64}", k):
        sys.exit("The secret INTERUST_KEY is missing or is not a key. Run publish.bat again.")
    key, cert = make(bytes.fromhex(k))
    os.umask(0o077)
    open(os.path.join(sys.argv[1], "key.pk8"), "wb").write(key)
    b = base64.b64encode(cert).decode()
    open(os.path.join(sys.argv[1], "cert.pem"), "w").write("-----BEGIN CERTIFICATE-----\n" + "\n".join(b[i : i + 64] for i in range(0, len(b), 64)) + "\n-----END CERTIFICATE-----\n")
