"""Downloads the speech model GigaAM v4 (MIT, 0.9 GB) to resources/models/gigaam-v4-ctc: python tools/get_speech_model.py

Without it the assistant works too, but Vosk alone understands much less.
"""

import hashlib
import os
import urllib.request

SOURCE = "https://huggingface.co/istupakov/gigaam-v4-onnx/resolve/main/"
TARGET = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "resources", "models", "gigaam-v4-ctc")
FILES = {
    "model.onnx": ("v4_ctc.onnx", "bb3bc1f8b7fb942e45a3e2dc3238a48ff51c8a12447249dabd26e835fec58aee"),
    "vocab.txt": ("v4_ctc_vocab.txt", "97cb664d8616a79bd32cec70a928613eda6792cf135f212c81cfc954ea32d1c1"),
    "LICENSE.txt": ("LICENSE.txt", None),
}


def digest(path: str) -> str:
    with open(path, "rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


os.makedirs(TARGET, exist_ok=True)
for name, (source, expected) in FILES.items():
    path = os.path.join(TARGET, name)
    if os.path.exists(path) and expected in (None, digest(path)):
        continue
    print(f"Downloading {source}...")
    urllib.request.urlretrieve(SOURCE + source, path + ".part")
    if expected and digest(path + ".part") != expected:
        raise SystemExit(f"{source}: wrong checksum")
    os.replace(path + ".part", path)
print(f"Speech model: {TARGET}")
