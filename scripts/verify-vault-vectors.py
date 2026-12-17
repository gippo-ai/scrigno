"""Reproduce the two public, synthetic test vectors and verify Rust output.

Requires argon2-cffi and cryptography. No user paths or credentials are accepted.
Fixed keys and nonces are for this deterministic fixture only.
"""
import base64
import hashlib
import json
from pathlib import Path
import struct
import unicodedata

from argon2.low_level import Type, hash_secret_raw
from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

ROOT = Path(__file__).resolve().parents[1]
NAME = "Caffè"
ID = "ABCDEF"
SECRET = ("A3" + ID + "2" * 26).encode()
PASSWORD = unicodedata.normalize("NFKD", "Città di prova 2026").encode()


def b64(data):
    return base64.b64encode(data).decode()


def decode(data):
    return base64.b64decode(data, validate=True)


def hkdf(salt, key, info):
    return HKDF(hashes.SHA256(), 32, salt, info).derive(key)


def derive(k):
    salt = decode(k["salt"])
    account = NAME.lower().encode()
    if k["alg"] == "PBES2g-HS256":
        salt = hkdf(account, salt, k["alg"].encode())
        left = hashlib.pbkdf2_hmac("sha256", PASSWORD, salt, k["iterations"])
        right = hkdf(ID.encode(), SECRET, b"A3")
        return bytes(a ^ b for a, b in zip(left, right))
    salt = hkdf(account, salt, b"scrigno/v2/password-salt")
    left = hash_secret_raw(PASSWORD, salt, 3, 65536, 4, 32, Type.ID, version=19)
    right = hkdf(ID.encode(), SECRET, b"scrigno/v2/secret-key")
    return hkdf(b"scrigno/v2/unlock", left + right, b"unlock-key")


def number(n):
    return struct.pack(">I", n)


def aad(v, purpose):
    if v["format"] == 1:
        return b""
    k = v["kdf"]
    fields = [b"scrigno/vault", number(2), purpose, NAME.encode(), ID.encode(),
              b"argon2id", number(3), number(65536), number(4), k["salt"].encode()]
    return b"".join(number(len(f)) + f for f in fields)


def vector(version):
    k = dict(salt=b64(bytes(range(16))))
    if version == 1:
        k.update(alg="PBES2g-HS256", iterations=650000)
    else:
        k.update(alg="argon2id", iterations=3, memory_kib=65536, lanes=4)
    v = dict(format=version, account_name=NAME, account_id=ID, kdf=k)
    data = dict(account_name=NAME, revision=7, items=[],
                vaults=[dict(id="demo", name="Vector", color=[1, 2, 3])])
    vk = bytes(range(version, version + 32))
    for label, key, plain, marker in [
        ("keyset", derive(k), vk, 1),
        ("data", vk, json.dumps(data).encode(), 2),
    ]:
        nonce = bytes([marker]) * 12
        cipher = AESGCM(key).encrypt(nonce, plain, aad(v, label.encode()))
        v[label] = dict(nonce=b64(nonce), data=b64(cipher))
    return v


def check_rust_output(version):
    path = ROOT / f"target/session-tests/reference-v{version}/vault.scrigno"
    v = json.loads(path.read_bytes())
    if v["format"] != 2 or v["account_id"] != ID or v["account_name"] != NAME:
        raise ValueError("unexpected test header")
    k = v["kdf"]
    if (k["alg"], k["iterations"], k["memory_kib"], k["lanes"], len(decode(k["salt"]))) != (
        "argon2id", 3, 65536, 4, 16
    ):
        raise ValueError("unexpected derivation profile")
    key = derive(k)
    for label in ["keyset", "data"]:
        part = v[label]
        key = AESGCM(key).decrypt(decode(part["nonce"]), decode(part["data"]), aad(v, label.encode()))
    data = json.loads(key)
    expected_revision = 9 if version == 1 else 8
    if data["revision"] != expected_revision or data["vaults"][0]["name"] != "Rust output":
        raise ValueError("unexpected test contents")


if __name__ == "__main__":
    for version in (1, 2):
        fixture = ROOT / f"tests/vectors/format-{version}.json"
        if json.loads(fixture.read_bytes()) != vector(version):
            raise ValueError("fixture mismatch")
        check_rust_output(version)
    print("Both fixtures match. Both Rust outputs authenticated and decrypted, including migration.")
