"""Machine-bound encryption for secrets stored in ``btf_viewer.rc``.

On macOS, ``enc2:`` blobs are protected by a random key stored in the user's
Keychain. The original ``enc1:`` format uses machine identity and remains
readable, including its older hostname-dependent variant.
"""
from __future__ import annotations

import base64
import getpass
import hashlib
import hmac
import os
import platform
import secrets
from typing import Dict, Optional, Tuple

_PREFIX = "enc1:"
_KEYCHAIN_PREFIX = "enc2:"
_SALT_LEN = 16
_NONCE_LEN = 16
_TAG_LEN = 32
_DK_LEN = 32
_PBKDF2_ITERS = 120_000
_APP_SALT = b"BTFViewer-ai-api-key-v1"

_machine_material_cache: Dict[bool, bytes] = {}

# decrypt_secret_status() results.
SECRET_OK = "ok"
SECRET_LEGACY = "legacy"  # readable and eligible for migration
SECRET_UNDECRYPTABLE = "undecryptable"


class SecretStorageError(OSError):
    """The credential store could not provide an encryption key."""


def is_encrypted_secret(value: Optional[str]) -> bool:
    """True when *value* uses a supported encrypted storage format."""
    return bool(value) and str(value).startswith((_PREFIX, _KEYCHAIN_PREFIX))


def is_ai_api_key_option(section: str, key: str) -> bool:
    """True for ``[ai]`` keys that hold provider API credentials."""
    return section == "ai" and str(key).endswith("_api_key")


def _machine_material(include_host: bool = False) -> bytes:
    """Key material; ``include_host=True`` is the pre-fix (legacy) form."""
    cached = _machine_material_cache.get(include_host)
    if cached is not None:
        return cached
    parts = [platform.node()] if include_host else []
    parts += [
        getpass.getuser(),
        os.path.expanduser("~"),
    ]
    for path in ("/etc/machine-id", "/var/lib/dbus/machine-id"):
        try:
            with open(path, "rb") as fh:
                mid = fh.read().decode("ascii", "ignore").strip()
            if mid:
                parts.append(mid)
                break
        except OSError:
            pass
    if platform.system() == "Windows":
        try:
            import winreg  # type: ignore[import-not-found]

            with winreg.OpenKey(
                winreg.HKEY_LOCAL_MACHINE,
                r"SOFTWARE\Microsoft\Cryptography",
            ) as key:
                guid, _ = winreg.QueryValueEx(key, "MachineGuid")
                parts.append(str(guid))
        except Exception:
            pass
    material = "|".join(parts).encode("utf-8", "surrogateescape")
    _machine_material_cache[include_host] = material
    return material


def _uses_keychain() -> bool:
    return platform.system() == "Darwin"


def _macos_keychain_material(*, create: bool = False) -> Optional[bytes]:
    """Read or initialize the wrapping key without passing it on a command line."""
    import ctypes as c

    security = c.CDLL("/System/Library/Frameworks/Security.framework/Security")
    find = security.SecKeychainFindGenericPassword
    find.argtypes = [c.c_void_p, c.c_uint32, c.c_char_p, c.c_uint32, c.c_char_p,
                     c.POINTER(c.c_uint32), c.POINTER(c.c_void_p), c.c_void_p]
    find.restype = c.c_int32
    free = security.SecKeychainItemFreeContent
    free.argtypes = [c.c_void_p, c.c_void_p]
    free.restype = c.c_int32
    service = b"org.btfviewer.rc-secrets"
    account = b"wrapping-key-v1"
    identity = (None, len(service), service, len(account), account)
    not_found = -25300  # errSecItemNotFound
    duplicate = -25299  # errSecDuplicateItem

    def read_key() -> Optional[bytes]:
        size, data = c.c_uint32(), c.c_void_p()
        status = find(*identity, c.byref(size), c.byref(data), None)
        if status == not_found:
            return None
        if status != 0:
            raise SecretStorageError(f"Unable to read BTFViewer's Keychain key ({status})")
        try:
            if size.value != _DK_LEN or not data.value:
                raise SecretStorageError("Invalid BTFViewer Keychain key")
            return c.string_at(data, size.value)
        finally:
            free(None, data)

    key = read_key()
    if key is not None or not create:
        return key

    add = security.SecKeychainAddGenericPassword
    add.argtypes = [c.c_void_p, c.c_uint32, c.c_char_p, c.c_uint32, c.c_char_p,
                    c.c_uint32, c.c_char_p, c.c_void_p]
    add.restype = c.c_int32
    key = secrets.token_bytes(_DK_LEN)
    status = add(*identity, len(key), key, None)
    if status == 0:
        return key
    if status == duplicate:
        key = read_key()
        if key is not None:
            return key
    raise SecretStorageError(f"Unable to save BTFViewer's Keychain key ({status})")


