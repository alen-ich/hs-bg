"""Make a second, offline synthetic corpus from unpacked sherpa-onnx Piper voices."""
from pathlib import Path
import subprocess
import sys

from piper_tts import PiperVoice

root, output = map(Path, sys.argv[1:])
output.mkdir(parents=True, exist_ok=False)
rows = Path(__file__).with_name("phrases.tsv").read_text("utf8").splitlines()
for voice in ("en_US-lessac-medium", "ru_RU-irina-medium"):
    folder = root / f"vits-piper-{voice}"
    tts = PiperVoice.load(folder / f"{voice}.onnx")
    for i, row in enumerate(rows):
        lang, _, phrase = row.split("\t")
        if lang == voice[:2]:
            audio = b"".join(chunk.audio_int16_bytes for chunk in tts.synthesize(phrase))
            subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "s16le", "-ar",
                            str(tts.config.sample_rate), "-i", "-", "-ar", "16000", "-f",
                            "s16le", output / f"{i:02}.pcm"],
                           input=audio, check=True)
