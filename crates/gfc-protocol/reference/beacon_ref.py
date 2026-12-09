#!/usr/bin/env python3
"""Independent reference implementation of the GFC beacon v1 (docs/PROTOCOL.md).

Written from the specification text, NOT translated from the Rust code, to cross-check
`crates/gfc-protocol/tests/vectors.json` with a second implementation and a different crypto
library (pyca/cryptography). Bit packing deliberately uses Python big integers instead of the
u128 shifting used in Rust.

Usage (from the repo root; `just protocol-xcheck` runs the same):
    uv run --no-project --with cryptography python crates/gfc-protocol/reference/beacon_ref.py \
        crates/gfc-protocol/tests/vectors.json
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from cryptography.hazmat.primitives import hashes
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from cryptography.hazmat.primitives.cmac import CMAC
from cryptography.hazmat.primitives.kdf.hkdf import HKDF

VERSION_V1 = 0b01


def hkdf_sha256(ikm: bytes, salt: bytes, info: bytes, length: int) -> bytes:
    return HKDF(algorithm=hashes.SHA256(), length=length, salt=salt, info=info).derive(ikm)


def aes128_ecb(key: bytes, block: bytes) -> bytes:
    encryptor = Cipher(algorithms.AES(key), modes.ECB()).encryptor()  # noqa: S305 - single block PRF, as specified
    return encryptor.update(block) + encryptor.finalize()


def aes_cmac(key: bytes, message: bytes) -> bytes:
    c = CMAC(algorithms.AES(key))
    c.update(message)
    return c.finalize()


# --- Key hierarchy -------------------------------------------------------------------------------
def k_device(master: bytes, device_id: bytes) -> bytes:
    return hkdf_sha256(master, b"GFC/v1/device", device_id, 16)


def k_trip(kdev: bytes, trip_id: bytes) -> bytes:
    return hkdf_sha256(kdev, b"GFC/v1/trip", trip_id, 32)


def beacon_keys(ktrip: bytes) -> tuple[bytes, bytes, bytes]:
    return tuple(hkdf_sha256(ktrip, b"GFC/v1/beacon", info, 16) for info in (b"id", b"enc", b"mac"))


# --- Beacon --------------------------------------------------------------------------------------
def pseudonym(k_id: bytes, epoch: int) -> int:
    return int.from_bytes(aes128_ecb(k_id, epoch.to_bytes(8, "big") + bytes(8))[:4], "big")


def keystream30(k_enc: bytes, pid: int, epoch: int) -> int:
    block = pid.to_bytes(4, "big") + epoch.to_bytes(8, "big") + b"\x00\x00\x00\x01"
    return int.from_bytes(aes128_ecb(k_enc, block), "big") >> (128 - 30)


def mac40(k_mac: bytes, ver: int, pid: int, ct30: int, epoch: int) -> int:
    msg = b"GFC1" + bytes([ver]) + pid.to_bytes(4, "big") + ct30.to_bytes(4, "big")
    msg += epoch.to_bytes(8, "big")
    return int.from_bytes(aes_cmac(k_mac, msg)[:5], "big")


def plaintext30(epoch: int, f: dict) -> int:
    time7 = ((epoch & 0b111) << 4) | f["minute"]
    pos16 = (f["seg_no"] << 6) | f["offset"]
    status7 = (
        (int(f["sos"]) << 6)
        | (int(f["moving"]) << 5)
        | (int(f["off_trail"]) << 4)
        | (int(f["alert_ack"]) << 3)
        | f["battery_level"]
    )
    return (time7 << 23) | (pos16 << 7) | status7


def encode(keys: tuple[bytes, bytes, bytes], epoch: int, f: dict) -> bytes:
    k_id, k_enc, k_mac = keys
    pid = pseudonym(k_id, epoch)
    ct30 = plaintext30(epoch, f) ^ keystream30(k_enc, pid, epoch)
    mac = mac40(k_mac, VERSION_V1, pid, ct30, epoch)
    value = (VERSION_V1 << 102) | (pid << 70) | (ct30 << 40) | mac  # 104-bit integer
    return value.to_bytes(13, "big")


def decode_verify(keys: tuple[bytes, bytes, bytes], epoch: int, pkt: bytes) -> dict:
    """Returns the fields or raises ValueError(<error code>) -- same order as the spec."""
    k_id, k_enc, k_mac = keys
    value = int.from_bytes(pkt, "big")
    ver, pid = value >> 102, (value >> 70) & 0xFFFFFFFF
    ct30, mac = (value >> 40) & ((1 << 30) - 1), value & ((1 << 40) - 1)
    if ver != VERSION_V1:
        raise ValueError("unsupported_version")
    if pid != pseudonym(k_id, epoch):
        raise ValueError("pseudonym_mismatch")
    if mac != mac40(k_mac, ver, pid, ct30, epoch):
        raise ValueError("bad_mac")
    pt = ct30 ^ keystream30(k_enc, pid, epoch)
    if (pt >> 27) != (epoch & 0b111):
        raise ValueError("epoch_mismatch")
    fields = {
        "seg_no": (pt >> 13) & 0x3FF,
        "offset": (pt >> 7) & 0x3F,
        "sos": bool(pt >> 6 & 1),
        "moving": bool(pt >> 5 & 1),
        "off_trail": bool(pt >> 4 & 1),
        "alert_ack": bool(pt >> 3 & 1),
        "battery_level": pt & 0b111,
        "minute": (pt >> 23) & 0xF,
    }
    if fields["minute"] > 14:
        raise ValueError("field_out_of_range")
    return fields


def check(path: Path) -> int:
    doc = json.loads(path.read_text(encoding="utf-8"))
    failed: set[str] = set()
    for v in doc["vectors"]:
        kdev = k_device(bytes.fromhex(v["device_master_key"]), bytes.fromhex(v["device_id"]))
        ktrip = k_trip(kdev, bytes.fromhex(v["trip_id"]))
        keys = beacon_keys(ktrip)
        epoch = int(v["epoch"])
        got = {
            "k_device": kdev.hex(),
            "k_trip": ktrip.hex(),
            "k_id": keys[0].hex(),
            "k_enc": keys[1].hex(),
            "k_mac": keys[2].hex(),
            "pid": f"{pseudonym(keys[0], epoch):08x}",
            "packet": encode(keys, epoch, v["fields"]).hex(),
        }
        for key, value in got.items():
            if v[key] != value:
                failed.add(v["name"])
                print(f"FAIL {v['name']}: {key} expected {v[key]} got {value}")
        if decode_verify(keys, epoch, bytes.fromhex(v["packet"])) != v["fields"]:
            failed.add(v["name"])
            print(f"FAIL {v['name']}: decode")
    for n in doc["negative"]:
        keys = (bytes.fromhex(n["k_id"]), bytes.fromhex(n["k_enc"]), bytes.fromhex(n["k_mac"]))
        try:
            decode_verify(keys, int(n["epoch"]), bytes.fromhex(n["packet"]))
            code = "accepted"
        except ValueError as err:
            code = str(err)
        if code != n["error"]:
            failed.add(n["name"])
            print(f"FAIL negative {n['name']}: expected {n['error']} got {code}")
    total = len(doc["vectors"]) + len(doc["negative"])
    print(
        f"{total - len(failed)}/{total} vectors OK "
        f"({len(doc['vectors'])} positive, {len(doc['negative'])} negative)"
    )
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(check(Path(sys.argv[1] if len(sys.argv) > 1 else "tests/vectors.json")))