def _derive_key(salt: bytes, material: bytes) -> bytes:
    return hashlib.pbkdf2_hmac(
        "sha256",
        material + _APP_SALT,
        salt,
        _PBKDF2_ITERS,
        dklen=_DK_LEN,
    )


def _keystream(key: bytes, nonce: bytes, length: int) -> bytes:
    out = bytearray()
    counter = 0
    while len(out) < length:
        block = hashlib.sha256(
            key + nonce + counter.to_bytes(4, "big")
        ).digest()
        out.extend(block)
        counter += 1
    return bytes(out[:length])


def encrypt_secret(plaintext: Optional[str]) -> str:
    """Protect a nonempty API key using the platform's current format."""
    text = (plaintext or "").strip()
    if not text:
        return ""
    if is_encrypted_secret(text):
        return text
    if _uses_keychain():
        try:
            material = _macos_keychain_material(create=True)
        except OSError as exc:
            raise SecretStorageError("Unable to access the macOS Keychain") from exc
        if material is None:
            raise SecretStorageError("Unable to access the macOS Keychain")
        return _encrypt_rc_blob(text, material, _KEYCHAIN_PREFIX)
    return _encrypt_rc_blob(text, _machine_material(), _PREFIX)


def _encrypt_rc_blob(text: str, material: bytes, prefix: str) -> str:
    salt = secrets.token_bytes(_SALT_LEN)
    nonce = secrets.token_bytes(_NONCE_LEN)
    key = _derive_key(salt, material)
    pt = text.encode("utf-8")
    ct = bytes(a ^ b for a, b in zip(pt, _keystream(key, nonce, len(pt))))
    tag = hmac.new(key, salt + nonce + ct, hashlib.sha256).digest()
    blob = base64.urlsafe_b64encode(salt + nonce + tag + ct).decode("ascii")
    return prefix + blob


def _decrypt_with(blob: bytes, material: bytes) -> Optional[str]:
    need = _SALT_LEN + _NONCE_LEN + _TAG_LEN
    if len(blob) < need:
        return None
    salt = blob[:_SALT_LEN]
    nonce = blob[_SALT_LEN:_SALT_LEN + _NONCE_LEN]
    tag = blob[_SALT_LEN + _NONCE_LEN:need]
    ct = blob[need:]
    key = _derive_key(salt, material)
    expect = hmac.new(key, salt + nonce + ct, hashlib.sha256).digest()
    if not hmac.compare_digest(tag, expect):
        return None
    pt = bytes(a ^ b for a, b in zip(ct, _keystream(key, nonce, len(ct))))
    return pt.decode("utf-8")


def decrypt_secret_status(stored: Optional[str]) -> Tuple[str, str]:
    """Return ``(plaintext, status)`` for a stored value.

    *status* is :data:`SECRET_OK` (empty input and plaintext legacy values
    included), :data:`SECRET_LEGACY` (readable and eligible for
    re-encryption), or :data:`SECRET_UNDECRYPTABLE`
    (plaintext is ``""``; callers must not overwrite the stored blob with it).
    """
    raw = stored or ""
    if not raw or not is_encrypted_secret(raw):
        return raw, SECRET_OK
    try:
        if raw.startswith(_KEYCHAIN_PREFIX):
            if _uses_keychain():
                material = _macos_keychain_material()
                if material is not None:
                    blob = base64.urlsafe_b64decode(raw[len(_KEYCHAIN_PREFIX):])
                    text = _decrypt_with(blob, material)
                    if text is not None:
                        return text, SECRET_OK
            return "", SECRET_UNDECRYPTABLE
        blob = base64.urlsafe_b64decode(raw[len(_PREFIX):].encode("ascii"))
        text = _decrypt_with(blob, _machine_material())
        if text is not None:
            return text, SECRET_LEGACY if _uses_keychain() else SECRET_OK
        text = _decrypt_with(blob, _machine_material(include_host=True))
        if text is not None:
            return text, SECRET_LEGACY
    except Exception:
        pass
    return "", SECRET_UNDECRYPTABLE


def decrypt_secret(stored: Optional[str]) -> str:
    """Decrypt a stored blob or pass plaintext legacy values through."""
    return decrypt_secret_status(stored)[0]


def is_undecryptable_secret(stored: Optional[str]) -> bool:
    """True for an encrypted blob this installation cannot decrypt."""
    return decrypt_secret_status(stored)[1] == SECRET_UNDECRYPTABLE
