"""Generate offline synthetic test audio only. Requires espeakng-loader and ffmpeg."""
import ctypes as c
from pathlib import Path
import subprocess
import sys

import espeakng_loader as loader

output = Path(sys.argv[1])
output.mkdir(parents=True, exist_ok=False)
lib = loader.load_library()
# AUDIO_OUTPUT_SYNCHRONOUS, with signed 16-bit samples delivered to our callback.
rate = lib.espeak_Initialize(2, 0, loader.get_data_path().encode(), 0)
if rate <= 0:
    raise RuntimeError("Cannot initialize eSpeak NG")


@c.CFUNCTYPE(c.c_int, c.c_void_p, c.c_int, c.c_void_p)
def collect(samples, count, events):
    if samples:
        audio.extend(c.string_at(samples, count * 2))
    return 0


lib.espeak_SetSynthCallback(collect)
for i, row in enumerate(Path(__file__).with_name("phrases.tsv").read_text("utf8").splitlines()):
    lang, _, phrase = row.split("\t")
    audio = bytearray()
    if lib.espeak_SetVoiceByName(lang.encode()):
        raise RuntimeError(lang)
    data = phrase.encode()
    if lib.espeak_Synth(data, len(data)+1, 0, 1, 0, 1, None, None):
        raise RuntimeError(phrase)
    subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "s16le", "-ar", str(rate),
                    "-i", "-", "-ar", "16000", "-f", "s16le", output / f"{i:02}.pcm"],
                   input=audio, check=True)
