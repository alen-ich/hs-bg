# TinyASR feasibility study · VOICE-001–006

**Вывод.** Стоит проверить короткие команды на живой речи под Windows.
На двух синтетических наборах с подсказками и 250 мс тишины перед фразой
точно совпали 19/20 английских и 16/20 русских команд. Названия карт
распознаны точно в 1 из 16 случаев. Для внедрения в компаньон пока
нужно проверить микрофон, ложные срабатывания и FPS в Hearthstone.
Прототип запускается отдельно, не управляет игрой и не входит в установщик.

**Decision.** Continue to a Windows push-to-talk trial for a small vocabulary.
Defer card lookup. The pooled basic score (35/40) misses the proposed 90%
target even after tuning on set A. These are transcript matches on synthetic
audio, not measured player intent accuracy.

## Compatibility and distribution (001–003)

- Standalone Rust 2024 package, release build run on Linux x86-64 with Rust
  1.101.0. Both the probe and the unchanged companion passed separate
  `cargo check --locked --target x86_64-pc-windows-gnu` runs. Windows linking,
  MSVC, microphone capture and simultaneous game operation remain untested.
  TinyASR has no Cargo dependencies at this revision. We use its finished
  recording API with one known language per clip, one worker and beam 4.
- [Pinned upstream](https://github.com/dkaraush/tinyasr/tree/c2e03f26442ab2e4b9e14c3919a85eede2f86d84#license)
  explicitly covers code and models under Apache-2.0. Redistribution is
  permitted subject to its conditions. Ship the license, preserve applicable
  attribution and any NOTICE, mark modified files. No root NOTICE at this pin.
  Preserve the [Silero VAD MIT copyright and permission notice](https://github.com/snakers4/silero-vad/blob/master/LICENSE)
  as well. Retain upstream's YODAS v3 training attribution. Recheck notices
  at release. Test synthesizers, their voices and audio are separate local
  inputs with separate terms. No upstream assets are included here.
- English/Russian/Ukrainian model 31.85 MiB plus Silero 1.85 MiB compressed,
  38.59 MiB combined unpacked. The experiment keeps both copies in its
  local checkout. No change to the companion installer or dependencies.

## Recognition (004–005)

44 short phrases in [manifest order](phrases.tsv), one voice per language
per synthesizer. Exact match ignores case, punctuation, extra spaces and
the ё/е distinction. Empty results count as errors. Default hints are off.
With `--hints` every clip gets all ten basic commands in its language at
upstream's default score, never the individual answer. `--pad` prepends
4,000 zero samples in memory. It adds no wait. Test set B re-synthesizes
the same phrases with the same Piper voices, so it provides no speaker
diversity. Piper outputs may vary between runs.

| Input | EN basic /10 | RU basic /10 | Game /8 | Cards /8 | Slang /8 |
| --- | ---: | ---: | ---: | ---: | ---: |
| eSpeak NG | 1 | 0 | 0 | 0 | 1 |
| Piper A | 8 | 6 | 2 | 1 | 3 |
| A + hints | 6 | 8 | 1 | 1 | 3 |
| A + pad | 9 | 7 | 2 | 1 | 4 |
| A + pad + hints | 9 | 9 | 2 | 1 | 4 |
| B + pad + hints | 10 | 7 | 5 | 0 | 5 |

40/44 eSpeak clips produced no text. On Piper A, padding reduced empty
results from five to zero. With both options, “show builds” became “show
bills” and “кого продать” became “с кого продать”. “Leeroy Jenkins” became
“Leroy Jenkins”, a near miss scored as an error. Check aliases against
unrelated speech before allowing any automatic action.

## Cost (006)

Linux cloud AMD EPYC 9V74, release, sequential clips, one warm-up excluded
from timing. Final runs with both options. Times cover decoder creation
through final text, excluding file I/O, microphone, UI and load. CPU is
process time over the entire warm batch. Peak RSS includes startup.

| Piper | Load ms | Median / p95 / max ms | Peak MiB | CPU / wall s | Source s |
| --- | ---: | ---: | ---: | ---: | ---: |
| A | 215 | 75 / 102 / 169 | 61.2 | 3.38 / 3.41 | 49.77 |
| B | 471 | 79 / 181 / 235 | 60.9 | 3.79 / 3.83 | 50.25 |

About one busy CPU core during continuous decoding. Do this off the UI
thread. Neither game FPS nor the companion's incremental memory usage
can be inferred from these isolated measurements.

## Reproduce from tools/voice

Use current stable Rust, Git, Python 3.12 and FFmpeg. Run in a virtual
environment. Preparation fetches a pinned sparse checkout and checks both
compressed model hashes. Recognition then runs offline.

    python -m pip install psutil==7.2.2 espeakng-loader==0.2.4 piper-tts==1.9.3
    python prepare.py
    cargo build --release --locked --offline
    python -m unittest
    python synth.py audio-espeak
    python bench.py audio-espeak

For Piper, unpack the following local test voices under a common directory
called `voices`, keeping the archive folder names. Review their model cards
before use. The Irina card lists an unknown dataset license. Do not bundle
these fixtures with releases.

- [Lessac](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-lessac-medium.tar.bz2)
- [Irina](https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-ru_RU-irina-medium.tar.bz2)

    python neural.py voices audio-a
    python neural.py voices audio-b
    python bench.py audio-a
    python bench.py audio-a --hints
    python bench.py audio-a --pad
    python bench.py audio-a --pad --hints
    python bench.py audio-b --pad --hints

For human trials replace the synthetic directory with consented recordings,
one mono 16 kHz signed little-endian PCM file per row, numbered 00.pcm to
43.pcm without headers. Keep recordings outside Git. Convert each source
with e.g. `ffmpeg -i input.wav -ac 1 -ar 16000 -f s16le 00.pcm`.
Use `--details` only for local transcript review. Rebuild after manifest edits.
For a single clip, pipe its row number to `target/release/voice-probe audio-a`.

## Windows acceptance still open

1. Use several native speakers per language, unseen takes, quiet and game
   audio conditions. Score each language separately against 90% basic
   commands. Test unrelated speech and silence for false activations.
2. Compare matched Hearthstone scenes with identical graphics, FPS cap and
   companion settings. Alternate at least three pairs of 60 s PresentMon
   captures, first without decoding and then with repeated probe batches
   (PowerShell `1..30 | ForEach-Object { python bench.py audio-a --pad --hints }`).
   This stress test includes reloads. Repeat at normal command frequency
   when push-to-talk exists.
3. Use a single Hearthstone.exe swapchain per CSV. Run
   `python fps.py baseline.csv active.csv` for each pair. Report median
   FPS loss against the 2% budget, p99 frame interval and machine details.
   The CSV utility was tested with synthetic intervals only.
